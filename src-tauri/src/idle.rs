#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(target_os = "linux")]
use std::sync::Mutex;

use tauri::AppHandle;
#[cfg(target_os = "linux")]
use tauri::Manager;

#[cfg(target_os = "linux")]
use crate::logging::write_log;
#[cfg(target_os = "linux")]
use crate::state::AppState;
#[cfg(target_os = "linux")]
use crate::state::now_ms;

#[cfg(target_os = "linux")]
static LAST_INPUT_MS: AtomicU64 = AtomicU64::new(0);
#[cfg(target_os = "linux")]
static STARTED: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "linux")]
static REMOTE_DESKTOP_CACHE: Mutex<Option<(u64, bool)>> = Mutex::new(None);

#[cfg(target_os = "linux")]
const REMOTE_DESKTOP_PROCESSES: &[&str] = &[
    "sunshine",
    "rustdesk",
    "anydesk",
    "teamviewer",
    "xrdp",
    "xvnc",
    "x11vnc",
    "vncserver",
    "tigervnc",
    "kasmvnc",
    "novnc",
    "websockify",
    "meshagent",
    "meshcentral",
    "nxserver",
    "nomachine",
    "parsec",
    "guacamole",
];

/// Start the platform input monitor. Linux monitors evdev directly because
/// KWin/Wayland ScreenSaver.GetActiveTime is unreliable (returns 0 forever).
pub fn start(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    start_evdev(app);
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

/// `None` means "idle time is unavailable". Callers must not treat that as 0,
/// otherwise a broken DBus backend closes the screensaver immediately.
pub fn get_idle_seconds() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let last = LAST_INPUT_MS.load(Ordering::Relaxed);
        let evdev_idle = if last > 0 {
            Some(now_ms().saturating_sub(last) / 1000)
        } else {
            None
        };
        if remote_desktop_active() {
            if let Some(x11_idle) = x11_idle_seconds() {
                return Some(evdev_idle.map_or(x11_idle, |idle| idle.min(x11_idle)));
            }
        }
        return evdev_idle.or_else(fallback_idle_seconds);
    }

    #[cfg(not(target_os = "linux"))]
    {
        user_idle::UserIdle::get_time()
            .ok()
            .map(|idle| idle.as_seconds())
    }
}

#[cfg(target_os = "linux")]
fn start_evdev(app: &AppHandle) {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }

    let app = app.clone();
    std::thread::spawn(move || {
        let monitored = std::sync::Arc::new(Mutex::new(std::collections::HashSet::new()));
        let mut reported_failures = std::collections::HashSet::new();
        let mut remote_desktop = false;
        let mut first_scan = true;

        loop {
            {
                let state = app.state::<AppState>();
                if state.runtime.lock().unwrap().quitting {
                    return;
                }
            }

            let remote = remote_desktop_active();
            if remote != remote_desktop {
                remote_desktop = remote;
                write_log(
                    &app,
                    if remote {
                        "Remote desktop session detected. Monitoring new input devices."
                    } else {
                        "Remote desktop session ended."
                    },
                );
            }

            let attached = scan_input_devices(&app, &monitored, &mut reported_failures);
            if first_scan {
                first_scan = false;
                if attached > 0 {
                    write_log(
                        &app,
                        format!("Input activity monitor started on {attached} devices"),
                    );
                } else {
                    write_log(
                        &app,
                        "No readable input devices. User activity detection will keep watching for new devices; add the user to the 'input' group.",
                    );
                }
            } else if attached > 0 {
                write_log(
                    &app,
                    format!("Attached {attached} new input device(s) to activity monitor"),
                );
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

#[cfg(target_os = "linux")]
fn scan_input_devices(
    app: &AppHandle,
    monitored: &std::sync::Arc<Mutex<std::collections::HashSet<std::path::PathBuf>>>,
    reported_failures: &mut std::collections::HashSet<std::path::PathBuf>,
) -> usize {
    let Ok(entries) = std::fs::read_dir("/dev/input") else {
        return 0;
    };
    let mut attached = 0usize;

    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("event") {
            continue;
        }
        let path = entry.path();
        if monitored.lock().unwrap().contains(&path) {
            continue;
        }

        match std::fs::File::open(&path) {
            Ok(file) => {
                reported_failures.remove(&path);
                monitored.lock().unwrap().insert(path.clone());
                let thread_monitored = std::sync::Arc::clone(monitored);
                let thread_path = path.clone();
                std::thread::spawn(move || monitor_device(file, thread_path, thread_monitored));
                if LAST_INPUT_MS.load(Ordering::Relaxed) == 0 {
                    LAST_INPUT_MS.store(now_ms(), Ordering::Relaxed);
                }
                attached += 1;
            }
            Err(err) => {
                if reported_failures.insert(path.clone()) {
                    write_log(
                        app,
                        format!("Cannot read input device {}: {err}", path.display()),
                    );
                }
            }
        }
    }

    monitored.lock().unwrap().retain(|path| path.exists());
    reported_failures.retain(|path| path.exists());
    attached
}

#[cfg(target_os = "linux")]
fn remote_desktop_active() -> bool {
    let now = now_ms();
    if let Ok(cache) = REMOTE_DESKTOP_CACHE.lock() {
        if let Some((checked_at, active)) = *cache {
            if now.saturating_sub(checked_at) < 2000 {
                return active;
            }
        }
    }

    let active = detect_remote_desktop_process();
    if let Ok(mut cache) = REMOTE_DESKTOP_CACHE.lock() {
        *cache = Some((now, active));
    }
    active
}

#[cfg(target_os = "linux")]
fn detect_remote_desktop_process() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().parse::<u32>().is_err() {
            continue;
        }
        let base = entry.path();
        let comm = std::fs::read_to_string(base.join("comm")).unwrap_or_default();
        if process_matches(&comm) {
            return true;
        }
        if let Ok(cmdline) = std::fs::read(base.join("cmdline")) {
            if process_matches(&String::from_utf8_lossy(&cmdline)) {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn process_matches(text: &str) -> bool {
    let text = text.to_lowercase();
    REMOTE_DESKTOP_PROCESSES
        .iter()
        .any(|process| text.contains(process))
}

#[cfg(target_os = "linux")]
fn x11_idle_seconds() -> Option<u64> {
    use x11rb::connection::Connection;
    use x11rb::protocol::screensaver::ConnectionExt as _;

    if !x11_session() {
        return None;
    }
    let (connection, screen_num) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen_num)?.root;
    let info = connection.screensaver_query_info(root).ok()?.reply().ok()?;
    Some(u64::from(info.ms_since_user_input) / 1000)
}

#[cfg(target_os = "linux")]
fn x11_session() -> bool {
    if let Ok(kind) = std::env::var("XDG_SESSION_TYPE") {
        return kind.eq_ignore_ascii_case("x11");
    }
    std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some()
}

#[cfg(target_os = "linux")]
fn monitor_device(
    mut file: std::fs::File,
    path: std::path::PathBuf,
    monitored: std::sync::Arc<Mutex<std::collections::HashSet<std::path::PathBuf>>>,
) {
    use std::io::Read;

    const EV_KEY: u16 = 0x01;
    const EV_REL: u16 = 0x02;
    const EV_ABS: u16 = 0x03;
    let size = std::mem::size_of::<libc::input_event>();
    let mut buffer = vec![0u8; size];

    loop {
        if file.read_exact(&mut buffer).is_err() {
            break;
        }
        let event =
            unsafe { std::ptr::read_unaligned(buffer.as_ptr() as *const libc::input_event) };
        if matches!(event.type_, EV_KEY | EV_REL | EV_ABS) {
            LAST_INPUT_MS.store(now_ms(), Ordering::Relaxed);
        }
    }
    monitored.lock().unwrap().remove(&path);
}

#[cfg(target_os = "linux")]
fn fallback_idle_seconds() -> Option<u64> {
    if let Ok(idle) = user_idle::UserIdle::get_time() {
        let seconds = idle.as_seconds();
        if seconds > 0 {
            return Some(seconds);
        }
    }

    if let Ok(output) = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.ScreenSaver",
            "--object-path",
            "/org/freedesktop/ScreenSaver",
            "--method",
            "org.freedesktop.ScreenSaver.GetSessionIdleTime",
        ])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(value) = parse_uint(&text) {
            if value > 0 {
                return Some(value / 1000);
            }
        }
    }

    if let Ok(output) = Command::new("xprintidle").output() {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Ok(ms) = text.trim().parse::<u64>() {
            if ms > 0 {
                return Some(ms / 1000);
            }
        }
    }

    None
}

#[cfg(target_os = "linux")]
fn parse_uint(text: &str) -> Option<u64> {
    let index = text.find("uint")?;
    let rest = &text[index + 4..];
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}
