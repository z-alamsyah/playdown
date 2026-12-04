//! `fs` and `recv`: the file side of a remote workspace (SERVER_PROTOCOL.md,
//! "File channel"). Each serves one SSH channel and exits when it ends, so
//! nothing here outlives the connection.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::paths;

/// Heavy build/VCS folders the explorer leaves out (the same list as the
/// app's local explorer).
pub const SKIP_DIRS: [&str; 8] = [
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".svelte-kit",
    ".next",
    ".cache",
];
/// A folder to leave out?
pub fn skip(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| SKIP_DIRS.contains(&n))
}

/// Entries in one tree listing; a bigger folder comes back cut short.
const TREE_MAX: usize = 20_000;
/// Largest file `read` returns: its base64 still fits the app's line cap.
const READ_MAX: u64 = 10 << 20;
const SEARCH_MAX_RESULTS: usize = 500;
const SEARCH_MAX_FILE: u64 = 1_500_000;
/// A search stops here and returns what it found.
const SEARCH_MAX_TIME: Duration = Duration::from_secs(20);
/// Longest request line taken (a `write` carries the file, base64).
const LINE_MAX: u64 = 16 << 20;
/// No input this long: the app is gone (it pings every 30 s), even if the
/// connection hasn't noticed yet. Leaving frees the folder watches.
const IDLE_EXIT: Duration = Duration::from_secs(90);
/// At the end of input, how long requests still running may take to finish.
const DRAIN_MAX: Duration = Duration::from_secs(10);

type Out = Arc<Mutex<io::Stdout>>;

fn emit(out: &Out, v: &Value) {
    let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(o, "{v}");
    let _ = o.flush();
}

/// Requests being answered, so the end of input can wait for them.
#[derive(Default)]
struct Running {
    n: Mutex<usize>,
    done: Condvar,
}

/// `fs`: answer file requests until stdin ends. Each request runs on its
/// own thread, so a big listing or search doesn't hold up a save.
pub fn serve() -> ExitCode {
    let out: Out = Arc::new(Mutex::new(io::stdout()));
    let watch = watch::Watcher::start(out.clone());
    let running = Arc::new(Running::default());
    let last_input = Arc::new(Mutex::new(Instant::now()));
    {
        let (running, last_input) = (running.clone(), last_input.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(10));
            let idle = last_input.lock().unwrap().elapsed() > IDLE_EXIT;
            if idle && *running.n.lock().unwrap() == 0 {
                std::process::exit(0);
            }
        });
    }
    let stdin = io::stdin();
    let mut r = BufReader::with_capacity(64 * 1024, stdin.lock());
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut r).take(LINE_MAX).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) if buf.ends_with(b"\n") => {}
            Ok(n) if n as u64 == LINE_MAX => {
                // Too long to take: skip the rest of it, keep serving.
                if !skip_line(&mut r) {
                    break;
                }
                continue;
            }
            Ok(_) => break, // cut off
        }
        *last_input.lock().unwrap() = Instant::now();
        let Ok(req) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        let (out, watch, running) = (out.clone(), watch.clone(), running.clone());
        *running.n.lock().unwrap() += 1;
        std::thread::spawn(move || {
            let mut reply = match handle(&req, watch.as_deref()) {
                Ok(v) => v,
                Err(e) => json!({ "error": e }),
            };
            reply["req"] = req["req"].clone();
            emit(&out, &reply);
            *running.n.lock().unwrap() -= 1;
            running.done.notify_all();
        });
    }
    // A save sent just before the app let go still lands and is answered.
    let n = running.n.lock().unwrap();
    let _ = running.done.wait_timeout_while(n, DRAIN_MAX, |n| *n > 0);
    ExitCode::SUCCESS
}

/// Read past the next newline. False at the end of input.
fn skip_line(r: &mut impl BufRead) -> bool {
    loop {
        let (found, n) = match r.fill_buf() {
            Ok([]) | Err(_) => return false,
            Ok(b) => match b.iter().position(|&c| c == b'\n') {
                Some(i) => (true, i + 1),
                None => (false, b.len()),
            },
        };
        r.consume(n);
        if found {
            return true;
        }
    }
}

fn handle(req: &Value, watch: Option<&watch::Watcher>) -> Result<Value, String> {
    let arg = |k: &str| abs(req[k].as_str().unwrap_or(""));
    match req["op"].as_str().unwrap_or("") {
        "ping" => Ok(json!({ "ok": true })),
        "realpath" => realpath(req["path"].as_str().unwrap_or("~")),
        "stat" => stat(&arg("path")?),
        "tree" => tree(&arg("path")?),
        "read" => read(&arg("path")?),
        "write" => write(&arg("path")?, req),
        "create" => create(&arg("path")?),
        "mkdir" => mkdir(&arg("path")?),
        "rename" => rename(&arg("from")?, &arg("to")?),
        "trash" => trash(&arg("path")?),
        "search" => search(
            &arg("path")?,
            req["query"].as_str().unwrap_or(""),
            req["tag"].as_str().unwrap_or(""),
        ),
        "watch" => {
            let roots: Vec<PathBuf> = req["paths"]
                .as_array()
                .map(|a| a.iter().filter_map(|p| abs(p.as_str()?).ok()).collect())
                .unwrap_or_default();
            match watch {
                Some(w) => Ok(w.set(roots)),
                None => Ok(json!({ "ok": true, "dirs": 0, "partial": true })),
            }
        }
        other => Err(format!("unknown op: {other}")),
    }
}

/// Requests name files by absolute path; `~` only in `realpath`.
fn abs(p: &str) -> Result<PathBuf, String> {
    if !p.starts_with('/') || p.contains('\0') {
        return Err(format!("not an absolute path: {p}"));
    }
    Ok(PathBuf::from(p))
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// Plain words for the errors people meet; the system's text otherwise.
fn why(e: io::Error, p: &Path) -> String {
    let n = name_of(p);
    match e.kind() {
        ErrorKind::NotFound => format!("{n} doesn't exist (anymore)."),
        ErrorKind::PermissionDenied => format!("No permission for {n}."),
        _ => format!("{n}: {e}"),
    }
}

/// Identifies a version of a file: a save checks it to catch edits made on
/// the server since the file was opened.
fn stamp(m: &fs::Metadata) -> String {
    format!("{}.{}:{}:{}", m.mtime(), m.mtime_nsec(), m.len(), m.ino())
}

fn realpath(p: &str) -> Result<Value, String> {
    let p = paths::expand_home(p);
    let real = fs::canonicalize(&p).map_err(|e| why(e, &p))?;
    Ok(json!({ "path": real.to_string_lossy(), "dir": real.is_dir() }))
}

fn stat(p: &Path) -> Result<Value, String> {
    let m = fs::metadata(p).map_err(|e| why(e, p))?;
    Ok(json!({ "dir": m.is_dir(), "size": m.len(), "stamp": stamp(&m) }))
}

/// The folder's tree: `{"n": name}` for a file, `{"n": name, "c": [...]}`
/// for a folder, folders first. Symlinked folders show without their
/// contents (no loops). Listed level by level, hidden folders last, so a
/// cut-short tree (a home folder) still shows the visible levels in full.
fn tree(root: &Path) -> Result<Value, String> {
    tree_within(root, TREE_MAX)
}

fn tree_within(root: &Path, max: usize) -> Result<Value, String> {
    if !fs::metadata(root).map_err(|e| why(e, root))?.is_dir() {
        return Err(format!("{} is not a folder.", name_of(root)));
    }
    struct Entry {
        name: String,
        dir: bool,
        /// Where its own listing is in `listed`, once listed.
        list: Option<usize>,
    }
    // (folder, its entry as (listing, index), under a hidden folder)
    type Todo = (PathBuf, Option<(usize, usize)>, bool);
    let mut listed: Vec<Vec<Entry>> = Vec::new();
    let mut now: VecDeque<Todo> = VecDeque::from([(root.to_path_buf(), None, false)]);
    let mut later: VecDeque<Todo> = VecDeque::new();
    let mut left = max;
    let mut truncated = false;
    while let Some((dir, at, hidden)) = now.pop_front().or_else(|| later.pop_front()) {
        if left == 0 {
            truncated = true;
            break;
        }
        let idx = listed.len();
        let mut entries = Vec::new();
        for (name, is_dir, link) in list_dir(&dir) {
            if left == 0 {
                truncated = true;
                break;
            }
            left -= 1;
            if is_dir && !link {
                let deferred = hidden || name.starts_with('.');
                let q = if deferred { &mut later } else { &mut now };
                q.push_back((dir.join(&name), Some((idx, entries.len())), deferred));
            }
            entries.push(Entry {
                name,
                dir: is_dir,
                list: None,
            });
        }
        listed.push(entries);
        if let Some((l, i)) = at {
            listed[l][i].list = Some(idx);
        }
    }
    fn build(listed: &mut [Vec<Entry>], idx: usize) -> Vec<Value> {
        std::mem::take(&mut listed[idx])
            .into_iter()
            .map(|e| match (e.dir, e.list) {
                (false, _) => json!({ "n": e.name }),
                (true, None) => json!({ "n": e.name, "c": [] }),
                (true, Some(l)) => json!({ "n": e.name, "c": build(listed, l) }),
            })
            .collect()
    }
    let nodes = build(&mut listed, 0);
    Ok(json!({ "tree": nodes, "truncated": truncated }))
}

/// One folder's entries as (name, folder?, symlink?): folders first, then
/// by name; heavy build folders left out.
fn list_dir(dir: &Path) -> Vec<(String, bool, bool)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<(String, bool, bool)> = Vec::new();
    for e in rd.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue; // not UTF-8: can't be named in JSON
        };
        let Ok(ft) = e.file_type() else { continue };
        let link = ft.is_symlink();
        let is_dir = if link {
            fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false)
        } else {
            ft.is_dir()
        };
        if is_dir && SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        items.push((name, is_dir, link));
    }
    items.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    items
}

fn read(p: &Path) -> Result<Value, String> {
    // The stamp from before reading: if the file changes meanwhile, the
    // next save asks first rather than overwriting the change unseen.
    let m = fs::metadata(p).map_err(|e| why(e, p))?;
    if m.is_dir() {
        return Err(format!("{} is a folder.", name_of(p)));
    }
    if !m.is_file() {
        // A pipe or a device might never end (or never start).
        return Err(format!("{} isn't a regular file.", name_of(p)));
    }
    let too_big = || {
        format!(
            "{} is too large to open here (over {} MB).",
            name_of(p),
            READ_MAX >> 20
        )
    };
    if m.len() > READ_MAX {
        return Err(too_big());
    }
    // Capped: some files (in /proc) claim 0 bytes and go on and on.
    let mut data = Vec::new();
    File::open(p)
        .and_then(|f| f.take(READ_MAX + 1).read_to_end(&mut data))
        .map_err(|e| why(e, p))?;
    if data.len() as u64 > READ_MAX {
        return Err(too_big());
    }
    Ok(json!({ "data": B64.encode(&data), "stamp": stamp(&m) }))
}

static TMP: AtomicU64 = AtomicU64::new(0);

/// A temporary name next to `p`, for writing before the rename.
fn temp_next_to(p: &Path, what: &str) -> PathBuf {
    let n = TMP.fetch_add(1, Ordering::Relaxed);
    let name = format!(".{}.{what}-{}-{n}", name_of(p), std::process::id());
    p.with_file_name(name)
}

/// Save a file: refused with `conflict` when `expect` (the stamp it was
/// opened at) no longer matches. Written next to it and renamed over it,
/// so a reader never sees half a file; its permissions carry over. A file
/// someone else owns, or with other hard links, is rewritten in place
/// instead: a new file would change its owner or split the links.
fn write(p: &Path, req: &Value) -> Result<Value, String> {
    let data = B64
        .decode(req["data"].as_str().unwrap_or(""))
        .map_err(|e| format!("bad data: {e}"))?;
    // Through a symlink to the file it names, so the link stays a link.
    let target = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let cur = fs::metadata(&target).ok();
    if let Some(expect) = req["expect"].as_str() {
        if cur.as_ref().map(stamp).as_deref() != Some(expect) {
            let what = if cur.is_some() {
                "was changed on the server"
            } else {
                "was deleted on the server"
            };
            return Ok(json!({
                "error": format!("{} {what} since you opened it.", name_of(p)),
                "conflict": true,
            }));
        }
    }
    if cur.as_ref().is_some_and(|m| m.is_dir()) {
        return Err(format!("{} is a folder.", name_of(p)));
    }
    let in_place = |data: &[u8]| -> Result<(), String> {
        let mut f = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&target)
            .map_err(|e| why(e, p))?;
        f.write_all(data)
            .and_then(|_| f.sync_all())
            .map_err(|e| why(e, p))
    };
    let shared = cur
        .as_ref()
        .is_some_and(|m| m.uid() != unsafe { libc::geteuid() } || m.nlink() > 1);
    if shared {
        in_place(&data)?;
    } else {
        // An existing file keeps its permissions; a new one gets the usual
        // ones (the umask).
        let mode = cur.as_ref().map(|m| m.mode() & 0o7777);
        let tmp = temp_next_to(&target, "pd-save");
        let staged = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode.unwrap_or(0o666))
            .open(&tmp)
            .and_then(|mut f| {
                f.write_all(&data)?;
                f.sync_all()?;
                match mode {
                    // The mode above is masked by the umask; this isn't.
                    Some(m) => fs::set_permissions(&tmp, fs::Permissions::from_mode(m)),
                    None => Ok(()),
                }
            })
            .and_then(|_| fs::rename(&tmp, &target));
        if let Err(e) = staged {
            let _ = fs::remove_file(&tmp);
            // A folder we may not write in, holding a file we may: in place.
            if e.kind() != ErrorKind::PermissionDenied || cur.is_none() {
                return Err(why(e, p));
            }
            in_place(&data)?;
        }
    }
    let m = fs::metadata(&target).map_err(|e| why(e, p))?;
    Ok(json!({ "stamp": stamp(&m) }))
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn create(p: &Path) -> Result<Value, String> {
    if exists(p) {
        return Err("A file with that name already exists.".into());
    }
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| why(e, parent))?;
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
        .map_err(|e| why(e, p))?;
    Ok(json!({ "ok": true }))
}

fn mkdir(p: &Path) -> Result<Value, String> {
    if exists(p) {
        return Err("A folder with that name already exists.".into());
    }
    fs::create_dir_all(p).map_err(|e| why(e, p))?;
    Ok(json!({ "ok": true }))
}

fn rename(from: &Path, to: &Path) -> Result<Value, String> {
    if exists(to) {
        return Err("A file or folder with that name already exists.".into());
    }
    fs::rename(from, to).map_err(|e| {
        if e.raw_os_error() == Some(libc::EXDEV) {
            "Can't move between disks here; use a terminal (mv).".to_string()
        } else {
            why(e, from)
        }
    })?;
    Ok(json!({ "ok": true }))
}

/// Where deleted files go: `PLAYDOWN_TRASH` (Playdown sets it next to the
/// helper), else ~/.playdown/trash.
fn trash_dir() -> Result<PathBuf, String> {
    match std::env::var_os("PLAYDOWN_TRASH").filter(|d| !d.is_empty()) {
        Some(d) => Ok(PathBuf::from(d)),
        None => paths::home()
            .map(|h| h.join(".playdown").join("trash"))
            .map_err(|e| e.to_string()),
    }
}

/// Move to the trash folder as `<UTC time>-<name>`: recoverable, the way
/// the local explorer uses the system trash.
fn trash(p: &Path) -> Result<Value, String> {
    fs::symlink_metadata(p).map_err(|e| why(e, p))?;
    let dir = trash_dir()?;
    fs::create_dir_all(&dir).map_err(|e| why(e, &dir))?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let dest = unique_in(&dir, &format!("{}-{}", utc_stamp(secs), name_of(p)));
    fs::rename(p, &dest).map_err(|e| {
        if e.raw_os_error() == Some(libc::EXDEV) {
            format!(
                "Can't move {} to the trash ({} is on another disk). Delete it from a terminal.",
                name_of(p),
                dir.display()
            )
        } else {
            why(e, p)
        }
    })?;
    Ok(json!({ "ok": true, "to": dest.to_string_lossy() }))
}

/// `2026-12-04_153012` (UTC) for `secs` since 1970.
fn utc_stamp(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}_{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// `dir/name`, or `dir/name (n).ext` when that is taken.
fn unique_in(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let np = Path::new(name);
    let stem = np
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let ext = np.extension().map(|e| e.to_string_lossy().into_owned());
    (1..)
        .map(|i| match &ext {
            Some(e) => dir.join(format!("{stem} ({i}).{e}")),
            None => dir.join(format!("{stem} ({i})")),
        })
        .find(|p| !exists(p))
        .unwrap()
}

/// The latest search per tag (the app sends one per window): a newer one
/// ends the one before.
static SEARCHES: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
static SEARCH_NEXT: AtomicU64 = AtomicU64::new(1);

fn latest_search(tag: &str, set: Option<u64>) -> Option<u64> {
    let mut g = SEARCHES.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(id) = set {
        m.insert(tag.to_string(), id);
    }
    m.get(tag).copied()
}

/// Case-insensitive search through the text files under `root` (same
/// pruning and caps as the local explorer's search). `partial`: it stopped
/// early, as it took too long or a newer search with its `tag` began.
fn search(root: &Path, query: &str, tag: &str) -> Result<Value, String> {
    let me = SEARCH_NEXT.fetch_add(1, Ordering::Relaxed);
    latest_search(tag, Some(me));
    let start = Instant::now();
    let q = query.to_lowercase();
    let mut out = Vec::new();
    let mut partial = false;
    let mut stack = if q.trim().is_empty() {
        Vec::new()
    } else {
        vec![root.to_path_buf()]
    };
    'walk: while let Some(dir) = stack.pop() {
        if start.elapsed() > SEARCH_MAX_TIME || latest_search(tag, None) != Some(me) {
            partial = true;
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if !skip(&e.file_name()) {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file()
                || e.metadata()
                    .map(|m| m.len() > SEARCH_MAX_FILE)
                    .unwrap_or(true)
            {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue; // binary
            };
            for (i, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&q) {
                    out.push(json!({
                        "path": path.to_string_lossy(),
                        "line": i,
                        "text": line.trim().chars().take(200).collect::<String>(),
                    }));
                    if out.len() >= SEARCH_MAX_RESULTS {
                        break 'walk;
                    }
                }
            }
        }
    }
    {
        let mut g = SEARCHES.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        if m.get(tag) == Some(&me) {
            m.remove(tag);
        }
    }
    Ok(json!({ "matches": out, "partial": partial }))
}

// ---- recv: uploads --------------------------------------------------------

/// `recv`: write what the app sends into a folder (drag and drop from the
/// computer). Input: `{"to": "/dir"}`, then per entry `{"path": "a/b",
/// "dir": true}` or `{"path": "a/b.png", "size": N, "mode": 420}` followed
/// by N raw bytes, then `{"end": true}`. Output: `{"got": bytes}` now and
/// then, and `{"done": true, "top": [paths]}` or `{"error": ...}`.
///
/// Top-level names that are taken get " (n)" added, like the local
/// explorer's import. Files are written under a temporary name and renamed
/// when complete, so a cut-off upload leaves no half file.
pub fn recv() -> ExitCode {
    // A closed SSH channel must reach us as end of input, so the partial
    // file gets removed, not as a signal that ends us before that.
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
    let mut out = io::stdout();
    let stdin = io::stdin();
    let mut r = BufReader::with_capacity(256 * 1024, stdin.lock());
    match receive(&mut r, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(out, "{}", json!({ "error": e }));
            let _ = out.flush();
            ExitCode::FAILURE
        }
    }
}

fn header(r: &mut impl BufRead) -> Result<Value, String> {
    let mut buf = Vec::new();
    match r.by_ref().take(64 * 1024).read_until(b'\n', &mut buf) {
        Ok(n) if n > 0 && buf.ends_with(b"\n") => {
            serde_json::from_slice(&buf).map_err(|e| format!("bad header: {e}"))
        }
        _ => Err("The upload was cut off.".into()),
    }
}

/// `a/b/c` as plain names only: nothing that climbs out of the target.
fn relative(p: &str) -> Result<PathBuf, String> {
    let rel = Path::new(p);
    if p.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("bad path in upload: {p}"));
    }
    Ok(rel.to_path_buf())
}

fn receive(r: &mut impl BufRead, out: &mut impl Write) -> Result<(), String> {
    let to = abs(header(r)?["to"].as_str().unwrap_or(""))?;
    if !fs::metadata(&to).map_err(|e| why(e, &to))?.is_dir() {
        return Err(format!("{} is not a folder.", name_of(&to)));
    }
    // Requested top-level name -> the one used.
    let mut tops: HashMap<String, PathBuf> = HashMap::new();
    let mut top_order: Vec<String> = Vec::new();
    let mut got: u64 = 0;
    let mut told: u64 = 0;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let h = header(r)?;
        if h["end"] == true {
            let done = json!({ "done": true, "got": got, "top": top_order });
            let _ = writeln!(out, "{done}");
            let _ = out.flush();
            return Ok(());
        }
        let rel = relative(h["path"].as_str().unwrap_or(""))?;
        let mut parts = rel.components();
        let first = parts
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        let rest = parts.as_path();
        // Each top-level entry gets a name of its own (two dropped files can
        // share a name); what follows a folder goes inside the latest one.
        let base = match tops.get(&first) {
            Some(b) if !rest.as_os_str().is_empty() => b.clone(),
            _ => {
                let b = unique_in(&to, &first);
                tops.insert(first, b.clone());
                top_order.push(b.to_string_lossy().into_owned());
                b
            }
        };
        // join("") would add a trailing slash.
        let dest = if rest.as_os_str().is_empty() {
            base
        } else {
            base.join(rest)
        };
        if h["dir"] == true {
            fs::create_dir_all(&dest).map_err(|e| why(e, &dest))?;
            continue;
        }
        let size = h["size"].as_u64().ok_or("bad header: no size")?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| why(e, parent))?;
        }
        let tmp = temp_next_to(&dest, "pd-part");
        let written = copy_exact(r, &tmp, size, &mut buf, |n| {
            got += n;
            if got - told >= 256 * 1024 {
                told = got;
                let _ = writeln!(out, "{}", json!({ "got": got }));
                let _ = out.flush();
            }
        });
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if let Some(mode) = h["mode"].as_u64() {
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode as u32 & 0o777));
        }
        if let Err(e) = fs::rename(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            return Err(why(e, &dest));
        }
    }
}

/// Copy exactly `size` bytes of input into a new file at `tmp`.
fn copy_exact(
    r: &mut impl Read,
    tmp: &Path,
    size: u64,
    buf: &mut [u8],
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let mut f = File::options()
        .write(true)
        .create_new(true)
        .open(tmp)
        .map_err(|e| why(e, tmp))?;
    let mut left = size;
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = match r.read(&mut buf[..want]) {
            Ok(0) => return Err("The upload was cut off.".into()),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        };
        f.write_all(&buf[..n]).map_err(|e| why(e, tmp))?;
        left -= n as u64;
        progress(n as u64);
    }
    f.sync_all().map_err(|e| why(e, tmp))
}

// ---- watching ---------------------------------------------------------------

#[cfg(target_os = "linux")]
mod watch {
    //! Folder watching with inotify: one watch per folder, new folders
    //! picked up as they appear; changes reported as `{"ev": "fs", "paths":
    //! [...], "tree": bool}` at most every 150 ms. `tree`: something was
    //! added, removed or moved (the explorer reloads its tree), not only
    //! edited.

    use super::{emit, skip, Out};
    use serde_json::{json, Value};
    use std::collections::{BTreeSet, HashMap, VecDeque};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    /// Folders watched at most: inotify watches are a per-user budget
    /// (often 8192) that editors and other tools share.
    const WATCH_MAX: usize = 4096;
    /// Paths reported per event at most; more and the app refreshes anyway.
    const PATHS_MAX: usize = 200;

    const MASK: u32 = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_CLOSE_WRITE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_DELETE_SELF
        | libc::IN_ONLYDIR
        | libc::IN_DONT_FOLLOW;

    /// Events that change what a folder holds.
    const TREE_MASK: u32 = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_DELETE_SELF;

    #[derive(Default)]
    struct State {
        roots: Vec<PathBuf>,
        wds: HashMap<i32, PathBuf>,
        pending: BTreeSet<String>,
        tree: bool,
        partial: bool,
    }

    pub struct Watcher {
        fd: i32,
        st: Mutex<State>,
        wake: Condvar,
    }

    impl Watcher {
        pub fn start(out: Out) -> Option<Arc<Watcher>> {
            let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
            if fd < 0 {
                return None;
            }
            let w = Arc::new(Watcher {
                fd,
                st: Mutex::new(State::default()),
                wake: Condvar::new(),
            });
            let reader = w.clone();
            std::thread::spawn(move || reader.read_loop());
            let flusher = w.clone();
            std::thread::spawn(move || flusher.flush_loop(out));
            Some(w)
        }

        /// Watch these folders (and everything under them) instead.
        pub fn set(&self, roots: Vec<PathBuf>) -> Value {
            let mut st = self.st.lock().unwrap();
            for wd in std::mem::take(&mut st.wds).into_keys() {
                unsafe { libc::inotify_rm_watch(self.fd, wd) };
            }
            st.partial = false;
            for r in &roots {
                self.add_tree(&mut st, r);
            }
            st.roots = roots;
            json!({ "ok": true, "dirs": st.wds.len(), "partial": st.partial })
        }

        /// Watch `root` and the folders under it, level by level and hidden
        /// ones last, so the budget goes to what the explorer shows.
        fn add_tree(&self, st: &mut State, root: &Path) {
            let mut now = VecDeque::from([(root.to_path_buf(), false)]);
            let mut later = VecDeque::new();
            while let Some((dir, hidden)) = now.pop_front().or_else(|| later.pop_front()) {
                if st.wds.len() >= WATCH_MAX {
                    st.partial = true;
                    return;
                }
                let Ok(c) = CString::new(dir.as_os_str().as_bytes()) else {
                    continue;
                };
                let wd = unsafe { libc::inotify_add_watch(self.fd, c.as_ptr(), MASK) };
                if wd < 0 {
                    // Out of watches (ENOSPC), or not a folder anymore.
                    if std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOSPC) {
                        st.partial = true;
                        return;
                    }
                    continue;
                }
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                        let name = e.file_name();
                        if is_dir && !skip(&name) {
                            let deferred = hidden || name.as_bytes().first() == Some(&b'.');
                            let q = if deferred { &mut later } else { &mut now };
                            q.push_back((e.path(), deferred));
                        }
                    }
                }
                st.wds.insert(wd, dir);
            }
        }

        fn read_loop(&self) {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return;
                }
                let n = n as usize;
                let mut st = self.st.lock().unwrap();
                let mut i = 0;
                const HEAD: usize = std::mem::size_of::<libc::inotify_event>();
                while i + HEAD <= n {
                    // The kernel packs events back to back, unaligned.
                    let ev: libc::inotify_event =
                        unsafe { std::ptr::read_unaligned(buf[i..].as_ptr().cast()) };
                    let name_bytes = &buf[i + HEAD..(i + HEAD + ev.len as usize).min(n)];
                    let name_end = name_bytes
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(name_bytes.len());
                    let name = std::ffi::OsStr::from_bytes(&name_bytes[..name_end]);
                    i += HEAD + ev.len as usize;
                    if ev.mask & libc::IN_Q_OVERFLOW != 0 {
                        // Events were lost: have the whole folder reloaded.
                        let roots: Vec<String> = st
                            .roots
                            .iter()
                            .map(|r| r.to_string_lossy().into_owned())
                            .collect();
                        st.pending.extend(roots);
                        st.tree = true;
                        continue;
                    }
                    if ev.mask & libc::IN_IGNORED != 0 {
                        st.wds.remove(&ev.wd);
                        continue;
                    }
                    let Some(dir) = st.wds.get(&ev.wd).cloned() else {
                        continue;
                    };
                    let path = if name.is_empty() { dir } else { dir.join(name) };
                    if ev.mask & libc::IN_ISDIR != 0
                        && ev.mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0
                        && !skip(name)
                    {
                        self.add_tree(&mut st, &path);
                    }
                    if ev.mask & TREE_MASK != 0 {
                        st.tree = true;
                    }
                    if st.pending.len() < PATHS_MAX {
                        st.pending.insert(path.to_string_lossy().into_owned());
                    } else {
                        st.tree = true; // too many to list: reload it all
                    }
                }
                self.wake.notify_one();
            }
        }

        fn flush_loop(&self, out: Out) {
            loop {
                {
                    let mut st = self.st.lock().unwrap();
                    while st.pending.is_empty() {
                        st = self.wake.wait(st).unwrap();
                    }
                }
                // Let a burst (a save, a git checkout) settle into one event.
                std::thread::sleep(Duration::from_millis(150));
                let (paths, tree) = {
                    let mut st = self.st.lock().unwrap();
                    let paths: Vec<String> = std::mem::take(&mut st.pending).into_iter().collect();
                    (paths, std::mem::take(&mut st.tree))
                };
                emit(&out, &json!({ "ev": "fs", "paths": paths, "tree": tree }));
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod watch {
    //! No watching off Linux (the helper runs elsewhere only in tests).
    use super::Out;
    use serde_json::Value;
    use std::path::PathBuf;
    use std::sync::Arc;

    pub struct Watcher;
    impl Watcher {
        pub fn start(_out: Out) -> Option<Arc<Watcher>> {
            None
        }
        pub fn set(&self, _roots: Vec<PathBuf>) -> Value {
            Value::Null
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trash_names_carry_the_utc_time() {
        assert_eq!(utc_stamp(0), "1970-01-01_000000");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29_000000");
        assert_eq!(utc_stamp(1_796_401_812), "2026-12-04_163012");
    }

    #[test]
    fn a_cut_short_tree_still_shows_the_visible_levels() {
        let root = std::env::temp_dir().join(format!("pd-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in [".config/a/b", "docs/deep/er", "src"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        for i in 0..20 {
            fs::write(root.join(format!(".config/a/f{i}")), "").unwrap();
        }
        fs::write(root.join("docs/deep/er/x.md"), "").unwrap();
        fs::write(root.join("src/main.rs"), "").unwrap();
        // 3 at the top, docs/deep, deep/er, er/x.md, src/main.rs, then
        // .config gets what is left.
        let t = tree_within(&root, 8).unwrap();
        let _ = fs::remove_dir_all(&root);
        assert_eq!(t["truncated"], true);
        let docs = &t["tree"][1];
        assert_eq!(docs["n"], "docs");
        assert_eq!(docs["c"][0]["c"][0]["c"][0]["n"], "x.md", "{t}");
        assert_eq!(t["tree"][2]["c"][0]["n"], "main.rs");
        assert_eq!(t["tree"][0]["c"][0]["n"], "a", "{t}");
        assert_eq!(t["tree"][0]["c"][0]["c"], json!([]), "{t}");
    }

    #[test]
    fn upload_paths_stay_inside_the_target() {
        assert!(relative("a/b.txt").is_ok());
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "./a"] {
            assert!(relative(bad).is_err(), "{bad}");
        }
    }
}
