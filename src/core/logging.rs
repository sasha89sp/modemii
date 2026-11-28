use chrono::Local;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::EnvFilter;

const MAX_LOG_BYTES: u64 = 1_048_576; // ~1 MB per file
const MAX_ROTATED_FILES: usize = 3;

struct RotatingState {
    logs_dir: PathBuf,
    read_only: bool,
    file: Option<File>,
    current_size: u64,
}

impl RotatingState {
    fn open_or_rotate(&mut self, incoming: usize) -> Option<&mut File> {
        if self.read_only {
            return None;
        }
        let log_path = self.logs_dir.join("app.log");
        if self.file.is_none() {
            if fs::create_dir_all(&self.logs_dir).is_err() {
                return None;
            }
            let existing_len = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
            if let Ok(f) = OpenOptions::new().create(true).append(true).open(&log_path) {
                self.current_size = existing_len;
                self.file = Some(f);
            }
        }
        if self.current_size.saturating_add(incoming as u64) > MAX_LOG_BYTES {
            self.file = None;
            rotate_logs(&self.logs_dir);
            if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
                self.current_size = 0;
                self.file = Some(f);
            }
        }
        self.file.as_mut()
    }
}

fn rotate_logs(dir: &Path) {
    let oldest = dir.join(format!("app.log.{}", MAX_ROTATED_FILES - 1));
    let _ = fs::remove_file(&oldest);
    for idx in (1..MAX_ROTATED_FILES - 1).rev() {
        let from = dir.join(format!("app.log.{idx}"));
        let to = dir.join(format!("app.log.{}", idx + 1));
        if from.exists() {
            let _ = fs::rename(from, to);
        }
    }
    let current = dir.join("app.log");
    if current.exists() {
        let _ = fs::rename(current, dir.join("app.log.1"));
    }
}

#[derive(Clone)]
struct RotatingLogMaker {
    state: Arc<Mutex<RotatingState>>,
}

struct RotatingLogWriter {
    state: Arc<Mutex<RotatingState>>,
}

impl Write for RotatingLogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Ok(mut st) = self.state.lock() {
            if let Some(f) = st.open_or_rotate(buf.len()) {
                let n = f.write(buf)?;
                st.current_size = st.current_size.saturating_add(n as u64);
                return Ok(n);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Ok(mut st) = self.state.lock() {
            if let Some(f) = st.file.as_mut() {
                let _ = f.flush();
            }
        }
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for RotatingLogMaker {
    type Writer = RotatingLogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        RotatingLogWriter {
            state: self.state.clone(),
        }
    }
}

/// Initializes structured `tracing` file logging in `UserData/Logs/` (3 files × ~1 MB, created lazily).
pub fn init_tracing(logs_dir: PathBuf, level: &str, read_only: bool) {
    let level_norm = match level.trim().to_lowercase().as_str() {
        "error" | "warn" | "info" | "debug" | "trace" => level.trim().to_lowercase(),
        _ => "info".to_string(),
    };
    let filter = EnvFilter::try_new(format!("huawei_e173_studio={level_norm},warn"))
        .unwrap_or_else(|_| EnvFilter::new("info"));

    let maker = RotatingLogMaker {
        state: Arc::new(Mutex::new(RotatingState {
            logs_dir,
            read_only,
            file: None,
            current_size: 0,
        })),
    };

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(true)
        .with_writer(maker)
        .try_init();
}

/// Installs a global panic hook that records timestamp, panic message, location, and backtrace to `UserData/crash.log`.
pub fn install_panic_hook(crash_log_path: PathBuf) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let bt = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "=== CRASH [{ts}] v{} ===\nLocation: {loc}\nMessage: {payload}\nBacktrace:\n{bt}\n\n",
            env!("CARGO_PKG_VERSION")
        );
        if let Some(parent) = crash_log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&crash_log_path)
        {
            let _ = f.write_all(entry.as_bytes());
            let _ = f.sync_all();
        }
        prev(info);
    }));
}

/// Returns a short diagnostic summary if `UserData/crash.log` exists.
pub fn crash_log_notice(crash_log_path: &Path) -> Option<String> {
    let meta = fs::metadata(crash_log_path).ok()?;
    if meta.len() == 0 {
        return None;
    }
    Some(format!(
        "Обнаружен crash.log ({} байт): {} — приложите его при диагностике.",
        meta.len(),
        crash_log_path.display()
    ))
}
