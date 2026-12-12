mod bridge;
mod git;
mod html_preview;
mod proc;
mod remote;
mod server_fs;
mod servers;
mod skills;
mod terminal;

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

/// Recursively build the full file tree (all files and folders, including
/// dotfiles like `.claude` / `.gitignore`). Only the heavy build/VCS
/// directories in `SKIP_DIRS` are pruned.
fn build_tree(dir: &Path) -> Vec<FileNode> {
    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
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
            let children = build_tree(&path);
            nodes.push(FileNode {
                name,
                path: path.to_string_lossy().into_owned(),
                is_dir: true,
                children: Some(children),
            });
        } else {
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
    nodes
}

#[tauri::command]
fn list_dir_tree(path: String) -> Result<Vec<FileNode>, String> {
    let p = Path::new(&path);
    if !p.is_dir() {
        return Err(format!("Not a directory: {path}"));
    }
    Ok(build_tree(p))
}

#[tauri::command]
fn is_dir(path: String) -> bool {
    Path::new(&path).is_dir()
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
fn get_launch_path(state: tauri::State<LaunchPath>) -> Option<String> {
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
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(
                ev.kind,
                EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
            ) {
                let paths: Vec<String> = ev
                    .paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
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
    let n = WIN_SEQ.fetch_add(1, Ordering::Relaxed);
    let label = format!("win-{n}");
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
    builder.build().map_err(|e| e.to_string())?;
    Ok(())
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

#[cfg(unix)]
#[tauri::command]
fn install_cli() -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let script = "#!/bin/sh\n\
BIN=\"/Applications/Playdown.app/Contents/MacOS/playdown\"\n\
case \"$1\" in\n\
  --version|-v|--help|-h|--update) exec \"$BIN\" \"$1\" ;;\n\
esac\n\
target=\"${1:-.}\"\n\
abs=$(cd \"$target\" 2>/dev/null && pwd) || abs=\"$target\"\n\
open -a Playdown --args \"$abs\"\n";
    let candidates = [
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        format!("{home}/.local/bin"),
    ];
    for dir in candidates {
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
        .manage(terminal::TerminalState::default())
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
                if let Some(s) = app.try_state::<std::sync::Arc<servers::Servers>>() {
                    s.release_window(window.label());
                }
                if let Some(f) = app.try_state::<std::sync::Arc<server_fs::ServerFs>>() {
                    f.release_window(window.label());
                }
                app.state::<terminal::TerminalState>()
                    .release_window(window.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_dir_tree,
            is_dir,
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
            terminal::default_shell,
            terminal::term_open,
            terminal::term_write,
            terminal::term_resize,
            terminal::term_close,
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
            bridge::bridge_clients,
            bridge::bridge_disconnect,
            remote::remote_companion_installed,
            remote::remote_companion_running,
            remote::remote_companion_start,
            remote::remote_companion_stop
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
                if let Some(f) = app.try_state::<std::sync::Arc<server_fs::ServerFs>>() {
                    f.shutdown();
                }
                if let Some(s) = app.try_state::<std::sync::Arc<servers::Servers>>() {
                    s.shutdown_all();
                }
            }
        });
}
