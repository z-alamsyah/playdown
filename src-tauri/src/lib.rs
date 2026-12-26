mod agent_setup;
mod agent_usage;
mod agentcfg;
mod app_update;
mod bridge;
mod claude_history;
mod claude_session;
mod git;
mod html_preview;
mod meter_bridge;
mod keep_awake;
mod limits;
mod meters;
mod proc;
mod remote;
mod rpc;
mod server_fs;
mod servers;
#[cfg(unix)]
mod shell_env;
mod skills;
mod term_claude;
mod terminal;
mod procs;
mod quota;
mod voice;

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use notify::{EventKind, RecursiveMode, Watcher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::{Emitter, Manager};

/// Monotonic counter for unique secondary-window labels (win-1, win-2, …).
static WIN_SEQ: AtomicU32 = AtomicU32::new(1);

/// Holds the active recursive filesystem watcher; replaced (old one dropped →
/// its thread stops) each time the workspace root changes.
#[derive(Default)]
struct FsWatcher(Mutex<Option<notify::RecommendedWatcher>>);

/// The folder path passed on the command line at launch (`playdown <path>`).
struct LaunchPath(Option<String>);

/// Folders waiting for the window that was opened for them (by label): a
/// device asked the computer to open a project (bridge `workspace_open`).
#[derive(Default)]
struct PendingFolders(std::sync::Mutex<std::collections::HashMap<String, String>>);

/// Resolve the first directory argument from an argv list.
fn dir_arg(args: &[String]) -> Option<String> {
    args.iter()
        .skip(1)
        .find(|a| !a.starts_with('-') && Path::new(a).is_dir())
        .cloned()
}

/// A node in the markdown file tree returned to the frontend.
#[derive(Serialize)]
struct FileNode {
    name: String,
    path: String,
    is_dir: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    children: Option<Vec<FileNode>>,
}

// Heavy / noise directories are still skipped even though dotfiles are shown.
const SKIP_DIRS: [&str; 8] = [
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".svelte-kit",
    ".next",
    ".cache",
];

/// Most entries one folder tree may hold. A bigger folder (a workspace of
/// many repos has millions) is cut by depth instead, so the window never
/// waits on, or holds in memory, a tree nobody can scroll through.
const MAX_TREE_NODES: usize = 60_000;

/// What `build_tree` has left to spend, and whether it stopped short.
struct Walk {
    left: usize,
    /// A folder at the depth limit was not opened.
    cut: bool,
}

/// Recursively build the file tree (all files and folders, including
/// dotfiles like `.claude` / `.gitignore`), `depth` levels deep. Only the
/// heavy build/VCS directories in `SKIP_DIRS` are pruned. `None` once the
/// entry budget runs out.
fn build_tree(dir: &Path, depth: u32, w: &mut Walk) -> Option<Vec<FileNode>> {
    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return Some(Vec::new()),
    };

    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();

    let mut nodes: Vec<FileNode> = Vec::new();
    for path in paths {
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            if w.left == 0 {
                return None;
            }
            w.left -= 1;
            let children = if depth > 1 {
                build_tree(&path, depth - 1, w)?
            } else {
                w.cut = true;
                Vec::new()
            };
            nodes.push(FileNode {
                name,
                path: path.to_string_lossy().into_owned(),
                is_dir: true,
                children: Some(children),
            });
        } else {
            if w.left == 0 {
                return None;
            }
            w.left -= 1;
            nodes.push(FileNode {
                name,
                path: path.to_string_lossy().into_owned(),
                is_dir: false,
                children: None,
            });
        }
    }

    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Some(nodes)
}

#[derive(Serialize)]
struct TreeResult {
    nodes: Vec<FileNode>,
    /// The folder was too big to list whole: deeper levels are left out.
    truncated: bool,
}

/// The whole tree when it fits `MAX_TREE_NODES`; otherwise the deepest cut
/// that does, so every top-level folder is still there.
fn tree_within_budget(p: &Path) -> TreeResult {
    tree_with_limit(p, MAX_TREE_NODES)
}

/// How many levels, counted from the top, fit in `max` entries (`u32::MAX`
/// when everything fits). One pass over the folders, a level at a time, and it
/// stops reading as soon as a level would not fit, so the cost stays near
/// `max` however big the folder is. Never less than 1: the top level is
/// always shown.
fn fitting_depth(root: &Path, max: usize) -> u32 {
    let mut level = vec![root.to_path_buf()];
    let mut total = 0usize;
    let mut depth = 0u32;
    while !level.is_empty() {
        let mut next = Vec::new();
        for dir in &level {
            let Ok(read) = fs::read_dir(dir) else { continue };
            for entry in read.flatten() {
                let path = entry.path();
                let is_dir = path.is_dir();
                if is_dir && entry.file_name().to_str().is_some_and(|n| SKIP_DIRS.contains(&n)) {
                    continue;
                }
                total += 1;
                if total > max {
                    return depth.max(1);
                }
                if is_dir {
                    next.push(path);
                }
            }
        }
        depth += 1;
        level = next;
    }
    u32::MAX
}

fn tree_with_limit(p: &Path, max: usize) -> TreeResult {
    build_capped(p, fitting_depth(p, max), max)
}

/// Build to `depth`, spending at most `max` entries. `fitting_depth` counted
/// the levels with the same rules, so the budget only runs out if the folder
/// grew between the two passes; then fall back to the top level alone, which
/// is always shown (so it may exceed `max`).
fn build_capped(p: &Path, depth: u32, max: usize) -> TreeResult {
    let left = if depth <= 1 { usize::MAX } else { max };
    let mut w = Walk { left, cut: false };
    match build_tree(p, depth, &mut w) {
        Some(nodes) => TreeResult { nodes, truncated: w.cut },
        None => {
            let mut top = Walk { left: usize::MAX, cut: false };
            let nodes = build_tree(p, 1, &mut top).unwrap_or_default();
            TreeResult { nodes, truncated: true }
        }
    }
}

/// Runs off the main thread: a big folder must not freeze the window.
#[tauri::command]
async fn list_dir_tree(path: String) -> Result<TreeResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Path::new(&path);
        if !p.is_dir() {
            return Err(format!("Not a directory: {path}"));
        }
        Ok(tree_within_budget(p))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn is_dir(path: String) -> bool {
    Path::new(&path).is_dir()
}

/// Where a path written in a chat points, if it exists here: `~` is the home
/// folder and a relative path is taken from `base` (the session's folder).
#[derive(serde::Serialize, Debug, PartialEq)]
struct PathInfo {
    path: String,
    dir: bool,
}

/// `full` spelled as the file tree spells it: no `./`, no `..`, no slash at the
/// end. One file then has one path, so it opens in one tab and its row is found.
fn tidy(full: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    let mut up = false;
    for c in full.components() {
        if c == Component::ParentDir {
            up = true;
            out.pop();
        } else {
            out.push(c);
        }
    }
    // `..` after a symlink leads somewhere else than the text says.
    if up && !matches!((fs::canonicalize(full), fs::canonicalize(&out)), (Ok(a), Ok(b)) if a == b) {
        return full.to_path_buf();
    }
    out
}

/// Biggest file the chat opens in the editor by itself.
const MAX_OPEN_TEXT: u64 = 2 << 20;

/// Can the editor show this file: small, and text (no NUL byte, valid UTF-8 in
/// its first 8 KB)? Its own command, for when a path is clicked: reading a file
/// can make macOS ask for access, or a cloud folder download it, which a path
/// that is only mentioned in a chat must not do.
#[tauri::command(async)]
fn is_text_file(path: PathBuf) -> bool {
    use std::io::Read;
    if !fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_OPEN_TEXT) {
        return false;
    }
    let mut buf = [0u8; 8192];
    let Ok(n) = fs::File::open(path).and_then(|mut f| f.read(&mut buf)) else {
        return false;
    };
    let head = &buf[..n];
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // A character cut off by the 8 KB limit is fine; a bad byte is not.
        Err(e) => e.error_len().is_none() && n == buf.len(),
    }
}

fn resolve_path(raw: &str, base: Option<&str>) -> Option<PathInfo> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }
    let home = || std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok();
    let full = if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
        PathBuf::from(home()?).join(raw[1..].trim_start_matches(['/', '\\']))
    } else if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        // An empty base would mean the folder the app itself runs in.
        PathBuf::from(base.filter(|b| !b.trim().is_empty())?).join(raw)
    };
    let dir = fs::metadata(&full).ok()?.is_dir();
    Some(PathInfo { path: tidy(&full).to_string_lossy().into_owned(), dir })
}

#[tauri::command]
fn path_info(path: String, base: Option<String>) -> Option<PathInfo> {
    resolve_path(&path, base.as_deref())
}

#[tauri::command]
fn read_file(path: String) -> Result<String, String> {
    fs::read_to_string(&path).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_file(path: String, contents: String) -> Result<(), String> {
    fs::write(&path, contents).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_file(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.exists() {
        return Err("A file with that name already exists".into());
    }
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&path, "").map_err(|e| e.to_string())
}

#[tauri::command]
fn create_dir(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.exists() {
        return Err("A folder with that name already exists".into());
    }
    fs::create_dir_all(&path).map_err(|e| e.to_string())
}

/// Pick a non-colliding path in `dir` for `name`, appending " (n)" before the
/// extension if needed.
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let np = Path::new(name);
    let stem = np.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = np.extension().and_then(|s| s.to_str());
    let mut i = 1;
    loop {
        let fname = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let cand = dir.join(fname);
        if !cand.exists() {
            return cand;
        }
        i += 1;
    }
}

/// Import an external file (dropped from Finder/Explorer) into `dir`, writing
/// the given base64 bytes. Auto-suffixes the name on collision; returns the
/// final path.
#[tauri::command]
fn import_file(dir: String, name: String, data_base64: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|e| e.to_string())?;
    let dir_p = Path::new(&dir);
    if !dir_p.is_dir() {
        return Err(format!("Not a directory: {dir}"));
    }
    let dest = unique_path(dir_p, &name);
    fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Move a file or folder to the OS trash (recoverable).
#[tauri::command]
fn delete_path(path: String) -> Result<(), String> {
    trash::delete(&path).map_err(|e| e.to_string())
}

/// Rename (or move) a file/folder.
#[tauri::command]
fn rename_path(from: String, to: String) -> Result<(), String> {
    if Path::new(&to).exists() {
        return Err("A file or folder with that name already exists".into());
    }
    fs::rename(&from, &to).map_err(|e| e.to_string())
}

/// Read an image and return it as a base64 data URL (reliable on any path).
#[tauri::command]
fn read_image_data_url(path: String) -> Result<String, String> {
    use base64::Engine;
    let p = Path::new(&path);
    let meta = fs::metadata(p).map_err(|e| e.to_string())?;
    if meta.len() > 25 * 1024 * 1024 {
        return Err("Image too large to preview (>25 MB)".into());
    }
    let bytes = fs::read(p).map_err(|e| e.to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{};base64,{b64}", image_mime(p)))
}

/// The MIME type for an image file, by its extension.
pub(crate) fn image_mime(p: &Path) -> &'static str {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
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

#[tauri::command]
fn get_launch_path(window: tauri::Window, state: tauri::State<LaunchPath>, pending: tauri::State<PendingFolders>) -> Option<String> {
    if let Some(p) = pending.0.lock().unwrap().remove(window.label()) {
        return Some(p);
    }
    state.0.clone()
}

/// One content match for the global search palette.
#[derive(Serialize)]
struct SearchMatch {
    path: String,
    /// 0-based line index.
    line: u32,
    /// Trimmed line excerpt (capped).
    text: String,
}

/// Case-insensitive substring search across all text files in the workspace
/// (same directory pruning as the file tree). Caps results and file size so
/// a runaway query can't hurt; binary files fail UTF-8 read and are skipped.
#[tauri::command]
fn search_in_files(root: String, query: String) -> Result<Vec<SearchMatch>, String> {
    const MAX_RESULTS: usize = 500;
    const MAX_FILE_SIZE: u64 = 1_500_000;
    let q = query.to_lowercase();
    if q.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<SearchMatch> = Vec::new();
    let mut stack = vec![PathBuf::from(&root)];
    while let Some(dir) = stack.pop() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        for entry in read.filter_map(|e| e.ok()) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
                continue;
            }
            if entry.metadata().map(|m| m.len() > MAX_FILE_SIZE).unwrap_or(true) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else { continue };
            for (i, line) in content.lines().enumerate() {
                if line.to_lowercase().contains(&q) {
                    out.push(SearchMatch {
                        path: path.to_string_lossy().into_owned(),
                        line: i as u32,
                        text: line.trim().chars().take(200).collect(),
                    });
                    if out.len() >= MAX_RESULTS {
                        return Ok(out);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// True when `path` is inside a git work tree (enables "Diff vs HEAD").
#[tauri::command]
fn is_git_repo(path: String) -> bool {
    std::process::Command::new("git")
        .current_dir(&path)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Content of a file at HEAD (left side of "Diff vs HEAD"). `.output()`
/// waits for the child, so no zombie processes.
#[tauri::command]
fn git_head_content(root: String, path: String) -> Result<String, String> {
    let rel = Path::new(&path)
        .strip_prefix(&root)
        .map_err(|_| "File is outside the workspace".to_string())?;
    let spec = format!("HEAD:./{}", rel.to_string_lossy().replace('\\', "/"));
    let out = std::process::Command::new("git")
        .current_dir(&root)
        .arg("show")
        .arg(&spec)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Watch `path` recursively; emit `fs-change` with the affected paths when
/// files are modified/created/removed (so open docs auto-reload + the tree
/// refreshes). Replaces any previous watcher.
#[tauri::command]
fn watch_dir(
    app: tauri::AppHandle,
    state: tauri::State<FsWatcher>,
    path: String,
) -> Result<(), String> {
    let app2 = app.clone();
    let asked = rpc::AskedPath::new(&path);
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(
                ev.kind,
                EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
            ) {
                let paths: Vec<String> = ev
                    .paths
                    .iter()
                    .map(|p| asked.map(&p.to_string_lossy()))
                    .collect();
                if !paths.is_empty() {
                    let _ = app2.emit("fs-change", paths);
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(Path::new(&path), RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    *state.0.lock().unwrap() = Some(watcher);
    Ok(())
}

/// Open a new, independent Playdown window (its own webview → its own project,
/// tabs, terminal, and per-window settings). Shared by the command + File menu.
fn open_new_window(app: &tauri::AppHandle) -> Result<(), String> {
    open_window(app, None).map(|_| ())
}

/// A new window, optionally opening `folder` as its project. Returns its label.
pub(crate) fn open_window(app: &tauri::AppHandle, folder: Option<String>) -> Result<String, String> {
    let n = WIN_SEQ.fetch_add(1, Ordering::Relaxed);
    let label = format!("win-{n}");
    if let Some(f) = folder {
        app.state::<PendingFolders>().0.lock().unwrap().insert(label.clone(), f);
    }
    #[allow(unused_mut)]
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
            .title("Playdown")
            .inner_size(1100.0, 720.0)
            .min_inner_size(600.0, 400.0);
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .hidden_title(true)
            .title_bar_style(tauri::TitleBarStyle::Overlay);
    }
    if let Err(e) = builder.build() {
        app.state::<PendingFolders>().0.lock().unwrap().remove(&label);
        return Err(e.to_string());
    }
    Ok(label)
}

#[tauri::command]
fn new_window(app: tauri::AppHandle) -> Result<(), String> {
    open_new_window(&app)
}

/// Copy an external file (dragged from Finder/Explorer) into `dir`,
/// auto-suffixing the name on collision. Returns the new path.
#[tauri::command]
fn copy_into(src: String, dir: String) -> Result<String, String> {
    let src_p = Path::new(&src);
    let name = src_p
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid source name".to_string())?;
    let dir_p = Path::new(&dir);
    if !dir_p.is_dir() {
        return Err(format!("Not a directory: {dir}"));
    }
    let dest = unique_path(dir_p, name);
    fs::copy(src_p, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Open a file (e.g. .html) in the OS default handler — a browser for HTML.
/// Uses `.status()` so the launcher child is reaped (no zombie process).
#[tauri::command]
fn open_in_browser(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let res = std::process::Command::new("open").arg(&path).status();
    #[cfg(target_os = "windows")]
    let res = std::process::Command::new("cmd")
        .args(["/C", "start", "", &path])
        .status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = std::process::Command::new("xdg-open").arg(&path).status();
    match res {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("opener exited: {s}")),
        Err(e) => Err(e.to_string()),
    }
}

/// Build the app menu (File ▸ New Window) and wire its events.
fn setup_menu(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let h = app.handle().clone();

    let new_win = MenuItemBuilder::new("New Window")
        .id("new_window")
        .accelerator("CmdOrCtrl+Shift+N")
        .build(&h)?;
    let file = SubmenuBuilder::new(&h, "File")
        .item(&new_win)
        .separator()
        .close_window()
        .build()?;

    let mut mb = MenuBuilder::new(&h);
    #[cfg(target_os = "macos")]
    {
        let app_menu = SubmenuBuilder::new(&h, "Playdown")
            .about(None)
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        let edit = SubmenuBuilder::new(&h, "Edit")
            .undo()
            .redo()
            .separator()
            .cut()
            .copy()
            .paste()
            .select_all()
            .build()?;
        let window = SubmenuBuilder::new(&h, "Window")
            .minimize()
            .separator()
            .close_window()
            .build()?;
        mb = mb.items(&[&app_menu, &file, &edit, &window]);
    }
    #[cfg(not(target_os = "macos"))]
    {
        mb = mb.item(&file);
    }

    let menu = mb.build()?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id().0.as_str() == "new_window" {
            let _ = open_new_window(app);
        }
    });
    Ok(())
}

/// Folders the `playdown` command goes in, in order of preference.
#[cfg(unix)]
fn cli_dirs() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    vec![
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        format!("{home}/.local/bin"),
    ]
}

/// Playdown's own `playdown` scripts: only these are reported or removed,
/// never another program of that name.
#[cfg(unix)]
fn own_cli_paths() -> Vec<String> {
    cli_dirs()
        .into_iter()
        .map(|d| format!("{d}/playdown"))
        .filter(|p| {
            fs::read_to_string(p)
                .map(|s| s.contains("open -a Playdown"))
                .unwrap_or(false)
        })
        .collect()
}

/// Where the `playdown` command is installed, if it is.
#[cfg(unix)]
#[tauri::command]
fn cli_status() -> Option<String> {
    own_cli_paths().into_iter().next()
}

#[cfg(unix)]
#[tauri::command]
fn uninstall_cli() -> Result<(), String> {
    let paths = own_cli_paths();
    if paths.is_empty() {
        return Err("The playdown command is not installed.".into());
    }
    for p in paths {
        fs::remove_file(&p).map_err(|e| format!("{p}: {e}"))?;
    }
    Ok(())
}

#[cfg(not(unix))]
#[tauri::command]
fn cli_status() -> Option<String> {
    None
}

#[cfg(not(unix))]
#[tauri::command]
fn uninstall_cli() -> Result<(), String> {
    Err("The 'playdown' command installer is macOS/Linux only.".into())
}

#[cfg(unix)]
#[tauri::command]
fn install_cli() -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let script = "#!/bin/sh\n\
BIN=\"/Applications/Playdown.app/Contents/MacOS/playdown\"\n\
case \"$1\" in\n\
  --version|-v|--help|-h|--update) exec \"$BIN\" \"$1\" ;;\n\
esac\n\
target=\"${1:-.}\"\n\
abs=$(cd \"$target\" 2>/dev/null && pwd) || abs=\"$target\"\n\
open -a Playdown --args \"$abs\"\n";
    for dir in cli_dirs() {
        let _ = fs::create_dir_all(&dir);
        if !Path::new(&dir).is_dir() {
            continue;
        }
        let dest = format!("{dir}/playdown");
        if fs::write(&dest, script).is_ok() {
            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
            return Ok(dest);
        }
    }
    Err("No writable PATH dir (tried /opt/homebrew/bin, /usr/local/bin, ~/.local/bin)".into())
}

#[cfg(not(unix))]
#[tauri::command]
fn install_cli() -> Result<String, String> {
    Err("The 'playdown' command installer is macOS/Linux only.".into())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launch = LaunchPath(dir_arg(&std::env::args().collect::<Vec<_>>()));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(dir) = dir_arg(&argv) {
                let _ = app.emit("cli-open", dir);
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .manage(launch)
        .manage(PendingFolders::default())
        .manage(terminal::TerminalState::default())
        .manage(claude_session::ClaudeState::default())
        .manage(bridge::Hub::default())
        .manage(remote::Companion::default())
        .manage(FsWatcher::default())
        // HTML previews: files of one folder for a sandboxed iframe. Answered
        // off the main thread; no server or port is involved.
        .register_asynchronous_uri_scheme_protocol(html_preview::SCHEME, |_ctx, request, responder| {
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(html_preview::handle(&request));
            });
        })
        .setup(|app| {
            setup_menu(app)?;
            meter_bridge::init(app.handle());
            // One look for leftovers of a fetch, off the main thread.
            tauri::async_runtime::spawn_blocking(agentcfg::startup);
            let hub = app.state::<bridge::Hub>().inner().clone();
            let servers = servers::Servers::new(std::sync::Arc::new(servers::TauriSink {
                app: app.handle().clone(),
                hub,
            }));
            app.manage(server_fs::ServerFs::new(
                servers.clone(),
                std::sync::Arc::new(server_fs::TauriFsSink {
                    app: app.handle().clone(),
                }),
            ));
            app.manage(servers);
            Ok(())
        })
        // A closed window takes its terminals with it, local and remote.
        // Servers first: sessions it adopted there are left running rather
        // than hung up, which the terminal list alone would do.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let app = window.app_handle();
                if let Some(h) = app.try_state::<bridge::Hub>() {
                    h.drop_window(window.label());
                }
                if let Some(s) = app.try_state::<std::sync::Arc<servers::Servers>>() {
                    s.release_window(window.label());
                }
                if let Some(f) = app.try_state::<std::sync::Arc<server_fs::ServerFs>>() {
                    f.release_window(window.label());
                }
                keep_awake::window_closed(app, window.label());
                app.state::<terminal::TerminalState>()
                    .release_window(window.label());
                app.state::<claude_session::ClaudeState>()
                    .release_window(window.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_dir_tree,
            meters::sys_sample,
            agent_setup::agent_providers,
            agent_setup::claude_meter_connect,
            agentcfg::agentcfg_scan,
            agentcfg::agentcfg_plan,
            agentcfg::agentcfg_apply,
            agentcfg::agentcfg_rule_diff,
            agentcfg::agentcfg_repo_fetch,
            agentcfg::agentcfg_repo_install,
            agentcfg::agentcfg_repo_cancel,
            keep_awake::keep_awake_get,
            keep_awake::keep_awake_set,
            keep_awake::keep_awake_agents,
            agent_usage::agent_usage,
            meter_bridge::agent_meters,
            voice::voice_status,
            voice::voice_transcribe,
            voice::voice_install_cli,
            voice::voice_download_model,
            voice::voice_download_progress,
            voice::voice_setup_stop,
            procs::top_processes,
            procs::kill_process,
            quota::quota_status,
            quota::quota_install,
            quota::quota_install_node,
            quota::quota_setup_stop,
            quota::quota_uninstall,
            quota::quota_auth,
            quota::quota_read,
            quota::quota_allow_keychain,
            quota::agent_folder_add,
            quota::agent_folders_found,
            is_dir,
            path_info,
            is_text_file,
            read_file,
            write_file,
            create_file,
            create_dir,
            import_file,
            delete_path,
            rename_path,
            read_image_data_url,
            get_launch_path,
            search_in_files,
            is_git_repo,
            git_head_content,
            git::git_worktree_list,
            git::git_worktree_add,
            git::git_worktree_remove,
            git::gh_pr_list,
            git::gh_pr_worktree,
            html_preview::html_preview_open,
            html_preview::html_preview_update,
            html_preview::html_preview_close,
            skills::list_skills,
            watch_dir,
            copy_into,
            open_in_browser,
            new_window,
            install_cli,
            cli_status,
            uninstall_cli,
            terminal::default_shell,
            terminal::term_open,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_close,
            term_claude::term_claude,
            term_claude::term_claude_take,
            claude_session::claude_prepare,
            claude_session::claude_open,
            claude_session::claude_send,
            claude_session::claude_close,
            claude_history::claude_history_list,
            claude_history::claude_history_page,
            claude_history::claude_history_read,
            claude_history::claude_session_title,
            claude_history::claude_subagents,
            claude_history::claude_subagent_read,
            claude_history::claude_workflow_read,
            claude_history::claude_workflow_steps,
            servers::server_connect,
            servers::server_cancel,
            servers::server_disconnect,
            servers::server_tailscale_peers,
            server_fs::server_fs,
            server_fs::server_read_text,
            server_fs::server_read_data_url,
            server_fs::server_write_text,
            server_fs::server_watch,
            server_fs::server_upload,
            server_fs::server_upload_cancel,
            bridge::bridge_start,
            bridge::bridge_stop,
            bridge::bridge_sync,
            bridge::bridge_ui_state,
            bridge::bridge_ui_drop,
            bridge::bridge_save_upload,
            bridge::bridge_ui_pic,
            bridge::bridge_ui_steps,
            bridge::bridge_ui_history,
            bridge::bridge_ui_answer,
            bridge::bridge_ui_page,
            bridge::bridge_ui_ack,
            bridge::bridge_clients,
            bridge::bridge_disconnect,
            app_update::app_update_check,
            app_update::app_update_install,
            app_update::app_update_restart,
            remote::remote_companion_installed,
            remote::remote_companion_install,
            remote::remote_companion_check_update,
            remote::remote_companion_running,
            remote::remote_companion_start,
            remote::remote_companion_stop,
            remote::remote_companion_cmd,
            remote::remote_https_off
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // Kill the supervised companion on quit (its own parent watchdog
            // covers crashes) — core value: no zombie processes.
            // Server sessions are closed on the server too, and the ssh
            // processes end (they'd also end on their own: their stdin is
            // ours).
            if let tauri::RunEvent::Exit = event {
                remote::shutdown(&app.state::<remote::Companion>());
                remote::stop_helpers();
                app.state::<claude_session::ClaudeState>().shutdown_all();
                voice::shutdown();
                quota::shutdown();
                app_update::shutdown();
                agentcfg::shutdown();
                #[cfg(unix)]
                shell_env::shutdown();
                if let Some(f) = app.try_state::<std::sync::Arc<server_fs::ServerFs>>() {
                    f.shutdown();
                }
                if let Some(s) = app.try_state::<std::sync::Arc<servers::Servers>>() {
                    s.shutdown_all();
                }
                app_update::relaunch();
            }
        });
}

#[cfg(test)]
mod tree_tests {
    use super::*;

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }

    #[test]
    fn small_folder_is_listed_whole() {
        let d = std::env::temp_dir().join(format!("pd-tree-small-{}", std::process::id()));
        touch(&d.join("a/b/c.md"));
        touch(&d.join("z.md"));
        let t = tree_with_limit(&d, 100);
        assert!(!t.truncated);
        assert_eq!(t.nodes.len(), 2);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn huge_folder_is_cut_by_depth_and_keeps_every_top_folder() {
        let d = std::env::temp_dir().join(format!("pd-tree-big-{}", std::process::id()));
        for repo in ["a", "b", "c"] {
            for i in 0..40 {
                touch(&d.join(format!("{repo}/src/f{i}.md")));
            }
        }
        // 3 repos x (1 src + 40 files) + 3 repos = 126 entries; allow 20.
        let t = tree_with_limit(&d, 20);
        assert!(t.truncated);
        let names: Vec<_> = t.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        fs::remove_dir_all(&d).ok();
    }

    /// The budget really stops the walk (the folder grew after it was counted):
    /// the result falls back to the top level instead of reading everything.
    #[test]
    fn budget_is_enforced_when_the_folder_outgrows_the_count() {
        let d = std::env::temp_dir().join(format!("pd-tree-grew-{}", std::process::id()));
        for repo in ["a", "b", "c"] {
            for i in 0..40 {
                touch(&d.join(format!("{repo}/src/f{i}.md")));
            }
        }
        // Full depth asked for, budget far below the folder's size.
        let t = build_capped(&d, u32::MAX, 20);
        assert!(t.truncated);
        let names: Vec<_> = t.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert!(t.nodes.iter().all(|n| n.children.as_ref().is_some_and(|c| c.is_empty())));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn text_files_are_told_from_binary_ones() {
        let d = std::env::temp_dir().join(format!("pd-text-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let w = |n: &str, b: &[u8]| {
            fs::write(d.join(n), b).unwrap();
            is_text_file(d.join(n))
        };
        assert!(w("a.md", "halo \u{2713} dunia".as_bytes()));
        assert!(w("empty.txt", b""));
        assert!(!w("bin.dat", &[0x50, 0x4b, 0x03, 0x04, 0x00, 0x01]));
        assert!(!w("bad.txt", &[b'a', 0xff, 0xfe, b'b']));
        // a multi-byte character cut by the 8 KB peek is still text
        let mut big = vec![b'a'; 8191];
        big.extend("\u{e9}".as_bytes());
        assert!(w("cut.txt", &big));
        // too big for the editor
        assert!(!w("huge.txt", &vec![b'a'; (MAX_OPEN_TEXT + 1) as usize]));
        // a folder is not text, and neither is what is not there
        assert!(!is_text_file(d.clone()));
        assert!(!is_text_file(d.join("nope")));
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn one_file_has_one_path_however_it_is_written() {
        let d = std::env::temp_dir().join(format!("pd-tidy-{}", std::process::id()));
        touch(&d.join("src/ui/a.md"));
        let base = d.to_string_lossy().into_owned();
        let at = |raw: &str| resolve_path(raw, Some(&base)).unwrap().path;
        let file = d.join("src").join("ui").join("a.md").to_string_lossy().into_owned();
        for raw in ["src/ui/a.md", "./src/ui/a.md", "src/./ui//a.md", "src/../src/ui/a.md", &format!("{base}/./src/ui/a.md")] {
            assert_eq!(at(raw), file, "{raw}");
        }
        let folder = d.join("src").join("ui").to_string_lossy().into_owned();
        for raw in ["src/ui", "src/ui/", "./src/ui/", "src/ui/."] {
            assert_eq!(at(raw), folder, "{raw}");
        }
        assert_eq!(at("./"), base);
        assert_eq!(at("/"), Path::new("/").to_string_lossy());
        #[cfg(unix)]
        {
            // `link/..` is the folder above the link's target, not the one the link is in.
            touch(&d.join("other/deep/x.md"));
            touch(&d.join("other/a.md"));
            std::os::unix::fs::symlink(d.join("other/deep"), d.join("link")).unwrap();
            assert_eq!(at("link/x.md"), d.join("link/x.md").to_string_lossy());
            assert_eq!(at("link/../a.md"), format!("{base}/link/../a.md"));
        }
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn resolve_path_finds_what_exists() {
        let d = std::env::temp_dir().join(format!("pd-resolve-{}", std::process::id()));
        touch(&d.join("src/a.md"));
        let base = d.to_string_lossy().into_owned();
        // relative to the base, file and folder
        let f = resolve_path("src/a.md", Some(&base)).unwrap();
        assert!(!f.dir && f.path.ends_with("a.md"));
        assert!(resolve_path("src", Some(&base)).unwrap().dir);
        // absolute ignores the base
        assert!(resolve_path(&f.path, None).is_some());
        // missing, empty, relative without a base
        assert_eq!(resolve_path("nope/x.md", Some(&base)), None);
        assert_eq!(resolve_path("", Some(&base)), None);
        assert_eq!(resolve_path("src/a.md", None), None);
        // an empty base is no base, also for a file that exists where the tests run
        assert!(Path::new("Cargo.toml").exists());
        assert_eq!(resolve_path("Cargo.toml", Some("")), None);
        fs::remove_dir_all(&d).ok();
    }
}
