//! Minimal file logger (no extra dependencies). Logs go to `<data dir>/voice-studio.log`, rotated
//! at 1 MiB, so users can attach them when troubleshooting. Also mirrored to stderr in debug builds.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

struct FileLogger {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info || m.target().starts_with("voice_studio")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:5} {}: {}\n",
            crate::storage::now_ms(),
            record.level(),
            record.target(),
            record.args()
        );
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Ok(mut guard) = self.file.lock() {
            if fs::metadata(&self.path)
                .map(|m| m.len() > 1 << 20)
                .unwrap_or(false)
            {
                *guard = None;
                let _ = fs::rename(&self.path, self.path.with_extension("log.old"));
            }
            if guard.is_none() {
                *guard = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.path)
                    .ok();
            }
            if let Some(f) = guard.as_mut() {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut g) = self.file.lock() {
            if let Some(f) = g.as_mut() {
                let _ = f.flush();
            }
        }
    }
}

pub fn init(dir: &std::path::Path) -> PathBuf {
    let path = dir.join("voice-studio.log");
    let logger = FileLogger {
        path: path.clone(),
        file: Mutex::new(None),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    path
}
