//! RustShot — a local screenshot tool for Linux and Windows.
//!
//! The binary acts as a small multi-stage app:
//!   * supervisor (no args): launcher → capture → overlay (region) or window picker → preview
//!   * `--launcher <choice-file>`: mode picker window
//!   * `--overlay <shot> <result> [--auto-rect x,y,w,h] [--auto-hold-ms N]`
//!   * `--windows <choice-file> [--auto-window <handle>]`: window picker stage
//!   * `--preview <image> [--source full|region|window] [--resolution highres|720p|480p] [--auto-save <path>] [--auto-exit-ms N]`
//!     Review, crop, highlight with circle or box marks, add movable and resizable text, resize, and save.
//!   * `--error <message> [--hint <hint>]`: error window with retry
//!   * `--capture [--output <png>]`: test full-desktop capture
//!   * `--export-icon <png>`: write the app icon

// Painting helpers and the capture test hook keep their current shapes.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod annotate;
mod browser;
mod capture;
mod chrome;
mod crop;
mod decor;
mod filemanager;
mod label;
mod launcher;
mod message;
mod overlay;
mod preview;
mod resolution;
mod save;
mod theme;
mod widgets;
mod windows;

#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "linux")]
use zbus::blocking::{Connection, Proxy};
#[cfg(target_os = "linux")]
use zbus::zvariant::{OwnedValue, Value};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

const EXIT_OK: i32 = 0;
const EXIT_PREVIEW_NEW_CAPTURE: i32 = 20;
const EXIT_OVERLAY_CANCELLED: i32 = 21;
const EXIT_ERROR_RETRY: i32 = 20;

fn main() {
    #[cfg(windows)]
    capture::prepare_windows();
    cleanup_stale_session_dirs();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if wants_console(args.first().map(String::as_str)) {
        attach_parent_console();
    }
    let code = match args.first().map(String::as_str) {
        None => cmd_supervisor(),
        Some("--launcher") => cmd_launcher(&args[1..]),
        Some("--overlay") => cmd_overlay(&args[1..]),
        Some("--windows") => cmd_windows(&args[1..]),
        Some("--preview") => cmd_preview(&args[1..]),
        Some("--error") => cmd_error(&args[1..]),
        Some("--capture") => cmd_capture(&args[1..]),
        Some("--export-icon") => cmd_export_icon(&args[1..]),
        Some("--help") | Some("-h") => {
            print_help();
            EXIT_OK
        }
        Some(other) => {
            eprintln!("rustshot: unknown argument '{other}'");
            print_help();
            2
        }
    };
    std::process::exit(code);
}

const HELP: &str = "\
RustShot — local screenshot tool

Usage:
  rustshot                                 Start the picker (used by PrintScreen)
  rustshot --help, -h                      Show this help
  rustshot --capture [--output <png>]      Test full-desktop capture
  rustshot --export-icon <png>             Export the app icon

Internal stages:
  rustshot --launcher <choice-file>
      Mode picker stage
  rustshot --overlay <shot> <result> [--auto-rect x,y,w,h] [--auto-hold-ms N]
      Region selection stage
  rustshot --windows <choice-file> [--auto-window <handle>]
      Window selection stage
  rustshot --preview <image> [--source full|region|window] [--resolution highres|720p|480p] [--auto-save <path>] [--auto-exit-ms N]
      Preview and save stage
  rustshot --error <message> [--hint <hint>]
      Error window with retry

Example:
  rustshot --preview shot.png --source full --auto-save /tmp/out.png --auto-exit-ms 400
";

fn print_help() {
    print!("{HELP}");
}

#[cfg(windows)]
fn wants_console(command: Option<&str>) -> bool {
    matches!(
        command,
        Some("--help" | "-h" | "--capture" | "--export-icon")
    ) || command.is_some_and(|command| command.starts_with('-') && !is_stage_flag(command))
}

#[cfg(windows)]
fn is_stage_flag(command: &str) -> bool {
    matches!(
        command,
        "--launcher" | "--overlay" | "--windows" | "--preview" | "--error"
    )
}

#[cfg(windows)]
fn attach_parent_console() {
    use std::ptr;
    use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{
        AttachConsole, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };

    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let handle = CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if handle != INVALID_HANDLE_VALUE {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
            let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
        }
    }
}

// ── Stage: launcher ─────────────────────────────────────────────────────────

fn cmd_launcher(args: &[String]) -> i32 {
    let Some(choice_file) = args.first() else {
        eprintln!("rustshot: --launcher requires a choice file path");
        return 2;
    };
    match launcher::run() {
        Ok(Some((mode, resolution))) => {
            match launcher::write_choice(&PathBuf::from(choice_file), mode, resolution) {
                Ok(()) => EXIT_OK,
                Err(e) => {
                    eprintln!("rustshot: could not write choice file: {e}");
                    1
                }
            }
        }
        Ok(None) => 2, // cancelled
        Err(e) => {
            eprintln!("rustshot: {e}");
            1
        }
    }
}

// ── Stage: overlay ──────────────────────────────────────────────────────────

fn parse_auto_rect(value: &str) -> Option<(u32, u32, u32, u32)> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 4 {
        return None;
    }
    Some((
        parts[0].trim().parse().ok()?,
        parts[1].trim().parse().ok()?,
        parts[2].trim().parse().ok()?,
        parts[3].trim().parse().ok()?,
    ))
}

fn cmd_overlay(args: &[String]) -> i32 {
    let mut positional: Vec<String> = Vec::new();
    let mut auto_rect = None;
    let mut auto_hold_ms = 800u64;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--auto-rect" => {
                i += 1;
                auto_rect = args.get(i).and_then(|v| parse_auto_rect(v));
                if auto_rect.is_none() {
                    eprintln!("rustshot: --auto-rect expects x,y,w,h");
                    return 2;
                }
            }
            "--auto-hold-ms" => {
                i += 1;
                auto_hold_ms = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(800);
            }
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }
    if positional.len() < 2 {
        eprintln!("rustshot: --overlay requires <screenshot.png> <result.png>");
        return 2;
    }
    let opts = overlay::OverlayOptions {
        screenshot: PathBuf::from(&positional[0]),
        result: PathBuf::from(&positional[1]),
        auto_rect,
        auto_hold_ms,
    };
    match overlay::run(opts) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("rustshot: overlay: {e}");
            1
        }
    }
}

// ── Stage: window picker ────────────────────────────────────────────────────

fn cmd_windows(args: &[String]) -> i32 {
    let mut positional: Vec<String> = Vec::new();
    let mut auto_window = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--auto-window" => {
                i += 1;
                auto_window = args.get(i).cloned();
                if auto_window.as_deref().unwrap_or("").is_empty() {
                    eprintln!("rustshot: --auto-window expects a window handle");
                    return 2;
                }
            }
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }
    let Some(choice_file) = positional.first() else {
        eprintln!("rustshot: --windows requires a choice file path");
        return 2;
    };
    match windows::run(windows::WindowPickerOptions {
        choice_file: PathBuf::from(choice_file),
        auto_window,
    }) {
        Ok(Some(_)) => EXIT_OK,
        Ok(None) => EXIT_OVERLAY_CANCELLED,
        Err(e) => {
            eprintln!("rustshot: {e}");
            1
        }
    }
}

// ── Stage: preview ──────────────────────────────────────────────────────────

fn cmd_preview(args: &[String]) -> i32 {
    let mut positional: Vec<String> = Vec::new();
    let mut source = "region";
    let mut resolution = resolution::Resolution::HighRes;
    let mut auto_save = None;
    let mut auto_exit_ms = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--source" => {
                i += 1;
                source = args.get(i).map(String::as_str).unwrap_or("");
            }
            "--resolution" => {
                i += 1;
                let value = args.get(i).map(String::as_str).unwrap_or("");
                match resolution::Resolution::parse_cli(value) {
                    Ok(parsed) => resolution = parsed,
                    Err(e) => {
                        eprintln!("rustshot: {e}");
                        return 2;
                    }
                }
            }
            "--auto-save" => {
                i += 1;
                auto_save = args.get(i).map(PathBuf::from);
            }
            "--auto-exit-ms" => {
                i += 1;
                auto_exit_ms = args.get(i).and_then(|v| v.parse::<u64>().ok());
            }
            other => positional.push(other.to_owned()),
        }
        i += 1;
    }
    let Some(image) = positional.first() else {
        eprintln!("rustshot: --preview requires an image path");
        return 2;
    };
    let source = match preview::Source::parse_cli(source) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("rustshot: {e}");
            return 2;
        }
    };
    let opts = preview::PreviewOptions {
        image_path: PathBuf::from(image),
        source,
        resolution,
        auto_save,
        auto_exit_ms,
    };
    match preview::run(opts) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("rustshot: preview: {e}");
            1
        }
    }
}

// ── Stage: error window ─────────────────────────────────────────────────────

fn cmd_error(args: &[String]) -> i32 {
    let (msg, hint) = split_error_args(args);
    message::run(msg, hint)
}

fn split_error_args(args: &[String]) -> (String, String) {
    let hint_at = args.iter().position(|arg| arg == "--hint");
    let message_args = match hint_at {
        Some(i) => &args[..i],
        None => args,
    };
    let msg = if message_args.is_empty() {
        "An unexpected error occurred.".to_owned()
    } else {
        message_args.join(" ")
    };
    let hint = match hint_at {
        Some(i) if i + 1 < args.len() => args[i + 1..].join(" "),
        _ => capture::HINT_RETRY.to_owned(),
    };
    (msg, hint)
}

// ── Test / utility modes ────────────────────────────────────────────────────

fn parse_capture_args(args: &[String]) -> Result<Option<PathBuf>, String> {
    let mut output: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--output" => {
                i += 1;
                let Some(path) = args.get(i) else {
                    return Err("--capture --output requires a png path".to_owned());
                };
                output = Some(PathBuf::from(path));
            }
            other => {
                return Err(format!(
                    "unsupported --capture argument '{other}'. Use --capture [--output <png>]."
                ));
            }
        }
        i += 1;
    }
    Ok(output)
}

fn cmd_capture(args: &[String]) -> i32 {
    let output = match parse_capture_args(args) {
        Ok(output) => output,
        Err(e) => {
            eprintln!("rustshot: {e}");
            return 2;
        }
    };
    match capture::take_screenshot() {
        Ok(img) => {
            if let Some(path) = output {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(e) = img.save(&path) {
                    eprintln!("rustshot: could not save test capture: {e}");
                    return 1;
                }
                println!(
                    "captured {}x{} -> {}",
                    img.width(),
                    img.height(),
                    path.display()
                );
            } else {
                println!("captured {}x{}", img.width(), img.height());
            }
            EXIT_OK
        }
        Err(e) => {
            eprintln!("rustshot: capture failed: {e}");
            1
        }
    }
}

fn cmd_export_icon(args: &[String]) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("rustshot: --export-icon requires an output png path");
        return 2;
    };
    let size = 256usize;
    let rgba = theme::app_icon_rgba(size);
    if let Some(parent) = Path::new(path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    match image::save_buffer(
        Path::new(path),
        &rgba,
        size as u32,
        size as u32,
        image::ColorType::Rgba8,
    ) {
        Ok(()) => {
            println!("wrote {}x{} icon -> {}", size, size, path);
            EXIT_OK
        }
        Err(e) => {
            eprintln!("rustshot: could not write icon: {e}");
            1
        }
    }
}

// ── Supervisor ──────────────────────────────────────────────────────────────

enum LockOutcome {
    Acquired(SessionLock),
    AlreadyRunning,
    Failed,
}

struct SessionLock {
    path: PathBuf,
}

impl Drop for SessionLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn lock_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("rustshot.lock")
}

fn read_lock_pid(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

fn acquire_lock() -> LockOutcome {
    acquire_lock_at(&lock_path())
}

fn acquire_lock_at(path: &Path) -> LockOutcome {
    for _ in 0..3 {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut f) => {
                if write!(f, "{}", std::process::id()).is_err() {
                    let _ = fs::remove_file(path);
                    return LockOutcome::Failed;
                }
                return LockOutcome::Acquired(SessionLock {
                    path: path.to_path_buf(),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = read_lock_pid(path);
                if let Some(pid) = existing {
                    if pid_is_running(pid) {
                        return LockOutcome::AlreadyRunning;
                    }
                    // Recheck the pid before removing a lock that looked stale.
                    if pid_is_running(pid) {
                        return LockOutcome::AlreadyRunning;
                    }
                }
                // Remove only the lock whose pid is still the dead one we observed.
                if read_lock_pid(path) != existing {
                    continue;
                }
                let _ = fs::remove_file(path);
                if let Some(pid) = existing {
                    // Recheck after the delete so a reused pid is not treated as stale.
                    if pid_is_running(pid) {
                        return LockOutcome::AlreadyRunning;
                    }
                }
            }
            Err(_) => return LockOutcome::Failed,
        }
    }
    match read_lock_pid(path) {
        Some(pid) if pid_is_running(pid) => LockOutcome::AlreadyRunning,
        _ => LockOutcome::Failed,
    }
}

const RUNNING_WINDOW_TITLES: [&str; 6] = [
    "RustShot — Preview",
    "RustShot — Select Region",
    "RustShot — Select Window",
    "RustShot — Capturing",
    "RustShot — Error",
    "RustShot",
];

#[cfg(target_os = "linux")]
type RunnerMatch = (
    String,
    String,
    String,
    i32,
    f64,
    HashMap<String, OwnedValue>,
);

#[cfg(any(target_os = "linux", test))]
fn preferred_running_match(matches: &[(String, String)]) -> Option<&str> {
    for title in RUNNING_WINDOW_TITLES {
        if let Some((id, _)) = matches.iter().find(|(_, caption)| caption == title) {
            return Some(id.as_str());
        }
    }
    None
}

fn raise_existing_rustshot_window() -> bool {
    #[cfg(windows)]
    {
        raise_existing_windows_window()
    }
    #[cfg(target_os = "linux")]
    {
        if raise_existing_kwin_window() {
            return true;
        }
        raise_existing_x11_window()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
fn raise_existing_kwin_window() -> bool {
    let Ok(conn) = Connection::session() else {
        return false;
    };
    let Ok(proxy) = Proxy::new(&conn, "org.kde.KWin", "/WindowsRunner", "org.kde.krunner1") else {
        return false;
    };
    for title in RUNNING_WINDOW_TITLES {
        let Ok(found) = proxy.call::<_, _, Vec<RunnerMatch>>("Match", &(title,)) else {
            continue;
        };
        let pairs: Vec<(String, String)> = found
            .into_iter()
            .map(|(id, caption, _, _, _, _)| (id, caption))
            .collect();
        let Some(id) = preferred_running_match(&pairs) else {
            continue;
        };
        if proxy.call::<_, _, ()>("Run", &(id, "")).is_ok() {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn raise_existing_x11_window() -> bool {
    capture::raise_x11_window(&RUNNING_WINDOW_TITLES)
}

#[cfg(windows)]
fn raise_existing_windows_window() -> bool {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsIconic, SetForegroundWindow,
        ShowWindow, SW_RESTORE, SW_SHOW,
    };

    struct Found {
        hwnd: HWND,
        rank: usize,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam as *mut Option<Found>);
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return TRUE;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let written = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if written <= 0 {
            return TRUE;
        }
        let title = String::from_utf16_lossy(&buf[..written as usize]);
        let Some(rank) = RUNNING_WINDOW_TITLES
            .iter()
            .position(|candidate| *candidate == title)
        else {
            return TRUE;
        };
        if found.as_ref().is_none_or(|current| rank < current.rank) {
            *found = Some(Found { hwnd, rank });
        }
        TRUE
    }

    let mut found: Option<Found> = None;
    unsafe {
        EnumWindows(Some(visit), &mut found as *mut _ as LPARAM);
    }
    let Some(found) = found else {
        return false;
    };
    unsafe {
        if IsIconic(found.hwnd) != 0 {
            ShowWindow(found.hwnd, SW_RESTORE);
        } else {
            ShowWindow(found.hwnd, SW_SHOW);
        }
        SetForegroundWindow(found.hwnd) != 0
    }
}

fn notify_already_open() -> bool {
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
    #[cfg(target_os = "linux")]
    {
        notify_already_open_linux()
    }
}

#[cfg(target_os = "linux")]
fn notify_already_open_linux() -> bool {
    let Ok(conn) = Connection::session() else {
        return false;
    };
    let Ok(proxy) = Proxy::new(
        &conn,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    ) else {
        return false;
    };
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let actions: Vec<&str> = Vec::new();
    proxy
        .call::<_, _, u32>(
            "Notify",
            &(
                "RustShot",
                0u32,
                "rustshot",
                "RustShot is already open",
                "Finish the current capture, then try again.",
                actions,
                hints,
                4000i32,
            ),
        )
        .is_ok()
}

fn respond_already_running() -> i32 {
    if raise_existing_rustshot_window() || notify_already_open() {
        return EXIT_OK;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = spawn_error(
            &exe,
            "RustShot is already open.",
            "Finish the current capture, then try again.",
        );
        return EXIT_OK;
    }
    eprintln!("rustshot: a capture is already open");
    EXIT_OK
}

fn spawn_error(exe: &Path, msg: &str, hint: &str) -> i32 {
    Command::new(exe)
        .arg("--error")
        .arg(msg)
        .arg("--hint")
        .arg(hint)
        .status()
        .ok()
        .and_then(|s| s.code())
        .unwrap_or(0)
}

fn run_child(exe: &Path, args: &[&str]) -> Option<i32> {
    match Command::new(exe).args(args).status() {
        Ok(status) => status.code(),
        Err(e) => {
            eprintln!("rustshot: failed to launch child stage: {e}");
            None
        }
    }
}

fn session_root() -> PathBuf {
    #[cfg(unix)]
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return path;
        }
    }
    std::env::temp_dir()
}

fn session_dir_for(pid: u32) -> PathBuf {
    session_root().join(format!("rustshot-{pid}"))
}

fn pid_is_running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return false;
        }
        unsafe {
            CloseHandle(handle);
        }
        true
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        // POSIX: kill(pid, 0) returns 0 if the process exists, -1 with
        // errno == ESRCH if it does not.  Works on macOS and any other Unix.
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        unsafe { kill(pid as i32, 0) == 0 }
    }
}

fn cleanup_stale_session_dirs() {
    let mut roots = vec![session_root()];
    let tmp = std::env::temp_dir();
    if !roots.contains(&tmp) {
        roots.push(tmp);
    }
    for root in roots {
        cleanup_stale_session_dirs_in(&root);
    }
}

fn cleanup_stale_session_dirs_in(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let self_pid = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(pid_text) = name.strip_prefix("rustshot-") else {
            continue;
        };
        let Ok(pid) = pid_text.parse::<u32>() else {
            continue;
        };
        if pid == self_pid || pid_is_running(pid) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

fn ensure_private_session_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        match fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
        {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

fn restrict_session_file(path: &Path) {
    #[cfg(unix)]
    {
        if path.is_file() {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn restrict_session_files(paths: &[&Path]) {
    for path in paths {
        restrict_session_file(path);
    }
}

#[cfg(unix)]
fn set_private_umask() {
    extern "C" {
        fn umask(mask: u32) -> u32;
    }
    unsafe {
        umask(0o077);
    }
}

fn cmd_supervisor() -> i32 {
    #[cfg(unix)]
    set_private_umask();

    let lock = match acquire_lock() {
        LockOutcome::AlreadyRunning => return respond_already_running(),
        LockOutcome::Acquired(l) => l,
        LockOutcome::Failed => {
            eprintln!("rustshot: could not create the session lock");
            return 1;
        }
    };
    let _keep_lock = lock;

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("rustshot: cannot locate own executable: {e}");
            return 1;
        }
    };

    let base = session_dir_for(std::process::id());
    let choice_file = base.join("choice.txt");
    let window_file = base.join("window.txt");
    let full_path = base.join("full.png");
    let crop_path = base.join("crop.png");

    let cleanup = || {
        let _ = fs::remove_dir_all(&base);
    };

    loop {
        if let Err(e) = ensure_private_session_dir(&base) {
            cleanup();
            if spawn_error(
                &exe,
                &format!("Could not prepare the temporary session folder: {e}"),
                capture::HINT_DISK,
            ) == EXIT_ERROR_RETRY
            {
                continue;
            }
            return EXIT_OK;
        }
        let _ = fs::remove_file(&choice_file);
        let _ = fs::remove_file(&window_file);
        let _ = fs::remove_file(&crop_path);
        let _ = fs::remove_file(&full_path);

        // 1) Mode picker
        let launcher_code = run_child(
            &exe,
            &["--launcher", choice_file.to_string_lossy().as_ref()],
        );
        match launcher_code {
            Some(EXIT_OK) => {}
            Some(2) => {
                cleanup();
                return EXIT_OK; // cancelled / window closed
            }
            _ => {
                cleanup();
                if spawn_error(
                    &exe,
                    "The picker window could not start.",
                    capture::HINT_RETRY,
                ) == EXIT_ERROR_RETRY
                {
                    continue;
                }
                return EXIT_OK;
            }
        }
        restrict_session_file(&choice_file);
        let choice = fs::read_to_string(&choice_file).unwrap_or_default();
        let mut choice_lines = choice.lines();
        let mode = choice_lines.next().unwrap_or("").trim().to_owned();
        let resolution = resolution::Resolution::parse(choice_lines.next().unwrap_or(""));
        if mode != "full" && mode != "region" && mode != "window" {
            cleanup();
            return EXIT_OK;
        }

        let window_handle = if mode == "window" {
            let windows_code =
                run_child(&exe, &["--windows", window_file.to_string_lossy().as_ref()]);
            match windows_code {
                Some(EXIT_OK) => {}
                Some(EXIT_OVERLAY_CANCELLED) => {
                    cleanup();
                    return EXIT_OK;
                }
                _ => {
                    cleanup();
                    if spawn_error(
                        &exe,
                        "Window selection ended unexpectedly. Press \"Try again\" to restart the capture.",
                        capture::HINT_RETRY,
                    ) == EXIT_ERROR_RETRY
                    {
                        continue;
                    }
                    return EXIT_OK;
                }
            }
            restrict_session_file(&window_file);
            let window_choice = fs::read_to_string(&window_file).unwrap_or_default();
            let handle = window_choice.lines().next().unwrap_or("").trim().to_owned();
            if handle.is_empty() {
                cleanup();
                return EXIT_OK;
            }
            Some(handle)
        } else {
            None
        };

        // Let the compositor finish closing the picker before grabbing pixels.
        std::thread::sleep(Duration::from_millis(320));

        // 2) Capture while a cancellable waiting window is visible.
        let finished = Arc::new(AtomicBool::new(false));
        let capture_result = Arc::new(Mutex::new(None));
        let worker_finished = finished.clone();
        let worker_result = capture_result.clone();
        let worker_handle = window_handle.clone();
        let worker = thread::spawn(move || {
            let shot = match worker_handle {
                Some(handle) => capture::take_window_screenshot(&handle),
                None => capture::take_screenshot(),
            };
            if let Ok(mut slot) = worker_result.lock() {
                *slot = Some(shot);
            }
            worker_finished.store(true, Ordering::SeqCst);
        });
        let wait = message::run_capturing(finished);
        let _ = worker.join();
        if wait == message::CapturingOutcome::Cancelled {
            cleanup();
            return EXIT_OK;
        }
        let shot = match capture_result.lock().ok().and_then(|mut slot| slot.take()) {
            Some(Ok(img)) => img,
            Some(Err(e)) => {
                cleanup();
                if spawn_error(&exe, &e.message, e.hint) == EXIT_ERROR_RETRY {
                    continue;
                }
                return EXIT_OK;
            }
            None => {
                cleanup();
                if spawn_error(&exe, "The screenshot did not finish.", capture::HINT_RETRY)
                    == EXIT_ERROR_RETRY
                {
                    continue;
                }
                return EXIT_OK;
            }
        };

        if mode == "full" || mode == "window" {
            // Keep the native-resolution capture on disk. The chosen
            // resolution is only the initial output size in the preview,
            // where it can still be changed before saving or copying.
            if let Err(e) = shot.save(&full_path) {
                cleanup();
                if spawn_error(
                    &exe,
                    &format!("Could not stage the capture on disk: {e}"),
                    capture::HINT_DISK,
                ) == EXIT_ERROR_RETRY
                {
                    continue;
                }
                return EXIT_OK;
            }
            restrict_session_file(&full_path);
            // 3a) Straight to preview for full-screen and window captures
            let source = if mode == "window" { "window" } else { "full" };
            let code = run_child(
                &exe,
                &[
                    "--preview",
                    full_path.to_string_lossy().as_ref(),
                    "--source",
                    source,
                    "--resolution",
                    resolution.as_str(),
                ],
            );
            if code == Some(EXIT_PREVIEW_NEW_CAPTURE) {
                continue;
            }
            if code != Some(EXIT_OK) {
                cleanup();
                if spawn_error(
                    &exe,
                    "The preview window could not start.",
                    capture::HINT_RETRY,
                ) == EXIT_ERROR_RETRY
                {
                    continue;
                }
                return EXIT_OK;
            }
            cleanup();
            return EXIT_OK;
        }

        // Region selection always uses the crisp native capture; the chosen
        // resolution becomes the initial output size in the preview.
        if let Err(e) = shot.save(&full_path) {
            cleanup();
            if spawn_error(
                &exe,
                &format!("Could not stage the capture on disk: {e}"),
                capture::HINT_DISK,
            ) == EXIT_ERROR_RETRY
            {
                continue;
            }
            return EXIT_OK;
        }
        restrict_session_file(&full_path);

        // 3b) Region selection overlay
        let code = run_child(
            &exe,
            &[
                "--overlay",
                full_path.to_string_lossy().as_ref(),
                crop_path.to_string_lossy().as_ref(),
            ],
        );
        match code {
            Some(EXIT_OK) if crop_path.exists() => {
                restrict_session_files(&[&full_path, &crop_path, &choice_file]);
                let code = run_child(
                    &exe,
                    &[
                        "--preview",
                        crop_path.to_string_lossy().as_ref(),
                        "--source",
                        "region",
                        "--resolution",
                        resolution.as_str(),
                    ],
                );
                if code == Some(EXIT_PREVIEW_NEW_CAPTURE) {
                    continue;
                }
                if code != Some(EXIT_OK) {
                    cleanup();
                    if spawn_error(
                        &exe,
                        "The preview window could not start.",
                        capture::HINT_RETRY,
                    ) == EXIT_ERROR_RETRY
                    {
                        continue;
                    }
                    return EXIT_OK;
                }
                cleanup();
                return EXIT_OK;
            }
            Some(EXIT_OVERLAY_CANCELLED) => {
                // Esc / right-click: close quietly.
                cleanup();
                return EXIT_OK;
            }
            _ => {
                cleanup();
                if spawn_error(
                    &exe,
                    "Region selection ended unexpectedly. Press \"Try again\" to restart the capture.",
                    capture::HINT_RETRY,
                ) == EXIT_ERROR_RETRY
                {
                    continue;
                }
                return EXIT_OK;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    fn unique_dead_pid() -> u32 {
        // Stay well above the usual pid range and skip any live pid.
        for pid in (4_000_000..4_000_200).rev() {
            if !pid_is_running(pid) {
                return pid;
            }
        }
        panic!("could not find a dead pid for the stale-session test");
    }

    #[test]
    fn session_dir_and_staged_files_are_private() {
        let dir = std::env::temp_dir().join(format!(
            "rustshot-perm-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        ensure_private_session_dir(&dir).expect("create private session dir");
        let file = dir.join("full.png");
        File::create(&file)
            .and_then(|mut f| f.write_all(b"png"))
            .expect("write staged file");
        restrict_session_file(&file);

        #[cfg(unix)]
        {
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700, "session dir mode {dir_mode:o}");
            assert_eq!(file_mode, 0o600, "staged file mode {file_mode:o}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_session_dir_for_dead_pid_is_removed() {
        let dead = unique_dead_pid();
        let stale = session_dir_for(dead);
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("full.png"), b"leftover").unwrap();

        let live = session_dir_for(std::process::id());
        let created_live = !live.exists();
        if created_live {
            fs::create_dir_all(&live).unwrap();
        }

        cleanup_stale_session_dirs();

        assert!(!stale.exists(), "dead pid session dir should be removed");
        assert!(live.exists(), "live pid session dir should stay");

        if created_live {
            let _ = fs::remove_dir_all(&live);
        }
    }

    #[test]
    fn error_args_keep_the_hint_separate_from_the_message() {
        let args = vec![
            "Could not stage the capture on disk: permission denied".to_owned(),
            "--hint".to_owned(),
            capture::HINT_DISK.to_owned(),
        ];
        let (msg, hint) = split_error_args(&args);
        assert_eq!(
            msg,
            "Could not stage the capture on disk: permission denied"
        );
        assert_eq!(hint, capture::HINT_DISK);

        let (msg, hint) = split_error_args(&["portal failed".to_owned()]);
        assert_eq!(msg, "portal failed");
        assert_eq!(hint, capture::HINT_RETRY);
    }

    #[test]
    fn capture_args_accept_output_and_reject_a_mode_word() {
        assert_eq!(parse_capture_args(&[]).unwrap(), None);
        assert_eq!(
            parse_capture_args(&["--output".to_owned(), "/tmp/shot.png".to_owned()]).unwrap(),
            Some(PathBuf::from("/tmp/shot.png"))
        );
        let err = parse_capture_args(&["region".to_owned()]).unwrap_err();
        assert!(err.contains("region"), "unexpected error: {err}");
        let err = parse_capture_args(&["full".to_owned()]).unwrap_err();
        assert!(err.contains("full"), "unexpected error: {err}");
    }

    #[test]
    fn help_lists_every_accepted_flag() {
        for flag in [
            "--help",
            "-h",
            "--capture",
            "--output",
            "--export-icon",
            "--launcher",
            "--overlay",
            "--auto-rect",
            "--auto-hold-ms",
            "--windows",
            "--auto-window",
            "--preview",
            "--source",
            "--resolution",
            "--auto-save",
            "--auto-exit-ms",
            "--error",
            "--hint",
        ] {
            assert!(HELP.contains(flag), "help is missing {flag}");
        }
        assert!(HELP.contains("Internal stages"));
        assert!(HELP.contains("--auto-save /tmp/out.png"));
    }

    #[test]
    fn readme_stays_in_sync_with_project() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let readme = fs::read_to_string(root.join("README.md")).expect("read README.md");
        let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).expect("read Cargo.toml");
        let ci_yml =
            fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("read ci.yml");

        let version = cargo_toml
            .lines()
            .find_map(|l| {
                l.strip_prefix("version = \"")
                    .and_then(|r| r.strip_suffix('"'))
            })
            .expect("Cargo.toml version");
        let rust_version = cargo_toml
            .lines()
            .find_map(|l| {
                l.strip_prefix("rust-version = \"")
                    .and_then(|r| r.strip_suffix('"'))
            })
            .expect("Cargo.toml rust-version");

        // Versioned example filenames and minimum Rust version.
        for snippet in [
            format!("rustshot_{version}_amd64.deb"),
            format!("rustshot-{version}-macos-arm64.tar.gz"),
            format!("RustShot-{version}-macos-arm64.app.tar.gz"),
            format!("rustshot-{version}-windows-x86_64.exe"),
            format!("| Rust + Cargo | {rust_version} |"),
        ] {
            assert!(
                readme.contains(&snippet),
                "README.md is missing `{snippet}`"
            );
        }

        // Release artifact patterns from release.yml.
        for pattern in [
            "rustshot-*-macos-arm64.tar.gz",
            "rustshot-*-macos-x86_64.tar.gz",
            "RustShot-*-macos-arm64.app.tar.gz",
            "RustShot-*-macos-x86_64.app.tar.gz",
            "rustshot.exe",
        ] {
            assert!(readme.contains(pattern), "README.md is missing `{pattern}`");
        }

        // Every Linux build dependency installed in CI appears in README.md.
        let mut in_apt_block = false;
        for line in ci_yml.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("sudo apt-get install") {
                in_apt_block = true;
                continue;
            }
            if in_apt_block {
                let pkg = trimmed.trim_end_matches('\\').trim();
                if pkg.is_empty() || pkg.starts_with('-') || pkg.contains(':') {
                    in_apt_block = false;
                    continue;
                }
                if pkg == "dpkg-dev" {
                    assert!(
                        readme.contains("dpkg-dev") || readme.contains("dpkg-deb"),
                        "README.md is missing packaging dependency `{pkg}`"
                    );
                } else {
                    assert!(
                        readme.contains(pkg),
                        "README.md is missing CI apt dependency `{pkg}`"
                    );
                }
                if !trimmed.ends_with('\\') {
                    in_apt_block = false;
                }
            }
        }

        // Key documented constants and environment variables match the code.
        let pad = format!("{} px of padding", crate::decor::DEFAULT_PAD);
        assert!(readme.contains(&pad), "README.md is missing `{pad}`");
        assert!(
            readme.contains("RUSTSHOT_FORCE_PORTAL"),
            "README.md is missing RUSTSHOT_FORCE_PORTAL"
        );

        // Every internal markdown anchor resolves to a heading slug.
        let mut slug_counts = std::collections::HashMap::<String, usize>::new();
        let mut anchors = std::collections::HashSet::<String>::new();
        let mut in_fence = false;
        for line in readme.lines() {
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence || !line.starts_with('#') {
                continue;
            }
            let title = line.trim_start_matches('#').trim();
            let base = title
                .to_lowercase()
                .chars()
                .filter_map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        Some(c)
                    } else if c.is_whitespace() {
                        Some('-')
                    } else {
                        None
                    }
                })
                .collect::<String>();
            let count = slug_counts.entry(base.clone()).or_insert(0);
            let slug = if *count == 0 {
                base
            } else {
                format!("{base}-{count}")
            };
            *count += 1;
            anchors.insert(slug);
        }

        let mut rest = readme.as_str();
        while let Some(start) = rest.find("](#") {
            let after = &rest[start + 3..];
            let Some(end) = after.find(')') else {
                break;
            };
            let target = &after[..end];
            assert!(
                anchors.contains(target),
                "README.md has broken internal anchor `#{target}`"
            );
            rest = &after[end + 1..];
        }
    }

    fn unique_lock_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustshot-lock-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_runtime_dir_does_not_acquire_an_unlocked_session() {
        let dir = unique_lock_dir("unwritable");
        fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();

        let path = dir.join("rustshot.lock");
        match acquire_lock_at(&path) {
            LockOutcome::Failed => {}
            LockOutcome::Acquired(_) => panic!("unwritable runtime dir acquired a lock"),
            LockOutcome::AlreadyRunning => {
                panic!("unwritable runtime dir reported already running")
            }
        }
        assert!(
            !path.exists(),
            "failed lock create must not leave a lock file"
        );

        #[cfg(unix)]
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_lock_from_dead_pid_is_replaced_once() {
        let dir = unique_lock_dir("stale");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rustshot.lock");
        let dead = unique_dead_pid();
        fs::write(&path, dead.to_string()).unwrap();

        let lock = match acquire_lock_at(&path) {
            LockOutcome::Acquired(lock) => lock,
            LockOutcome::AlreadyRunning => panic!("dead pid lock was treated as live"),
            LockOutcome::Failed => panic!("dead pid lock was not replaced"),
        };
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(written.trim(), std::process::id().to_string());

        match acquire_lock_at(&path) {
            LockOutcome::AlreadyRunning => {}
            LockOutcome::Acquired(_) => panic!("replaced lock was acquired a second time"),
            LockOutcome::Failed => panic!("live replacement lock failed closed"),
        }
        assert_eq!(
            fs::read_to_string(&path).unwrap().trim(),
            std::process::id().to_string()
        );

        drop(lock);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn already_running_prefers_the_preview_window() {
        let matches = vec![
            ("picker".to_owned(), "RustShot".to_owned()),
            ("preview".to_owned(), "RustShot — Preview".to_owned()),
            ("dolphin".to_owned(), "rustshot — Dolphin".to_owned()),
        ];
        assert_eq!(preferred_running_match(&matches), Some("preview"));
        assert_eq!(
            preferred_running_match(&[("other".to_owned(), "rustshot — Dolphin".to_owned())]),
            None
        );
    }
}
