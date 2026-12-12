//! Preview of a local `.html` file inside the app.
//!
//! The page runs its own scripts, so it must never get the app's powers. It is
//! loaded in an iframe with `sandbox` but without `allow-same-origin`, which
//! gives it an opaque origin: it cannot reach the app's window, storage or
//! IPC. Its files come from the `pdhtml` custom protocol below, which serves
//! only the folder of that one `.html` file, only file types that a web page
//! needs, and never anything outside the folder (no `..`, no symlinks out).
//!
//! No server, no port, no process: the protocol is answered in-process.
//!
//! URL shape: `pdhtml://localhost/<session id>/<path in the folder>`
//! (`http://pdhtml.localhost/...` on Windows, where WebView2 maps custom
//! schemes that way).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::http::{header, Method, Request, Response, StatusCode};

pub const SCHEME: &str = "pdhtml";

/// Previews kept at once; opening one more drops the oldest.
const MAX_SESSIONS: usize = 8;
/// Largest unsaved editor buffer a preview holds.
const MAX_BUFFER: usize = 5 * 1024 * 1024;
/// Largest file the preview serves from disk.
const MAX_FILE: u64 = 20 * 1024 * 1024;

/// Sent with every response as a second line of defence: a URL opened outside
/// the iframe is still sandboxed. No `allow-same-origin`, no popups, no top
/// navigation.
const PREVIEW_CSP: &str = "sandbox allow-scripts allow-forms allow-modals";

struct Session {
    /// The folder of the `.html` file, canonical.
    root: PathBuf,
    /// The `.html` file's name inside `root`.
    entry: String,
    /// Unsaved editor text for the entry. None = read it from disk.
    buffer: Option<String>,
    /// Opening order, to drop the oldest session past the cap.
    opened: u64,
}

#[derive(Default)]
pub struct Registry {
    sessions: HashMap<String, Session>,
    counter: u64,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Session ids are made by the page with `crypto.randomUUID()`.
fn valid_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn is_html_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

fn base_url() -> &'static str {
    if cfg!(windows) {
        "http://pdhtml.localhost"
    } else {
        "pdhtml://localhost"
    }
}

impl Registry {
    /// Register a preview of the `.html` file at `path`. Returns the entry URL.
    fn open(&mut self, id: &str, path: &str, content: Option<String>) -> Result<String, String> {
        if !valid_id(id) {
            return Err("invalid preview id".into());
        }
        // Files on a server (ssh://...) have no folder here to serve from.
        if path.contains("://") || !Path::new(path).is_absolute() {
            return Err("Only local files can be previewed".into());
        }
        if content.as_ref().is_some_and(|c| c.len() > MAX_BUFFER) {
            return Err("This file is too large to preview".into());
        }
        let file = Path::new(path)
            .canonicalize()
            .map_err(|e| format!("Cannot open {path}: {e}"))?;
        if !file.is_file() {
            return Err(format!("{path} is not a file"));
        }
        let entry = file
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| is_html_name(n))
            .ok_or_else(|| "Only .html files can be previewed".to_string())?
            .to_string();
        let root = file
            .parent()
            .ok_or_else(|| "This file has no folder".to_string())?
            .to_path_buf();

        if !self.sessions.contains_key(id) && self.sessions.len() >= MAX_SESSIONS {
            if let Some(oldest) = self
                .sessions
                .iter()
                .min_by_key(|(_, s)| s.opened)
                .map(|(k, _)| k.clone())
            {
                self.sessions.remove(&oldest);
            }
        }
        self.counter += 1;
        let url = format!("{}/{}/{}", base_url(), id, encode_segment(&entry));
        self.sessions.insert(
            id.to_string(),
            Session {
                root,
                entry,
                buffer: content,
                opened: self.counter,
            },
        );
        Ok(url)
    }

    fn update(&mut self, id: &str, content: Option<String>) -> Result<(), String> {
        if content.as_ref().is_some_and(|c| c.len() > MAX_BUFFER) {
            return Err("This file is too large to preview".into());
        }
        let s = self
            .sessions
            .get_mut(id)
            .ok_or_else(|| "closed".to_string())?;
        s.buffer = content;
        Ok(())
    }

    fn close(&mut self, id: &str) {
        self.sessions.remove(id);
    }
}

#[tauri::command]
pub fn html_preview_open(
    id: String,
    path: String,
    content: Option<String>,
) -> Result<String, String> {
    registry()
        .lock()
        .map_err(|_| "preview state is unavailable".to_string())?
        .open(&id, &path, content)
}

#[tauri::command]
pub fn html_preview_update(id: String, content: Option<String>) -> Result<(), String> {
    registry()
        .lock()
        .map_err(|_| "preview state is unavailable".to_string())?
        .update(&id, content)
}

#[tauri::command]
pub fn html_preview_close(id: String) {
    if let Ok(mut r) = registry().lock() {
        r.close(&id);
    }
}

// ---- the protocol -----------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Refusal {
    BadRequest,
    Forbidden,
    NotFound,
    TooLarge,
    MethodNotAllowed,
}

impl Refusal {
    fn status(&self) -> StatusCode {
        match self {
            Refusal::BadRequest => StatusCode::BAD_REQUEST,
            Refusal::Forbidden => StatusCode::FORBIDDEN,
            Refusal::NotFound => StatusCode::NOT_FOUND,
            Refusal::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Refusal::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
        }
    }
}

/// The file types a previewed page may load, and the type each is served as.
/// Anything else (keys, `.env`, files without an extension) is refused.
fn mime_for(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "txt" | "csv" | "md" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

/// Percent-encode everything but RFC 3986 unreserved characters.
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Percent-decode. None for a broken escape or bytes that are not UTF-8.
fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `rest` (already decoded) as a file under `root`. Refused when it names
/// anything outside it: a `..`, an absolute path or drive prefix, or a symlink
/// that leads out. `root` must be canonical.
fn resolve_under(root: &Path, rest: &str) -> Result<PathBuf, Refusal> {
    if rest.contains('\0') {
        return Err(Refusal::BadRequest);
    }
    let rel = Path::new(rest);
    for c in rel.components() {
        match c {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err(Refusal::Forbidden),
        }
    }
    let full = root
        .join(rel)
        .canonicalize()
        .map_err(|_| Refusal::NotFound)?;
    if !full.starts_with(root) {
        return Err(Refusal::Forbidden);
    }
    let meta = std::fs::metadata(&full).map_err(|_| Refusal::NotFound)?;
    if !meta.is_file() {
        return Err(Refusal::NotFound);
    }
    if meta.len() > MAX_FILE {
        return Err(Refusal::TooLarge);
    }
    Ok(full)
}

/// What a request resolves to, decided while the registry is locked.
enum Target {
    /// The entry's unsaved buffer.
    Buffer(String),
    File(PathBuf),
    /// `/<id>` or `/<id>/`: send the browser to the entry.
    Redirect(String),
}

fn target(reg: &Registry, path: &str) -> Result<Target, Refusal> {
    let path = path.strip_prefix('/').unwrap_or(path);
    let (id, raw) = path.split_once('/').unwrap_or((path, ""));
    let s = reg.sessions.get(id).ok_or(Refusal::NotFound)?;
    if raw.is_empty() {
        return Ok(Target::Redirect(format!(
            "/{id}/{}",
            encode_segment(&s.entry)
        )));
    }
    let rest = decode(raw).ok_or(Refusal::BadRequest)?;
    let rest = rest.strip_prefix("./").unwrap_or(&rest);
    if rest == s.entry {
        if let Some(b) = &s.buffer {
            return Ok(Target::Buffer(b.clone()));
        }
    }
    resolve_under(&s.root, rest).map(Target::File)
}

// ---- preparing HTML for the frame -------------------------------------------

/// The helper every previewed page gets (links, shortcuts, annotate).
const SDK: &str = include_str!("../html-preview/sdk.js");

/// Elements whose content is raw text: never scanned for tags.
const RAW_TEXT: [&str; 10] = [
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "noscript",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
];

/// A start tag found by [`scan`].
struct StartTag {
    name: String,
    /// 0-based line of its `<`.
    line: usize,
    /// Where a new attribute goes: before `>`, or before `/>` when that marks
    /// a self-closing tag (it matters in inline SVG).
    insert_at: usize,
    /// Just past its `>`.
    end: usize,
    has_line_attr: bool,
}

fn count_lines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}

/// A small, forgiving HTML tokenizer: just enough to find start tags. Skips
/// comments, doctype and CDATA, end tags and the content of raw-text elements.
/// Quoted attribute values may hold `>`. Returns the start tags and, if any,
/// the end of the doctype.
fn scan(html: &str) -> (Vec<StartTag>, Option<usize>) {
    let b = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut tags = Vec::new();
    let mut doctype_end = None;
    let mut line = 0;
    let mut i = 0;
    // Jump to `to`, counting the lines passed on the way.
    let skip = |i: &mut usize, line: &mut usize, to: usize| {
        *line += count_lines(&html[*i..to]);
        *i = to;
    };
    while i < b.len() {
        if b[i] != b'<' {
            if b[i] == b'\n' {
                line += 1;
            }
            i += 1;
            continue;
        }
        let rest = &lower[i..];
        if rest.starts_with("<!--") {
            let to = rest.find("-->").map_or(b.len(), |p| i + p + 3);
            skip(&mut i, &mut line, to);
            continue;
        }
        if rest.starts_with("<![cdata[") {
            let to = rest.find("]]>").map_or(b.len(), |p| i + p + 3);
            skip(&mut i, &mut line, to);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</") {
            let to = rest.find('>').map_or(b.len(), |p| i + p + 1);
            if rest.starts_with("<!doctype") && to <= b.len() {
                doctype_end = Some(to);
            }
            skip(&mut i, &mut line, to);
            continue;
        }
        if !b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
            // A stray "<", as in "a < b".
            i += 1;
            continue;
        }
        let tag_line = line;
        let name_start = i + 1;
        let mut j = name_start;
        while j < b.len() && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>') {
            j += 1;
        }
        let name = lower[name_start..j].to_string();
        let name_end = j;
        let mut quote = None;
        while j < b.len() {
            let c = b[j];
            if c == b'\n' {
                line += 1;
            }
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => {}
                None if c == b'"' || c == b'\'' => quote = Some(c),
                None if c == b'>' => break,
                None => {}
            }
            j += 1;
        }
        if j >= b.len() {
            // Unterminated tag at the end of the file: leave the rest alone.
            break;
        }
        // "/>" self-closes only when the slash isn't the end of an unquoted
        // value, as in <a href=/x/>.
        let self_closing = j > name_end
            && b[j - 1] == b'/'
            && (j - 1 == name_end
                || matches!(b[j - 2], b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\''));
        tags.push(StartTag {
            insert_at: if self_closing { j - 1 } else { j },
            end: j + 1,
            has_line_attr: lower[i..j].contains("data-pd-line"),
            line: tag_line,
            name: name.clone(),
        });
        i = j + 1;
        if RAW_TEXT.contains(&name.as_str()) {
            let close = format!("</{name}");
            let to = lower[i..].find(&close).map_or(b.len(), |p| i + p);
            skip(&mut i, &mut line, to);
        }
    }
    (tags, doctype_end)
}

/// HTML on its way to the frame: every start tag from `<body>` on (all of
/// them when there is no `<body>`) gets `data-pd-line` with its source line,
/// so an annotation can point the agent at the right line; the helper script
/// goes first in `<head>`, ahead of the page's own scripts.
fn prepare_html(source: &str) -> String {
    let (tags, doctype_end) = scan(source);
    let from = tags.iter().position(|t| t.name == "body").unwrap_or(0);
    let sdk_at = tags
        .iter()
        .find(|t| t.name == "head")
        .or_else(|| tags.iter().find(|t| t.name == "html"))
        .map(|t| t.end)
        .or(doctype_end)
        .unwrap_or(0);

    let mut inserts: Vec<(usize, String)> = tags[from..]
        .iter()
        // <html> and <head> are never annotated.
        .filter(|t| !t.has_line_attr && t.name != "html" && t.name != "head")
        .map(|t| (t.insert_at, format!(" data-pd-line=\"{}\"", t.line)))
        .collect();
    inserts.push((sdk_at, format!("<script>{SDK}</script>")));
    // Stable: at one spot the attribute (earlier in the list) comes first.
    inserts.sort_by_key(|(at, _)| *at);

    let mut out = String::with_capacity(source.len() + SDK.len() + inserts.len() * 20);
    let mut last = 0;
    for (at, text) in inserts {
        out.push_str(&source[last..at]);
        out.push_str(&text);
        last = at;
    }
    out.push_str(&source[last..]);
    out
}

fn respond(status: StatusCode, mime: &str, body: Vec<u8>, head: bool) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_SECURITY_POLICY, PREVIEW_CSP)
        // The page's origin is opaque, so module scripts and fetch() of its
        // own files are cross-origin requests. Only this folder is reachable.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::REFERRER_POLICY, "no-referrer")
        .body(if head { Vec::new() } else { body })
        .unwrap_or_default()
}

fn refuse(r: Refusal) -> Response<Vec<u8>> {
    let status = r.status();
    respond(
        status,
        "text/plain; charset=utf-8",
        status
            .canonical_reason()
            .unwrap_or("refused")
            .as_bytes()
            .to_vec(),
        false,
    )
}

fn serve(reg: &Mutex<Registry>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let head = request.method() == Method::HEAD;
    if request.method() != Method::GET && !head {
        return refuse(Refusal::MethodNotAllowed);
    }
    let found = match reg.lock() {
        Ok(r) => target(&r, request.uri().path()),
        Err(_) => Err(Refusal::NotFound),
    };
    match found {
        Err(r) => refuse(r),
        Ok(Target::Redirect(to)) => Response::builder()
            .status(StatusCode::FOUND)
            .header(header::LOCATION, to)
            .header(header::CACHE_CONTROL, "no-store")
            .body(Vec::new())
            .unwrap_or_default(),
        Ok(Target::Buffer(text)) => respond(
            StatusCode::OK,
            "text/html; charset=utf-8",
            prepare_html(&text).into_bytes(),
            head,
        ),
        Ok(Target::File(path)) => {
            let Some(mime) = mime_for(&path) else {
                return refuse(Refusal::Forbidden);
            };
            match std::fs::read(&path) {
                Ok(bytes) if mime.starts_with("text/html") => {
                    let html = prepare_html(&String::from_utf8_lossy(&bytes));
                    respond(StatusCode::OK, mime, html.into_bytes(), head)
                }
                Ok(bytes) => respond(StatusCode::OK, mime, bytes, head),
                Err(_) => refuse(Refusal::NotFound),
            }
        }
    }
}

/// The `pdhtml` protocol handler (registered in lib.rs).
pub fn handle(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    serve(registry(), request)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// <tmp>/site/{index.html, style.css, img/a.png, .env, notes} and
    /// <tmp>/secret.txt next to (outside) the site folder.
    fn site() -> (Tmp, PathBuf) {
        // Tests run in parallel and the clock is too coarse to tell them
        // apart, so a counter keeps every folder distinct.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("pdhtml-{}-{n}", std::process::id()));
        let site = base.join("site");
        std::fs::create_dir_all(site.join("img")).unwrap();
        std::fs::write(site.join("index.html"), "<h1>disk</h1>").unwrap();
        std::fs::write(site.join("style.css"), "h1{}").unwrap();
        std::fs::write(site.join("img/a.png"), [137u8, 80, 78, 71]).unwrap();
        std::fs::write(site.join(".env"), "TOKEN=x").unwrap();
        std::fs::write(site.join("notes"), "no extension").unwrap();
        std::fs::write(base.join("secret.txt"), "outside").unwrap();
        let canonical = base.canonicalize().unwrap();
        (Tmp(base), canonical)
    }

    const ID: &str = "0123abcd-0000-4000-8000-00000000abcd";

    fn get(reg: &Mutex<Registry>, path: &str) -> Response<Vec<u8>> {
        let req = Request::builder()
            .method(Method::GET)
            .uri(format!("pdhtml://localhost{path}"))
            .body(Vec::new())
            .unwrap();
        serve(reg, &req)
    }

    fn opened(base: &Path, content: Option<&str>) -> Mutex<Registry> {
        let mut r = Registry::default();
        let file = base.join("site/index.html");
        r.open(ID, file.to_str().unwrap(), content.map(String::from))
            .unwrap();
        Mutex::new(r)
    }

    #[test]
    fn open_returns_the_entry_url_and_validates_input() {
        let (_t, base) = site();
        let mut r = Registry::default();
        let file = base.join("site/index.html");
        let url = r.open(ID, file.to_str().unwrap(), None).unwrap();
        assert_eq!(url, format!("{}/{ID}/index.html", base_url()));
        assert!(r.open("not-a-uuid", file.to_str().unwrap(), None).is_err());
        assert!(r.open(ID, "ssh://box/home/me/a.html", None).is_err());
        assert!(r.open(ID, "relative/a.html", None).is_err());
        let css = base.join("site/style.css");
        assert!(r.open(ID, css.to_str().unwrap(), None).is_err());
        let big = "x".repeat(MAX_BUFFER + 1);
        assert!(r.open(ID, file.to_str().unwrap(), Some(big)).is_err());
    }

    #[test]
    fn serves_the_buffer_for_the_entry_with_sandbox_headers() {
        let (_t, base) = site();
        let reg = opened(&base, Some("<h1>buffer</h1>"));
        let res = get(&reg, &format!("/{ID}/index.html"));
        assert_eq!(res.status(), StatusCode::OK);
        let body = String::from_utf8(res.body().clone()).unwrap();
        assert!(
            body.ends_with("<h1 data-pd-line=\"0\">buffer</h1>"),
            "{body}"
        );
        assert!(body.contains("window.__pdSdk"));
        let h = res.headers();
        assert_eq!(h[header::CONTENT_SECURITY_POLICY], PREVIEW_CSP);
        assert_eq!(h[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert!(h[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html"));
        // Saved again: back to the disk copy.
        reg.lock().unwrap().update(ID, None).unwrap();
        let disk = get(&reg, &format!("/{ID}/index.html"));
        assert!(String::from_utf8_lossy(disk.body()).ends_with(">disk</h1>"));
    }

    #[test]
    fn serves_sibling_files_with_their_type() {
        let (_t, base) = site();
        let reg = opened(&base, None);
        let css = get(&reg, &format!("/{ID}/style.css"));
        assert_eq!(css.status(), StatusCode::OK);
        assert_eq!(
            css.headers()[header::CONTENT_TYPE],
            "text/css; charset=utf-8"
        );
        let png = get(&reg, &format!("/{ID}/img/a.png"));
        assert_eq!(png.headers()[header::CONTENT_TYPE], "image/png");
        let encoded = get(&reg, &format!("/{ID}/img%2Fa.png"));
        assert_eq!(encoded.status(), StatusCode::OK);
    }

    #[test]
    fn refuses_anything_outside_the_folder_or_off_the_allowlist() {
        let (_t, base) = site();
        let reg = opened(&base, None);
        for (path, want) in [
            ("/../secret.txt", StatusCode::FORBIDDEN),
            ("/%2e%2e/secret.txt", StatusCode::FORBIDDEN),
            ("/img/..%2F..%2Fsecret.txt", StatusCode::FORBIDDEN),
            ("/%2Fetc%2Fhosts", StatusCode::FORBIDDEN),
            ("/.env", StatusCode::FORBIDDEN),
            ("/notes", StatusCode::FORBIDDEN),
            ("/missing.css", StatusCode::NOT_FOUND),
            ("/img", StatusCode::NOT_FOUND),
            ("/bad%zz.css", StatusCode::BAD_REQUEST),
        ] {
            let res = get(&reg, &format!("/{ID}{path}"));
            assert_eq!(res.status(), want, "{path}");
        }
        // Unknown session.
        let other = "ffffffff-0000-4000-8000-00000000ffff";
        assert_eq!(
            get(&reg, &format!("/{other}/index.html")).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_of_the_folder_is_refused() {
        let (_t, base) = site();
        std::os::unix::fs::symlink(base.join("secret.txt"), base.join("site/link.txt")).unwrap();
        let reg = opened(&base, None);
        assert_eq!(
            get(&reg, &format!("/{ID}/link.txt")).status(),
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn the_session_root_redirects_to_the_entry() {
        let (_t, base) = site();
        let reg = opened(&base, None);
        for path in [format!("/{ID}"), format!("/{ID}/")] {
            let res = get(&reg, &path);
            assert_eq!(res.status(), StatusCode::FOUND);
            assert_eq!(res.headers()[header::LOCATION], format!("/{ID}/index.html"));
        }
    }

    #[test]
    fn only_get_and_head_are_served() {
        let (_t, base) = site();
        let reg = opened(&base, None);
        let post = Request::builder()
            .method(Method::POST)
            .uri(format!("pdhtml://localhost/{ID}/index.html"))
            .body(Vec::new())
            .unwrap();
        assert_eq!(serve(&reg, &post).status(), StatusCode::METHOD_NOT_ALLOWED);
        let head = Request::builder()
            .method(Method::HEAD)
            .uri(format!("pdhtml://localhost/{ID}/index.html"))
            .body(Vec::new())
            .unwrap();
        let res = serve(&reg, &head);
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.body().is_empty());
    }

    #[test]
    fn closing_stops_serving_and_the_cap_drops_the_oldest() {
        let (_t, base) = site();
        let reg = opened(&base, None);
        reg.lock().unwrap().close(ID);
        assert_eq!(
            get(&reg, &format!("/{ID}/index.html")).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            reg.lock().unwrap().update(ID, None),
            Err("closed".to_string())
        );

        let mut r = Registry::default();
        let file = base.join("site/index.html");
        let ids: Vec<String> = (0..=MAX_SESSIONS)
            .map(|i| format!("0123abcd-0000-4000-8000-{i:012x}"))
            .collect();
        for id in &ids {
            r.open(id, file.to_str().unwrap(), None).unwrap();
        }
        assert_eq!(r.sessions.len(), MAX_SESSIONS);
        assert!(!r.sessions.contains_key(&ids[0]), "the oldest is dropped");
        assert!(r.sessions.contains_key(&ids[MAX_SESSIONS]));
    }

    #[test]
    fn percent_coding_round_trips() {
        assert_eq!(encode_segment("a b/é.html"), "a%20b%2F%C3%A9.html");
        assert_eq!(decode("a%20b%2F%C3%A9.html").as_deref(), Some("a b/é.html"));
        assert_eq!(decode("%zz"), None);
        assert_eq!(decode("%4"), None);
        assert_eq!(decode("%FF"), None);
    }

    /// The attributes `prepare_html` adds, as (tag name, line) in order.
    fn lines_of(out: &str) -> Vec<(String, usize)> {
        scan(out)
            .0
            .into_iter()
            .filter_map(|t| {
                let open = out[..t.end].rfind('<')?;
                let tag = &out[open..t.end];
                let at = tag.find("data-pd-line=\"")? + 14;
                let n = tag[at..at + tag[at..].find('"')?].parse().ok()?;
                Some((t.name, n))
            })
            .collect()
    }

    fn strip_sdk(out: &str) -> String {
        out.replacen(&format!("<script>{SDK}</script>"), "", 1)
    }

    #[test]
    fn the_sdk_can_be_inlined() {
        assert!(!SDK.to_ascii_lowercase().contains("</script"));
    }

    #[test]
    fn tags_from_body_on_get_their_source_line() {
        let html = "<!DOCTYPE html>\n<html>\n<head><title>T</title></head>\n<body>\n  <h1 class=\"a\">Hi</h1>\n  <p>one\n  two</p>\n</body></html>";
        let out = prepare_html(html);
        assert_eq!(
            lines_of(&out),
            vec![("body".into(), 3), ("h1".into(), 4), ("p".into(), 5)]
        );
        // The SDK sits right after <head>, before anything else in it.
        assert!(out.contains("<head><script>"));
        assert!(strip_sdk(&out).contains("<head><title>T</title></head>"));
    }

    #[test]
    fn quotes_comments_and_raw_text_are_respected() {
        let html = concat!(
            "<body>\n",
            "<div title=\"a > b\" data-x='c > d'>x</div>\n",
            "<!-- <span>not a tag</span>\n -->\n",
            "<script>if (a < b) { s = \"<div>\"; }</script>\n",
            "<STYLE>p > a { }</STYLE>\n",
            "<textarea><b>raw</b></textarea>\n",
            "<em>end</em>"
        );
        let out = strip_sdk(&prepare_html(html));
        let names: Vec<String> = lines_of(&out).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["body", "div", "script", "style", "textarea", "em"]);
        assert!(out.contains("<div title=\"a > b\" data-x='c > d' data-pd-line=\"1\">"));
        assert!(out.contains("<em data-pd-line=\"7\">"));
        assert!(out.contains("s = \"<div>\""), "script text untouched");
    }

    #[test]
    fn self_closing_tags_keep_their_slash() {
        let html = "<body><br/><img src=\"a.png\"/><svg><circle r=\"1\" /></svg><a href=/x/>l</a>";
        let out = strip_sdk(&prepare_html(html));
        assert!(out.contains("<br data-pd-line=\"0\"/>"), "{out}");
        assert!(
            out.contains("<img src=\"a.png\" data-pd-line=\"0\"/>"),
            "{out}"
        );
        assert!(
            out.contains("<circle r=\"1\"  data-pd-line=\"0\"/>")
                || out.contains("<circle r=\"1\" data-pd-line=\"0\" />"),
            "{out}"
        );
        // The slash belongs to the unquoted value here, not to the tag.
        assert!(out.contains("<a href=/x/ data-pd-line=\"0\">"), "{out}");
    }

    #[test]
    fn without_body_every_tag_is_marked_and_the_sdk_follows_the_doctype() {
        let out = prepare_html("<!doctype html>\n<p>a</p>\n<p>b</p>");
        assert!(out.starts_with("<!doctype html><script>"));
        assert_eq!(lines_of(&out), vec![("p".into(), 1), ("p".into(), 2)]);
        let bare = prepare_html("<p>x</p>");
        assert!(bare.starts_with("<script>"));
        let html_only = prepare_html("<html lang=en><p>x</p></html>");
        assert!(html_only.starts_with("<html lang=en><script>"));
    }

    #[test]
    fn odd_input_never_panics_and_attributes_are_not_doubled() {
        assert!(prepare_html("").starts_with("<script>"));
        let broken = strip_sdk(&prepare_html("<body><div class=\"x"));
        assert!(broken.ends_with("<div class=\"x"), "{broken}");
        let twice = strip_sdk(&prepare_html("<body><p data-pd-line=\"9\">x</p>"));
        assert_eq!(twice.matches("data-pd-line").count(), 2, "{twice}");
        let stray = strip_sdk(&prepare_html("<body>a < b <3 <p>x</p>"));
        assert!(stray.contains("a < b <3 <p data-pd-line=\"0\">"), "{stray}");
        // Multi-byte text before a tag keeps byte offsets right.
        let uni = strip_sdk(&prepare_html("<body>é ü 日本\n<b>x</b>"));
        assert!(uni.contains("日本\n<b data-pd-line=\"1\">"), "{uni}");
    }
}
