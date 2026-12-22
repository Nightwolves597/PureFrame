//! The activity log: a file, plus the last lines in memory for the Activity page.

use super::{local_time, DATA_DIR};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::Mutex;

const KEEP: usize = 200;
static LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

pub fn recent() -> Vec<String> {
    LINES.lock().unwrap().iter().cloned().collect()
}

pub fn write(msg: &str) {
    let t = local_time();
    let line = format!("{:02}:{:02}:{:02}  {msg}", t.wHour, t.wMinute, t.wSecond);
    let mut lines = LINES.lock().unwrap();
    // Logging must never break the app, so errors are ignored.
    let _ = append(&format!("{:04}-{:02}-{:02} {line}\r\n", t.wYear, t.wMonth, t.wDay));
    lines.push_back(line);
    if lines.len() > KEEP {
        lines.pop_front();
    }
}

fn append(text: &str) -> std::io::Result<()> {
    let file = DATA_DIR.join("pureframe.log");
    std::fs::create_dir_all(&*DATA_DIR)?;
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&file, DATA_DIR.join("pureframe.log.old"));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text.as_bytes())
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::win::log::write(&format!($($t)*)) };
}
