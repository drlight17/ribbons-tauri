use chrono::Local;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

const MAX_LOGS_PER_SECOND: u32 = 20;
const DUPLICATE_WINDOW: Duration = Duration::from_secs(5);

struct LogThrottle {
    last_message: String,
    last_at: Option<Instant>,
    suppressed: u32,
    window_start: Option<Instant>,
    window_count: u32,
}

static LOG_THROTTLE: Mutex<LogThrottle> = Mutex::new(LogThrottle {
    last_message: String::new(),
    last_at: None,
    suppressed: 0,
    window_start: None,
    window_count: 0,
});

pub fn write_log(app: &AppHandle, message: impl AsRef<str>) {
    let message = message.as_ref();
    let now = Instant::now();
    let suppressed = {
        let Ok(mut throttle) = LOG_THROTTLE.lock() else {
            return;
        };

        let new_window = throttle
            .window_start
            .map_or(true, |start| now.duration_since(start) >= Duration::from_secs(1));
        if new_window {
            throttle.window_start = Some(now);
            throttle.window_count = 0;
        }

        let duplicate = throttle.last_message.as_str() == message
            && throttle
                .last_at
                .map_or(false, |at| now.duration_since(at) < DUPLICATE_WINDOW);
        if duplicate || throttle.window_count >= MAX_LOGS_PER_SECOND {
            throttle.suppressed = throttle.suppressed.saturating_add(1);
            return;
        }

        let pending = throttle.suppressed;
        throttle.suppressed = 0;
        throttle.last_message.clear();
        throttle.last_message.push_str(message);
        throttle.last_at = Some(now);
        throttle.window_count += 1;
        pending
    };

    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
    if suppressed > 0 {
        emit(
            app,
            &format!("[{timestamp}] ({suppressed} repeated log messages suppressed)"),
        );
    }
    emit(app, &format!("[{timestamp}] {message}"));
}

fn emit(app: &AppHandle, line: &str) {
    println!("{line}");

    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let logging = state
        .store
        .lock()
        .map(|store| store.get_bool_or("logging", false))
        .unwrap_or(false);

    if !logging {
        return;
    }

    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&state.log_path)
    {
        let _ = writeln!(file, "{line}");
    }
}
