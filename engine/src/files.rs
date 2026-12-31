//! Files and folders of this computer, for every client: the commands that
//! Playdown answered before 2.0 (`frozen/rpc/` in the contract), and a few new
//! ones. What can be large is written straight into the answer, so that it is in
//! memory once.

pub(crate) mod git;
mod search;
pub(crate) mod trash;
mod tree;
mod watch;

use crate::desk::{off_the_loop, VIEW_ONLY};
use crate::outbox::{Answer, Held, ROOM};
use crate::remote::bridge::Hub;
use base64::engine::general_purpose::STANDARD as B64;
use base64::read::DecoderReader;
use base64::write::EncoderStringWriter;
use search::What;
use serde_json::{json, Value};
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tokio::sync::Semaphore;
use watch::Watches;

/// The largest text that is read whole.
const MOST_TEXT: u64 = 16 << 20;
/// The largest picture.
const MOST_PICTURE: u64 = 25 << 20;
/// The largest file of an HTML page.
const MOST_OF_PAGE: u64 = 10 << 20;
/// The largest file that counts as a text for an editor.
const MOST_OPENED: u64 = 2 << 20;
/// Most entries of one folder in a list, and most that are looked at for it.
const LISTED: usize = 5000;
const LOOKED_AT: usize = 50_000;
/// How far the entries of a folder in a list are counted.
const COUNTED: usize = 10_000;

/// What a client that may only look is told of everything outside of the open
/// folders, whether it is there or not.
const OUTSIDE: &str = "outside the folders open in Playdown";
const TOO_LARGE: &str = "the file is too large to open (more than 16 MB)";
const NO_FULL_PATH: &str = "the folder must be a full path";
const NO_FOLDER: &str = "no such folder";

/// How many commands work at the same time. A disk is not faster with more.
const AT_ONCE: usize = 8;

/// Answers what clients ask of files.
pub struct Files {
    /// The home folder of the person.
    person: PathBuf,
    working: Arc<Semaphore>,
    watches: Watches,
}

impl Files {
    pub fn new(person: PathBuf, hub: Arc<Hub>) -> Files {
        Files {
            person,
            working: Arc::new(Semaphore::new(AT_ONCE)),
            watches: Watches::new(hub),
        }
    }

    pub fn knows(cmd: &str) -> bool {
        kind(cmd).is_some()
    }

    /// `line`: the beginning of the answer, up to where the result belongs.
    /// `open`: this client may only look, and only in these folders.
    pub async fn answer(
        &self,
        client: u64,
        cmd: String,
        args: Value,
        open: Option<Vec<String>>,
        mut line: String,
    ) -> Result<Answer, String> {
        let kind = kind(&cmd).unwrap_or(Kind::Changes);
        let links = open.is_none();
        if kind == Kind::Changes && !links {
            return Err(VIEW_ONLY.into());
        }
        let look = move || {
            if let (Kind::Looks(at), Some(open)) = (kind, open) {
                may_look(at, &args, &open)?;
            }
            Ok::<_, String>((weight(&cmd, &args), cmd, args))
        };
        let (weight, cmd, args) = self.work(look).await??;
        let held = ROOM.room(weight).await?;
        let result = match cmd.as_str() {
            "fs_watch" => {
                let keep = args["keep"].as_bool().unwrap_or(false);
                let all = self.watches.add(client, arg(&args, "path")?, keep);
                json!({ "watching": all.await? })
            }
            "fs_unwatch" => {
                let all = self.watches.remove(client, args["path"].as_str());
                json!({ "watching": all })
            }
            "is_git_repo" | "git_status" | "git_head_content" => {
                let _slot = self.working.acquire().await;
                match cmd.as_str() {
                    "is_git_repo" => json!(git::is_repo(Path::new(arg(&args, "path")?)).await),
                    "git_status" => git::status(Path::new(arg(&args, "root")?)).await?,
                    _ => {
                        let (root, path) = (arg(&args, "root")?, arg(&args, "path")?);
                        json!(git::head_content(Path::new(root), Path::new(path)).await?)
                    }
                }
            }
            _ => {
                let person = self.person.clone();
                let work = move || {
                    call(&cmd, &args, &person, links, &mut line)?;
                    Ok::<_, String>(line)
                };
                return Ok(self.finish(self.work(work).await??, held));
            }
        };
        say(&mut line, result);
        Ok(self.finish(line, held))
    }

    fn finish(&self, mut line: String, held: Option<Held>) -> Answer {
        line.push('}');
        Answer::new(line, held)
    }

    async fn work<T: Send + 'static>(
        &self,
        what: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, String> {
        let _slot = self.working.acquire().await;
        off_the_loop(what).await
    }

    /// Nobody waits for changes on its behalf any more.
    pub fn left(&self, client: u64) {
        self.watches.remove(client, None);
    }
}

/// What a command does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// It looks at these of its arguments.
    Looks(&'static [&'static str]),
    /// It is not for a client that may only look.
    Changes,
}

fn kind(cmd: &str) -> Option<Kind> {
    Some(match cmd {
        "list_dir"
        | "list_dir_tree"
        | "is_dir"
        | "read_file"
        | "fs_read_stamped"
        | "read_image_data_url"
        | "stat"
        | "is_git_repo"
        | "fs_watch" => Kind::Looks(&["path"]),
        "search_in_files" | "git_status" => Kind::Looks(&["root"]),
        "git_head_content" => Kind::Looks(&["root", "path"]),
        "fs_unwatch" => Kind::Looks(&[]),
        "write_file" | "fs_write_stamped" | "create_file" | "create_dir" | "rename_path"
        | "delete_path" | "import_file" | "path_info" | "copy_into" | "html_preview_file" => {
            Kind::Changes
        }
        _ => return None,
    })
}

/// About how large the answer will be, to have room for it.
fn weight(cmd: &str, args: &Value) -> u64 {
    let arg = |name: &str| Path::new(args[name].as_str().unwrap_or_default());
    let size_of = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
    let size = || size_of(arg("path"));
    match cmd {
        "read_file" | "fs_read_stamped" => size().min(MOST_TEXT),
        "read_image_data_url" => size().min(MOST_PICTURE) / 3 * 4,
        // Not known before.
        "list_dir_tree" => 3 << 20,
        "git_status" => 1 << 20,
        "html_preview_file" => {
            let file = arg("page").with_file_name(arg("path"));
            size_of(&file).min(MOST_OF_PAGE) / 3 * 4
        }
        // As large as it is now, and there twice for a moment.
        "git_head_content" => 2 * size().min(MOST_TEXT),
        _ => 0,
    }
}

/// Do what `cmd` says. The answer is written after what `out` has already. Not
/// for those of git, and for watching.
///
/// `links`: into the folders that links lead to as well.
fn call(
    cmd: &str,
    args: &Value,
    person: &Path,
    links: bool,
    out: &mut String,
) -> Result<(), String> {
    let arg = |name: &str| arg(args, name);
    let text = |e: io::Error| e.to_string();
    match cmd {
        "list_dir" => say(out, list(Path::new(arg("path")?), person)?),
        "list_dir_tree" => tree::write(arg("path")?, links, out)?,
        "is_dir" => say(out, json!(Path::new(arg("path")?).is_dir())),
        "stat" => say(out, stat(Path::new(arg("path")?))?),
        "read_file" => read_text(Path::new(arg("path")?), out)?,
        "fs_read_stamped" => {
            let path = Path::new(arg("path")?);
            let stamp = stamp(&fs::metadata(path).map_err(text)?);
            *out += &format!(r#"{{"stamp":"{stamp}","text":"#);
            read_text(path, out)?;
            *out += "}";
        }
        "read_image_data_url" => read_picture(Path::new(arg("path")?), out)?,
        "search_in_files" => {
            let (root, query) = (arg("root")?, arg("query")?);
            let what = match args["regex"].as_bool() {
                Some(true) => What::expression(query)?,
                _ => What::words(query),
            };
            say(out, search::search(Path::new(root), what, links));
        }
        "write_file" => {
            let (path, contents) = (arg("path")?, arg("contents")?);
            fs::write(path, contents).map_err(text)?;
            say(out, Value::Null);
        }
        "fs_write_stamped" => {
            let (path, contents) = (Path::new(arg("path")?), arg("contents")?);
            say(
                out,
                write(path, contents, args["expect"].as_str()).map_err(text)?,
            );
        }
        "create_file" => {
            let path = Path::new(arg("path")?);
            if path.exists() {
                return Err("A file with that name already exists".into());
            }
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(text)?;
            }
            fs::write(path, "").map_err(text)?;
            say(out, Value::Null);
        }
        "create_dir" => {
            let path = Path::new(arg("path")?);
            if path.exists() {
                return Err("A folder with that name already exists".into());
            }
            fs::create_dir_all(path).map_err(text)?;
            say(out, Value::Null);
        }
        "rename_path" => {
            let (from, to) = (arg("from")?, Path::new(arg("to")?));
            if to.exists() {
                return Err("A file or folder with that name already exists".into());
            }
            fs::rename(from, to).map_err(text)?;
            say(out, Value::Null);
        }
        "delete_path" => {
            trash::take(Path::new(arg("path")?), person)?;
            say(out, Value::Null);
        }
        "import_file" => {
            let (folder, name, data) = (arg("dir")?, arg("name")?, arg("dataBase64")?);
            say(out, json!(import(folder, plain_name(name)?, data)?));
        }
        "path_info" => {
            let path = args["path"].as_str().ok_or("bad arguments")?;
            say(out, leads_to(path, args["base"].as_str(), person));
        }
        "copy_into" => {
            let given = |name: &str| args[name].as_str().map(Path::new).ok_or("bad arguments");
            say(out, json!(copy_into(given("src")?, given("dir")?)?));
        }
        "html_preview_file" => {
            let given = |name: &str| args[name].as_str().ok_or("bad arguments");
            read_of_page(Path::new(given("page")?), Path::new(given("path")?), out)?;
        }
        _ => return Err(format!("not available remotely: {cmd}")),
    }
    Ok(())
}

fn arg<'a>(args: &'a Value, name: &str) -> Result<&'a str, String> {
    args[name]
        .as_str()
        .ok_or_else(|| format!("missing argument: {name}"))
}

fn say(out: &mut String, what: Value) {
    *out += &what.to_string();
}

// What a client may look at.

/// Whether a client that may only look may have this: when all of it is in the
/// folders that are open, wherever links and `..` lead.
fn may_look(at: &[&str], args: &Value, open: &[String]) -> Result<(), String> {
    for name in at {
        if !is_in(Path::new(arg(args, name)?), open) {
            return Err(OUTSIDE.into());
        }
    }
    Ok(())
}

/// Whether it really is in one of these folders.
pub fn is_in(path: &Path, open: &[String]) -> bool {
    let Some(real) = real(path) else {
        return false;
    };
    let mut roots = open.iter().filter(|root| !root.is_empty());
    roots.any(|root| fs::canonicalize(root).is_ok_and(|root| real.starts_with(root)))
}

/// Where a path really is. One that does not exist is followed as far as it
/// does. `None`: it cannot be said.
fn real(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let (mut at, mut missing) = (path, Vec::new());
    loop {
        if let Ok(real) = fs::canonicalize(at) {
            return Some(
                missing
                    .iter()
                    .rev()
                    .fold(real, |path, name| path.join(name)),
            );
        }
        // None for one that ends in `..`: not guessed.
        missing.push(at.file_name()?);
        at = at.parent()?;
    }
}

// Looking.

fn milliseconds(time: io::Result<std::time::SystemTime>) -> u64 {
    let since = time.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| since.as_millis() as u64)
}

/// The entries of one folder: folders first, then by name. A link counts as what
/// it leads to. Names that are not UTF-8 are left out: nobody could ask for them.
fn list(folder: &Path, person: &Path) -> Result<Value, String> {
    if !folder.is_absolute() {
        return Err(NO_FULL_PATH.into());
    }
    let meta = fs::metadata(folder).map_err(|_| NO_FOLDER)?;
    if !meta.is_dir() {
        return Err("not a folder".into());
    }
    let entries = fs::read_dir(folder).map_err(|e| e.to_string())?;
    let mut entries: Vec<(String, bool)> = entries
        .flatten()
        .take(LOOKED_AT)
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, is_folder(&entry))))
        .collect();
    entries.sort_by_cached_key(|(name, is_dir)| (!is_dir, name.to_lowercase(), name.clone()));
    entries.truncate(LISTED);
    let counts = may_count_in(folder, person);
    let row = |(name, is_dir): (String, bool)| {
        let path = folder.join(&name);
        let meta = fs::metadata(&path).or_else(|_| fs::symlink_metadata(&path));
        let mut row = json!({
            "name": name,
            "path": path.to_string_lossy(),
            "is_dir": is_dir,
            "size": meta.as_ref().map_or(0, |m| if is_dir { 0 } else { m.len() }),
            "mtime": meta.map_or(0, |m| milliseconds(m.modified())),
        });
        if is_dir && counts {
            if let Ok(inside) = fs::read_dir(&path) {
                row["items"] = json!(inside.take(COUNTED).count());
            }
        }
        row
    };
    Ok(entries.into_iter().map(row).collect())
}

fn is_folder(entry: &fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(kind) if kind.is_symlink() => entry.path().is_dir(),
        Ok(kind) => kind.is_dir(),
        Err(_) => false,
    }
}

/// macOS asks the person before a program reads Desktop, Documents, Downloads,
/// another disk or what other apps keep. That question belongs to opening such a
/// folder, not to a list with its name in it.
fn may_count_in(folder: &Path, person: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.into());
    let (folder, person) = (real(folder), real(person));
    folder != Path::new("/Volumes")
        && folder != person
        && !folder.starts_with(person.join("Library"))
}

fn stat(path: &Path) -> Result<Value, String> {
    if !path.is_absolute() {
        return Err("the path must be a full path".into());
    }
    let meta = fs::metadata(path).map_err(|_| "no such file or folder")?;
    Ok(json!({
        "size": if meta.is_dir() { 0 } else { meta.len() },
        "mtime": milliseconds(meta.modified()),
        "dir": meta.is_dir(),
        "text": is_text(path, &meta),
    }))
}

/// Whether an editor can show it: not large, and its beginning is UTF-8 without
/// a zero byte.
fn is_text(path: &Path, meta: &Metadata) -> bool {
    if !meta.is_file() || meta.len() > MOST_OPENED {
        return false;
    }
    let mut start = Vec::new();
    let read = File::open(path).and_then(|file| file.take(8192).read_to_end(&mut start));
    read.is_ok()
        && !start.contains(&0)
        && match std::str::from_utf8(&start) {
            Ok(_) => true,
            // A character that the limit cuts in two.
            Err(e) => e.error_len().is_none() && start.len() == 8192,
        }
}

/// Another one whenever the file was written.
fn stamp(meta: &Metadata) -> String {
    let since = meta.modified().ok();
    let since = since.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    format!("{}-{}", since.map_or(0, |t| t.as_nanos()), meta.len())
}

/// Not a pipe or a device: reading one may never end.
fn open(path: &Path, most: u64, too_large: &str) -> Result<File, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() && !meta.is_dir() {
        return Err("not a file".into());
    }
    if meta.len() > most {
        return Err(too_large.into());
    }
    File::open(path).map_err(|e| e.to_string())
}

/// A text file, as a JSON string.
fn read_text(path: &Path, out: &mut String) -> Result<(), String> {
    let file = open(path, MOST_TEXT, TOO_LARGE)?;
    let size = file.metadata().map_or(0, |m| m.len()) as usize;
    // Once, and not twice as much each time it does not fit.
    out.reserve_exact(size + size / 16 + 64);
    // It may have grown since.
    let mut file = file.take(MOST_TEXT + 1);
    let not_text = || "stream did not contain valid UTF-8".to_string();
    let mut piece = vec![0; 64 * 1024];
    // The beginning of a character that is not all there yet.
    let mut kept = 0;
    out.push('"');
    loop {
        let read = match file.read(&mut piece[kept..]) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            read => read.map_err(|e| e.to_string())?,
        };
        if read == 0 {
            break;
        }
        let have = kept + read;
        let good = match std::str::from_utf8(&piece[..have]) {
            Ok(_) => have,
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => return Err(not_text()),
        };
        let text = std::str::from_utf8(&piece[..good]).unwrap_or_default();
        let quoted = Value::from(text).to_string();
        *out += &quoted[1..quoted.len() - 1];
        piece.copy_within(good..have, 0);
        kept = have - good;
    }
    if kept > 0 {
        return Err(not_text());
    }
    if file.limit() == 0 {
        return Err(TOO_LARGE.into());
    }
    out.push('"');
    Ok(())
}

fn read_picture(path: &Path, out: &mut String) -> Result<(), String> {
    let mut file = open(path, MOST_PICTURE, "Image too large to preview (>25 MB)")?;
    let size = file.metadata().map_or(0, |m| m.len()) as usize;
    out.reserve_exact(size.div_ceil(3) * 4 + 64);
    *out += "\"data:";
    *out += picture_type(path);
    *out += ";base64,";
    encode(&mut file, out)?;
    out.push('"');
    Ok(())
}

fn encode(file: &mut impl Read, out: &mut String) -> Result<(), String> {
    let mut to = EncoderStringWriter::from_consumer(out, &B64);
    io::copy(file, &mut to).map_err(|e| e.to_string())?;
    to.into_inner();
    Ok(())
}

/// A file that belongs to an HTML page: in its folder, wherever links lead, and
/// of a kind that pages are made of. The page runs its own scripts, and must not
/// get at anything else with them.
fn read_of_page(page: &Path, path: &Path, out: &mut String) -> Result<(), String> {
    const NO_FILE: &str = "no such file";
    const OUTSIDE_OF_PAGE: &str = "outside the folder of the page";
    let is_page = page.is_absolute()
        && matches!(page_type(page), Some("text/html"))
        && fs::metadata(page).is_ok_and(|meta| meta.is_file());
    let folder = page.parent().filter(|_| is_page);
    let folder = folder.and_then(|folder| fs::canonicalize(folder).ok());
    let folder = folder.ok_or("no such page")?;
    if path.is_absolute() {
        return Err(OUTSIDE_OF_PAGE.into());
    }
    // Before it is looked for: what is outside is not even said to be there.
    if !tidy_of(&folder.join(path)).starts_with(&folder) {
        return Err(OUTSIDE_OF_PAGE.into());
    }
    let file = fs::canonicalize(folder.join(path)).map_err(|_| NO_FILE)?;
    if !file.starts_with(&folder) {
        return Err(OUTSIDE_OF_PAGE.into());
    }
    if !file.is_file() {
        return Err(NO_FILE.into());
    }
    let kind = page_type(&file).ok_or("not a file for a page")?;
    let mut file = open(&file, MOST_OF_PAGE, "too large")?;
    let size = file.metadata().map_or(0, |m| m.len()) as usize;
    out.reserve_exact(size.div_ceil(3) * 4 + 96);
    *out += &format!(r#"{{"mime":"{kind}","dataBase64":""#);
    encode(&mut (&mut file).take(MOST_OF_PAGE), out)?;
    *out += "\"}";
    Ok(())
}

/// What a page may be made of. Not files without an ending, such as keys.
fn page_type(path: &Path) -> Option<&'static str> {
    let kind = path.extension()?.to_str()?.to_lowercase();
    Some(match kind.as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" | "map" => "application/json",
        "txt" | "csv" | "md" => "text/plain",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => Some(picture_type(path)).filter(|kind| kind.starts_with("image/"))?,
    })
}

fn picture_type(path: &Path) -> &'static str {
    let kind = path.extension().and_then(|kind| kind.to_str());
    match kind.unwrap_or_default().to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

/// Where a path leads that someone wrote into a text, if anything is there.
fn leads_to(raw: &str, base: Option<&str>, person: &Path) -> Value {
    let raw = raw.trim();
    let full = match raw.strip_prefix('~') {
        _ if raw.is_empty() => return Value::Null,
        Some("") => person.into(),
        Some(rest) if rest.starts_with('/') => person.join(rest.trim_start_matches('/')),
        _ if Path::new(raw).is_absolute() => PathBuf::from(raw),
        _ => match base.filter(|base| Path::new(base).is_absolute()) {
            Some(base) => Path::new(base).join(raw),
            None => return Value::Null,
        },
    };
    match fs::metadata(&full) {
        Ok(meta) => json!({ "path": tidy(&full).to_string_lossy(), "dir": meta.is_dir() }),
        Err(_) => Value::Null,
    }
}

/// Without `.` and `..`, by what is written only.
fn tidy_of(full: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in full.components() {
        if part == Component::ParentDir {
            tidy.pop();
        } else {
            tidy.push(part);
        }
    }
    tidy
}

/// The same, as lists spell it: so one file has one path.
fn tidy(full: &Path) -> PathBuf {
    let tidy = tidy_of(full);
    // After a link `..` leads somewhere else than the text says.
    match (fs::canonicalize(full), fs::canonicalize(&tidy)) {
        (Ok(a), Ok(b)) if a == b => tidy,
        _ => full.into(),
    }
}

// Changing.

/// Write a file that is still as it was when it was read: `expect` is its stamp
/// from then. `None`: write it all the same.
fn write(path: &Path, contents: &str, expect: Option<&str>) -> io::Result<Value> {
    if let (Some(expect), Ok(meta)) = (expect, fs::metadata(path)) {
        let now = stamp(&meta);
        if now != expect {
            return Ok(json!({ "conflict": now }));
        }
    }
    fs::write(path, contents)?;
    Ok(json!({ "stamp": stamp(&fs::metadata(path)?) }))
}

/// The name of a file from a device is only a name: it stays in its folder.
fn plain_name(raw: &str) -> Result<&str, String> {
    let name = raw.trim();
    let bad = matches!(name, "" | "." | "..")
        || name.len() > 255
        || name.contains(['/', '\\'])
        || name.contains(char::is_control);
    if bad {
        return Err(format!("not a file name: {raw:?}"));
    }
    Ok(name)
}

/// `name`, or with a number if that is taken: `a.txt`, `a (1).txt`.
fn names(name: &str) -> impl Iterator<Item = String> + '_ {
    let path = Path::new(name);
    let part = |part: Option<&std::ffi::OsStr>| part.and_then(|p| p.to_str()).map(String::from);
    let stem = part(path.file_stem()).unwrap_or_else(|| name.into());
    let kind = part(path.extension()).map_or(String::new(), |kind| format!(".{kind}"));
    let more = (1..).map(move |n| format!("{stem} ({n}){kind}"));
    std::iter::once(name.to_string()).chain(more)
}

/// A new file in `folder`, under a name that is not taken.
fn new_file(folder: &Path, name: &str) -> io::Result<(File, PathBuf)> {
    for name in names(name) {
        let path = folder.join(name);
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

fn fill(folder: &Path, name: &str, mut from: impl Read) -> Result<String, String> {
    let (mut file, path) = new_file(folder, name).map_err(|e| e.to_string())?;
    if let Err(e) = io::copy(&mut from, &mut file) {
        // Not half of it.
        let _ = fs::remove_file(&path);
        return Err(e.to_string());
    }
    Ok(path.to_string_lossy().into_owned())
}

fn import(folder: &str, name: &str, data: &str) -> Result<String, String> {
    if !Path::new(folder).is_dir() {
        return Err(format!("Not a directory: {folder}"));
    }
    let data = DecoderReader::new(data.as_bytes(), &B64);
    fill(Path::new(folder), name, data)
}

fn copy_into(from: &Path, folder: &Path) -> Result<String, String> {
    if !folder.is_dir() {
        return Err(NO_FOLDER.into());
    }
    let name = from.file_name().and_then(|name| name.to_str());
    let (Some(name), true) = (name, from.is_file()) else {
        return Err("no such file".into());
    };
    let file = File::open(from).map_err(|e| e.to_string())?;
    let mode = file.metadata().map(|m| m.permissions());
    let path = fill(folder, name, file)?;
    if let Ok(mode) = mode {
        let _ = fs::set_permissions(&path, mode);
    }
    Ok(path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own, spelled as the system does.
    pub struct Place(pub PathBuf);

    impl Place {
        pub fn new(name: &str) -> Place {
            let path = std::env::temp_dir().join(format!("pde-f-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Place(path.canonicalize().unwrap())
        }

        pub fn with(&self, file: &str, contents: impl AsRef<[u8]>) -> PathBuf {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn ask(cmd: &str, args: Value) -> Result<Value, String> {
        let mut out = String::from("before ");
        call(cmd, &args, Path::new("/home/me"), true, &mut out)?;
        let answer = out.strip_prefix("before ").unwrap();
        Ok(serde_json::from_str(answer).unwrap_or_else(|e| panic!("{e}: {answer}")))
    }

    #[test]
    fn a_text_comes_whole_however_it_is_cut_on_the_way() {
        let place = Place::new("text");
        // Characters of one to four bytes over the edges of the pieces, and what
        // has to be written differently in JSON.
        let text = "a\u{e9}\u{2713}\u{1f600}\"\\\n\u{1}".repeat(20_000);
        let path = place.with("a.txt", &text);
        assert_eq!(ask("read_file", json!({ "path": path })).unwrap(), text);
        let read = ask("fs_read_stamped", json!({ "path": path })).unwrap();
        assert_eq!(read["text"], text);
        assert!(read["stamp"]
            .as_str()
            .unwrap()
            .ends_with(&format!("-{}", text.len())));

        let no = |path: &Path| ask("read_file", json!({ "path": path })).unwrap_err();
        let cut = place.with("cut.txt", &text.as_bytes()[..2]);
        assert_eq!(no(&cut), "stream did not contain valid UTF-8");
        assert_eq!(no(&place.0), "Is a directory (os error 21)");
        let large = place.with("large.txt", "");
        File::options()
            .write(true)
            .open(&large)
            .unwrap()
            .set_len(MOST_TEXT + 1)
            .unwrap();
        assert!(no(&large).starts_with("the file is too large"));
        // Nobody ever writes into this one.
        let pipe = place.0.join("pipe");
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        // SAFETY: a new file in our own folder.
        unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
        assert_eq!(no(&pipe), "not a file");
        assert_eq!(ask("stat", json!({ "path": pipe })).unwrap()["text"], false);
    }

    #[test]
    fn who_may_only_look_does_so_in_the_open_folders() {
        let place = Place::new("look");
        let inside = place.with("open/src/a.txt", "in");
        let secret = place.with("other/secret.txt", "out");
        let open = place.0.join("open");
        std::os::unix::fs::symlink(place.0.join("other"), open.join("way-out")).unwrap();
        let roots = [open.display().to_string(), String::new()];
        for good in [
            &open,
            &inside,
            &open.join("none"),
            &open.join("gone/deep/x"),
        ] {
            assert!(is_in(good, &roots), "{good:?}");
        }
        for bad in [
            &secret,
            &open.join("../other/secret.txt"),
            &open.join("way-out/secret.txt"),
            &open.join("way-out"),
            &open.join("gone/../../other/secret.txt"),
            &place.0.join("openx"),
            &place.0,
            &PathBuf::from("src/a.txt"),
            &PathBuf::new(),
        ] {
            assert!(!is_in(bad, &roots), "{bad:?}");
        }
        assert!(!is_in(&inside, &[]) && !is_in(&inside, &roots[1..]));
        let both = json!({ "root": open, "path": secret });
        assert_eq!(may_look(&["root"], &both, &roots), Ok(()));
        assert_eq!(
            may_look(&["root", "path"], &both, &roots),
            Err(OUTSIDE.into())
        );
        let no = may_look(&["path"], &json!({}), &roots);
        assert_eq!(no, Err("missing argument: path".into()));
    }

    #[test]
    fn a_file_from_a_device_stays_in_its_folder_and_writes_over_nothing() {
        let place = Place::new("import");
        let up = |name: &str, data: &str| {
            ask(
                "import_file",
                json!({ "dir": place.0, "name": name, "dataBase64": data }),
            )
        };
        let at = |name: &str| json!(place.0.join(name));
        assert_eq!(up("a.tar.gz", "aGk="), Ok(at("a.tar.gz")));
        assert_eq!(up("a.tar.gz", "aGkh"), Ok(at("a.tar (1).gz")));
        assert_eq!(up(".env", "aGk="), Ok(at(".env")));
        assert_eq!(up(".env", "aGk="), Ok(at(".env (1)")));
        assert_eq!(fs::read(place.0.join("a.tar.gz")).unwrap(), b"hi");
        for bad in ["../x", "a/b", "..\\x", "..", "", "a\nb", &"x".repeat(256)] {
            assert!(up(bad, "aGk=").unwrap_err().starts_with("not a file name"));
        }
        assert_eq!(
            up("half", "aGkhaGkh*").unwrap_err(),
            "Invalid symbol 42, offset 8."
        );
        assert!(!place.0.join("half").exists(), "not half of it");

        let script = place.with("from/run.sh", "#!/bin/sh\n");
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let copy = ask("copy_into", json!({ "src": script, "dir": place.0 })).unwrap();
        assert_eq!(copy, at("run.sh"));
        let mode = fs::metadata(place.0.join("run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        let no = ask(
            "copy_into",
            json!({ "src": place.0.join("from"), "dir": place.0 }),
        );
        assert_eq!(no, Err("no such file".into()));
    }

    #[test]
    fn a_page_gets_what_is_its_own_and_nothing_else() {
        let place = Place::new("page");
        let page = place.with("site/index.HTML", "<p>");
        place.with("site/css/shop.css", "p {}");
        place.with("site/id_rsa", "key");
        place.with("site/page.php", "code");
        place.with("site-2/a.css", "of another");
        place.with("secret.txt", "secret");
        let link = |to: &str, name: &str| {
            std::os::unix::fs::symlink(place.0.join(to), place.0.join(name)).unwrap();
        };
        link("secret.txt", "site/notes.txt");
        link("site/css", "site/style");
        let ask = |page: &Path, path: &str| {
            let args = json!({ "page": page, "path": path });
            super::weight("html_preview_file", &args);
            super::tests::ask("html_preview_file", args)
        };
        let css = json!({ "mime": "text/css", "dataBase64": "cCB7fQ==" });
        for path in ["css/shop.css", "./css/../css/shop.css", "style/shop.css"] {
            assert_eq!(ask(&page, path), Ok(css.clone()), "{path}");
        }
        assert_eq!(ask(&page, "index.HTML").unwrap()["mime"], "text/html");
        let outside = "outside the folder of the page";
        for (path, why) in [
            ("../secret.txt", outside),
            ("../not-there.txt", outside),
            ("../site-2/a.css", outside),
            ("/etc/hosts", outside),
            ("notes.txt", outside),
            ("gone.css", "no such file"),
            ("css", "no such file"),
            ("", "no such file"),
            ("id_rsa", "not a file for a page"),
            ("page.php", "not a file for a page"),
        ] {
            assert_eq!(ask(&page, path), Err(why.into()), "{path}");
        }
        let large = place.with("site/large.png", "");
        let file = File::options().write(true).open(&large).unwrap();
        file.set_len(MOST_OF_PAGE + 1).unwrap();
        assert_eq!(ask(&page, "large.png"), Err("too large".into()));
        for page in ["secret.txt", "site/gone.html", "site"] {
            let no = ask(&place.0.join(page), "css/shop.css");
            assert_eq!(no, Err("no such page".into()));
        }
        assert_eq!(
            ask(Path::new("index.html"), "a.css"),
            Err("no such page".into())
        );
    }

    #[test]
    fn a_path_in_a_text_leads_to_one_place() {
        let place = Place::new("leads");
        let file = place.with("p/src/a.txt", "x");
        let base = place.0.join("p");
        std::os::unix::fs::symlink(place.0.join("p/src"), place.0.join("link")).unwrap();
        let to = |path: &str, base: &Path| {
            ask("path_info", json!({ "path": path, "base": base })).unwrap()
        };
        let there = json!({ "path": file, "dir": false });
        assert_eq!(to(" ./src/../src/a.txt ", &base), there);
        assert_eq!(to(file.to_str().unwrap(), Path::new("")), there);
        assert_eq!(
            to("src/", &base),
            json!({ "path": base.join("src"), "dir": true })
        );
        assert_eq!(to("src/a.txt", Path::new("")), Value::Null);
        assert_eq!(to("~me/a.txt", &base), Value::Null);
        // `..` after a link is not the folder that the link is in.
        let odd = place.0.join("link/../src/a.txt");
        assert_eq!(to(odd.to_str().unwrap(), &base)["path"], json!(odd));
    }
}
