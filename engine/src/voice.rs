//! Speech to text on this computer, with the `whisper-cli` of whisper.cpp (MIT,
//! github.com/ggml-org/whisper.cpp), which the person installs. Nothing that is
//! said goes to anyone else.
//!
//! Playdown Desktop records: macOS gives the microphone to an app with a window.
//! The recording gets a file without a name, for as long as whisper reads it.
//! Between recordings nothing runs.
//!
//! Homebrew installs whisper, and a model is fetched from where whisper.cpp
//! publishes them, only when the person asks for it. Models are shared with
//! Playdown before 2.0, which has them in the same folder.

use crate::desk::off_the_loop;
use crate::env::{Env, Program};
use crate::tool::{self, Job, Turn};
use axum::body::Bytes;
use base64::engine::general_purpose::STANDARD as B64;
use base64::read::DecoderReader;
use reqwest::{header, StatusCode};
use ring::digest::{Context, SHA256};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const BAD: &str = "bad arguments";
const NO_CLI: &str = "whisper-cli is not installed";
const NO_MODEL: &str = "no such model";
const NO_RECORDING: &str = "not a recording of 16 kHz, mono, 16 bits";
const NO_BREW: &str = "Homebrew is needed for whisper.cpp: get it from brew.sh, then try again";

const CLI: &str = "whisper-cli";
const FORMULA: &str = "whisper.cpp";
/// About 4 minutes.
const MOST_SOUND: u64 = 8 << 20;
const HEAD: usize = 44;
/// Bytes of a second.
const SECOND: u64 = 32_000;
/// A real one has hundreds of MB. What is smaller was not fetched to its end.
const LEAST_MODEL: u64 = 10 << 20;
/// Homebrew brings itself up to date first.
const INSTALLS: Duration = Duration::from_secs(20 * 60);
const MOST_TEXT: usize = 1 << 20;

/// A model that can be fetched. The address, the size and the checksum are those
/// that it is published with; none of them comes from a client.
struct Model {
    file: &'static str,
    from: String,
    bytes: u64,
    sha256: String,
}

impl Default for Model {
    fn default() -> Model {
        let file = "ggml-large-v3-turbo-q5_0.bin";
        Model {
            file,
            from: format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{file}"),
            bytes: 574_041_195,
            sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2".into(),
        }
    }
}

pub struct Voice {
    env: Arc<Env>,
    models: PathBuf,
    /// Where a recording is while whisper reads it.
    folder: PathBuf,
    model: Model,
    installs: Job,
    fetches: Job,
    /// Bytes of the model that are here.
    fetched: Arc<AtomicU64>,
    listens: Job,
}

impl Voice {
    pub fn new(folder: &Path, person: &Path, env: Arc<Env>) -> Voice {
        Voice {
            env,
            models: person.join(".playdown/models"),
            folder: folder.into(),
            model: Model::default(),
            installs: Job::default(),
            fetches: Job::default(),
            fetched: Arc::default(),
            listens: Job::default(),
        }
    }

    pub fn knows(cmd: &str) -> bool {
        cmd.starts_with("voice_")
    }

    pub async fn answer(&self, cmd: &str, args: Value) -> Result<Value, String> {
        match cmd {
            "voice_status" => self.status().await,
            "voice_install_cli" => self.install().await,
            "voice_download_model" => self.fetch().await,
            "voice_download_progress" => {
                let done = self.fetched.load(Ordering::Relaxed);
                Ok(json!({ "done": done, "total": self.model.bytes }))
            }
            "voice_setup_stop" => {
                match args["job"].as_str() {
                    Some("install") => self.installs.stop(),
                    Some("download") => self.fetches.stop(),
                    _ => return Err(BAD.into()),
                }
                Ok(Value::Null)
            }
            "voice_remove" => match args["what"].as_str() {
                Some("cli") => self.uninstall().await,
                Some("model") => self.remove(&args["model"]).await,
                _ => Err(BAD.into()),
            },
            "voice_transcribe" => self.transcribe(args).await,
            _ => Err(format!("not in this engine yet: {cmd}")),
        }
    }

    async fn cli(&self) -> Option<Program> {
        self.env.known_program(CLI).await
    }

    async fn status(&self) -> Result<Value, String> {
        let models = self.models.clone();
        let there = off_the_loop(move || models_in(&models)).await?;
        Ok(json!({
            "cli": self.cli().await.map(|cli| cli.path),
            "models": there,
            "models_dir": self.models,
            "installing": self.installs.is_running(),
            "downloading": self.fetches.is_running(),
            "brew": self.env.known_program("brew").await.is_some(),
        }))
    }

    async fn install(&self) -> Result<Value, String> {
        let turn = self.installs.begin()?;
        if let Some(cli) = self.cli().await {
            return Ok(json!(cli.path));
        }
        let brew = self.env.program("brew").await.ok_or(NO_BREW)?;
        run_brew(&turn, &brew, "install").await?;
        let cli = self.cli().await;
        let cli = cli.ok_or("Homebrew finished, but whisper-cli was not found")?;
        Ok(json!(cli.path))
    }

    async fn uninstall(&self) -> Result<Value, String> {
        let turn = self.installs.begin()?;
        let _nobody = self.listens.end().await;
        let Some(cli) = self.cli().await else {
            return Ok(Value::Null);
        };
        let at = cli.path.clone();
        if !off_the_loop(move || is_of_brew(&at)).await? {
            let at = cli.path.display();
            return Err(format!("it was not installed with Homebrew: {at}"));
        }
        let brew = self.env.program("brew").await.ok_or(NO_BREW)?;
        run_brew(&turn, &brew, "uninstall").await?;
        Ok(Value::Null)
    }

    /// `name`: the one that can be fetched, when it is `null`.
    async fn remove(&self, name: &Value) -> Result<Value, String> {
        let name = match name {
            Value::Null => self.model.file,
            name => name.as_str().ok_or(BAD)?,
        };
        let model = self.path_of(name).ok_or(NO_MODEL)?;
        match off_the_loop(move || fs::remove_file(model)).await? {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(NO_MODEL.into()),
            done => done.map(|()| Value::Null).map_err(|e| e.to_string()),
        }
    }

    /// A model is called by the name of its file, which leads nowhere else.
    fn path_of(&self, name: &str) -> Option<PathBuf> {
        is_model(name).then(|| self.models.join(name))
    }

    /// It has another name until all of it is there and is what it should be.
    async fn fetch(&self) -> Result<Value, String> {
        let turn = self.fetches.begin()?;
        self.fetched.store(0, Ordering::Relaxed);
        let part = self.models.join(format!("{}.part", self.model.file));
        let done = self.fetch_to(&part, &turn).await;
        let model = self.models.join(self.model.file);
        let done = off_the_loop(move || {
            let done = done.and_then(|()| fs::rename(&part, model).map_err(|e| e.to_string()));
            if done.is_err() {
                let _ = fs::remove_file(&part);
            }
            done
        });
        done.await??;
        Ok(json!(self.model.file))
    }

    async fn fetch_to(&self, part: &Path, turn: &Turn<'_>) -> Result<(), String> {
        let (to, mut from) = mpsc::channel::<Bytes>(8);
        let (part, fetched) = (part.to_path_buf(), self.fetched.clone());
        let writes = off_the_loop(move || {
            fs::create_dir_all(part.parent().unwrap_or(&part))?;
            let (mut file, mut sum) = (File::create(&part)?, Context::new(&SHA256));
            while let Some(bytes) = from.blocking_recv() {
                file.write_all(&bytes)?;
                sum.update(&bytes);
                fetched.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            }
            file.sync_all()?;
            Ok::<_, io::Error>(sum.finish())
        });
        // `to` goes with this, also when it is stopped: that ends the file.
        let fetches = turn.or_stopped(self.model.receive(to));
        let (came, sum) = tokio::join!(fetches, writes);
        // A full disk ends both; why is known here only.
        let sum = sum?.map_err(|e| format!("could not save the model: {e}"))?;
        came.map_err(|why| match why == tool::STOPPED {
            true => why,
            false => format!("could not fetch the model: {why}"),
        })?;
        let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        (hex == self.model.sha256)
            .then_some(())
            .ok_or("what came is not the model that was published".into())
    }

    async fn transcribe(&self, mut args: Value) -> Result<Value, String> {
        let Some(Value::String(data)) = args.get_mut("dataBase64").map(Value::take) else {
            return Err(BAD.into());
        };
        let lang = match &args["lang"] {
            Value::Null => "auto",
            lang => lang.as_str().filter(|lang| is_lang(lang)).ok_or(BAD)?,
        };
        let turn = self.listens.begin()?;
        let folder = self.folder.clone();
        let (sound, seconds) = off_the_loop(move || recording(&data, &folder)).await??;
        let cli = self.cli().await.ok_or(NO_CLI)?;
        let model = args["model"].as_str().ok_or(BAD)?;
        let model = self.path_of(model).ok_or(NO_MODEL)?;
        let there = fs::metadata(&model).is_ok_and(|m| m.len() >= LEAST_MODEL);
        if !there {
            return Err(NO_MODEL.into());
        }
        let mut command = cli.command();
        // It takes no pipe: it goes back and forth in what it reads.
        command
            .arg("-m")
            .arg(&model)
            .args(["-f", "/dev/stdin", "-l", lang, "-nt", "-np", "-sns"]);
        let within = Duration::from_secs((30 + 2 * seconds).min(180));
        let said = turn.run_on(sound, &mut command, within, MOST_TEXT).await?;
        if !said.ok {
            return Err(said.end_of_why(4));
        }
        Ok(json!(words(&String::from_utf8_lossy(&said.out))))
    }

    /// End all of it, for good.
    pub async fn end(&self) {
        for job in [&self.installs, &self.fetches, &self.listens] {
            job.close().await;
        }
    }
}

async fn run_brew(turn: &Turn<'_>, brew: &Program, what: &str) -> Result<(), String> {
    let mut command = brew.command();
    command
        .args([what, FORMULA])
        .env("HOMEBREW_NO_ENV_HINTS", "1");
    let said = turn.run(&mut command, INSTALLS, 4 << 20).await?;
    said.ok.then_some(()).ok_or_else(|| said.end_of_why(4))
}

/// Homebrew keeps what it installs in its cellar, and links to it.
fn is_of_brew(cli: &Path) -> bool {
    let at = fs::canonicalize(cli).unwrap_or_default();
    let mut folders = at.iter().skip_while(|folder| *folder != "Cellar");
    folders.nth(1).is_some_and(|name| name == FORMULA)
}

impl Model {
    /// All of it. A connection that breaks is made anew, and goes on from there.
    async fn receive(&self, to: mpsc::Sender<Bytes>) -> Result<(), String> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(60))
            .https_only(self.from.starts_with("https:"))
            .build()
            .map_err(|e| e.to_string())?;
        let (mut have, mut left) = (0, 3);
        loop {
            let before = have;
            match self.receive_from(&client, &mut have, &to).await {
                Ok(()) => return Ok(()),
                Err(Broken::ForGood(why)) => return Err(why),
                Err(Broken::Off(why)) => {
                    // Only so often in a row without anything new.
                    left = if have > before { 3 } else { left - 1 };
                    if left == 0 {
                        return Err(why);
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn receive_from(
        &self,
        client: &reqwest::Client,
        have: &mut u64,
        to: &mpsc::Sender<Bytes>,
    ) -> Result<(), Broken> {
        let mut ask = client.get(&self.from);
        if *have > 0 {
            ask = ask.header(header::RANGE, format!("bytes={have}-"));
        }
        let mut answer = ask.send().await.map_err(Broken::off)?;
        let status = answer.status();
        let goes_on = status == StatusCode::PARTIAL_CONTENT;
        if status.is_server_error() {
            return Err(Broken::Off(format!("the server answered {status}")));
        }
        if !status.is_success() || goes_on != (*have > 0) {
            return Err(Broken::ForGood(format!("the server answered {status}")));
        }
        while let Some(bytes) = answer.chunk().await.map_err(Broken::off)? {
            *have += bytes.len() as u64;
            if *have > self.bytes {
                break;
            }
            // Nobody writes any more: why is said there.
            to.send(bytes)
                .await
                .map_err(|_| Broken::ForGood("it was not saved".into()))?;
        }
        match (*have).cmp(&self.bytes) {
            std::cmp::Ordering::Equal => Ok(()),
            std::cmp::Ordering::Less => Err(Broken::Off("the connection was closed".into())),
            std::cmp::Ordering::Greater => Err(Broken::ForGood("it is too large".into())),
        }
    }
}

enum Broken {
    /// It may work the next time.
    Off(String),
    ForGood(String),
}

impl Broken {
    fn off(e: reqwest::Error) -> Broken {
        // The reason is at the end of what led to it.
        let mut why: &dyn std::error::Error = &e;
        while let Some(source) = why.source() {
            why = source;
        }
        Broken::Off(why.to_string())
    }
}

fn is_model(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    name.ends_with(".bin") && name.len() <= 128 && !name.starts_with('.') && name.chars().all(plain)
}

/// The largest first: it hears best.
fn models_in(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut models: Vec<(u64, String)> = files
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            // Also where a link leads.
            let meta = fs::metadata(file.path()).ok().filter(|m| m.is_file())?;
            (is_model(&name) && meta.len() >= LEAST_MODEL).then_some((meta.len(), name))
        })
        .collect();
    models.sort_by(|a, b| b.cmp(a));
    models.into_iter().map(|(_, name)| name).collect()
}

fn is_lang(lang: &str) -> bool {
    lang == "auto" || (2..=3).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_lowercase())
}

/// The recording in a file that has no name any more: when the last one who has it
/// open ends, it is gone, whatever happens. And how many seconds it has.
fn recording(base64: &str, folder: &Path) -> Result<(File, u64), String> {
    let mut sound = DecoderReader::new(base64.as_bytes(), &B64);
    let mut head = [0; HEAD];
    let whole = sound.read_exact(&mut head).is_ok();
    if !whole || !is_wav(&head) {
        return Err(NO_RECORDING.into());
    }
    if base64.len() as u64 / 4 * 3 > MOST_SOUND + 2 {
        return Err("the recording is too long: 4 minutes at most".into());
    }
    let mut save = || {
        let mut file = nameless(folder)?;
        file.write_all(&head)?;
        let size = io::copy(&mut sound, &mut file)?;
        file.rewind()?;
        Ok::<_, io::Error>((file, size / SECOND))
    };
    save().map_err(|e| match e.kind() {
        io::ErrorKind::InvalidData => NO_RECORDING.into(),
        _ => format!("could not hand over the recording: {e}"),
    })
}

fn nameless(folder: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let at = folder.join(format!(".sound-{}-{number}", std::process::id()));
    let mut open = File::options();
    let file = open.read(true).write(true).create_new(true).mode(0o600);
    let file = file.open(&at)?;
    fs::remove_file(at)?;
    Ok(file)
}

fn is_wav(head: &[u8; HEAD]) -> bool {
    let two = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    let (kind, channels, bits) = (two(20), two(22), two(34));
    head.starts_with(b"RIFF")
        && &head[8..16] == b"WAVEfmt "
        && (kind, channels, rate, bits) == (1, 1, 16_000, 16)
}

/// In one line, without what stands for something that is no speech, such as
/// `[BLANK_AUDIO]`, `(silence)` or `*music*`.
fn words(said: &str) -> String {
    let (mut text, mut depth) = (String::new(), 0);
    for c in said.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            _ => text.push(c),
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let all_in = |from: char, to: char| {
        let inside = text.strip_prefix(from).and_then(|t| t.strip_suffix(to));
        inside.is_some_and(|inside| !inside.contains(to))
    };
    if all_in('(', ')') || all_in('*', '*') {
        return String::new();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Mutex;

    fn wav(seconds: usize, rate: u32, channels: u16) -> Vec<u8> {
        let mut all = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        all.extend(channels.to_le_bytes());
        all.extend(rate.to_le_bytes());
        all.extend([0, 0, 0, 0, 2, 0, 16, 0]);
        all.extend(b"data\0\0\0\0");
        all.resize(HEAD + seconds * SECOND as usize, 0);
        all
    }

    fn encoded(what: &[u8]) -> String {
        base64::Engine::encode(&B64, what)
    }

    #[test]
    fn only_a_recording_for_whisper_is_taken_and_it_has_no_name() {
        let folder = crate::home::of_a_test("sound");
        let sound = wav(3, 16_000, 1);
        let (mut file, seconds) = recording(&encoded(&sound), &folder).unwrap();
        let mut back = Vec::new();
        file.read_to_end(&mut back).unwrap();
        assert!(back == sound && seconds == 3);
        for bad in [
            encoded(b"RIFF"),
            encoded(&wav(1, 48_000, 1)),
            encoded(&wav(1, 16_000, 2)),
            "?".into(),
            encoded(&sound) + "?",
        ] {
            assert_eq!(recording(&bad, &folder).err().unwrap(), NO_RECORDING);
        }
        let long = recording(&encoded(&wav(300, 16_000, 1)), &folder);
        assert!(long.err().unwrap().contains("too long"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn names_lead_nowhere_else() {
        assert!(is_model("ggml-large-v3-turbo-q5_0.bin"));
        for bad in ["../a.bin", "/a.bin", ".a.bin", "a.gguf", "a.bin.part", ""] {
            assert!(!is_model(bad), "{bad}");
        }
        assert!(["auto", "id", "en", "yue"].into_iter().all(is_lang));
        assert!(!["", "ID", "e", "id;x", "-x"].into_iter().any(is_lang));
        let folder = crate::home::of_a_test("models");
        for (name, size) in [
            ("small.bin", LEAST_MODEL),
            ("large.bin", LEAST_MODEL * 3),
            ("broken.bin", 100),
            ("large.bin.part", LEAST_MODEL * 3),
        ] {
            let file = File::create(folder.join(name)).unwrap();
            file.set_len(size).unwrap();
        }
        assert_eq!(models_in(&folder), ["large.bin", "small.bin"]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_no_speech_is_no_text() {
        for (said, text) in [
            (" Run the\n tests.\n", "Run the tests."),
            ("[BLANK_AUDIO]\n", ""),
            (" (silence) ", ""),
            ("*music*", ""),
            ("[Music] hello there", "hello there"),
            ("call f(x) then (y)", "call f(x) then (y)"),
            ("(a) and (b)", "(a) and (b)"),
        ] {
            assert_eq!(words(said), text);
        }
    }

    /// A server that hands out `what`, and breaks off after `most` bytes each time.
    /// What it was asked for, by the first byte.
    fn server(what: &'static [u8], most: usize) -> (String, Arc<Mutex<Vec<usize>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/model", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<Vec<usize>>>::default();
        let all = asked.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut from = 0;
                for line in BufReader::new(&stream).lines().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    let line = line.to_lowercase();
                    if let Some(range) = line.strip_prefix("range: bytes=") {
                        from = range.trim_end_matches('-').parse().unwrap();
                    }
                }
                all.lock().unwrap().push(from);
                let (status, rest) = (if from > 0 { 206 } else { 200 }, &what[from..]);
                let size = rest.len();
                let head = format!("HTTP/1.1 {status} OK\r\nContent-Length: {size}\r\n\r\n");
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&rest[..size.min(most)]);
            }
        });
        (at, asked)
    }

    fn voice(folder: &Path, from: String, bytes: u64) -> Voice {
        let sum = ring::digest::digest(&SHA256, b"hello model");
        let sha256 = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        let env = Arc::new(Env::without_a_shell());
        let mut voice = Voice::new(folder, folder, env);
        voice.model = Model {
            file: "model.bin",
            from,
            bytes,
            sha256,
        };
        voice
    }

    #[tokio::test]
    async fn a_model_is_fetched_on_and_on_and_is_the_right_one() {
        let folder = crate::home::of_a_test("fetch");
        let models = folder.join(".playdown/models");
        let there = |name: &str| models.join(name).exists();
        let (at, asked) = server(b"hello model", 4);
        let fetch = voice(&folder, at, 11);
        assert_eq!(fetch.fetch().await.unwrap(), "model.bin");
        assert_eq!(*asked.lock().unwrap(), [0, 4, 8]);
        let model = fs::read(models.join("model.bin")).unwrap();
        assert_eq!(model, b"hello model");
        assert_eq!(fetch.fetched.load(Ordering::Relaxed), 11);
        fetch.remove(&Value::Null).await.unwrap();
        assert_eq!(fetch.remove(&Value::Null).await.unwrap_err(), NO_MODEL);
        assert_eq!(fetch.remove(&json!("../x.bin")).await, Err(NO_MODEL.into()));

        for (what, bytes, why) in [
            (&b"hello m0del"[..], 11, "is not the model"),
            (b"hello model and more", 11, "too large"),
        ] {
            let fetch = voice(&folder, server(what, 100).0, bytes);
            let said = fetch.fetch().await.unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        // Nothing of it stays, nor of one that was stopped.
        let slow = voice(&folder, server(b"hello model", 0).0, 11);
        let stop = async {
            while !there("model.bin.part") {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(slow.fetches.is_running());
            slow.fetches.stop();
        };
        let (ended, ()) = tokio::join!(slow.fetch(), stop);
        assert_eq!(ended.unwrap_err(), tool::STOPPED);
        assert_eq!(fs::read_dir(&models).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_what_homebrew_installed_is_removed_with_it() {
        let folder = crate::home::of_a_test("brew");
        let cellar = folder.join("Cellar/whisper.cpp/1.9.6/bin");
        fs::create_dir_all(&cellar).unwrap();
        fs::write(cellar.join(CLI), "").unwrap();
        std::os::unix::fs::symlink(cellar.join(CLI), folder.join(CLI)).unwrap();
        assert!(is_of_brew(&folder.join(CLI)));
        fs::write(folder.join("own"), "").unwrap();
        assert!(!is_of_brew(&folder.join("own")) && !is_of_brew(&folder.join("none")));
        fs::remove_dir_all(folder).unwrap();
    }
}
