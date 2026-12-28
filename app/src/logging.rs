//! A small append-only log next to the program (backgroundbuddy.log), for support.
//! Never logs the pairing token.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();

pub fn init(path: PathBuf) {
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let _ = FILE.set(Mutex::new(file));
}

pub fn note(text: &str) {
    let Some(lock) = FILE.get() else { return };
    let Ok(mut guard) = lock.lock() else { return };
    let Some(file) = guard.as_mut() else { return };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "{secs} {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_appends_a_line_to_the_log_file() {
        let path = std::env::temp_dir().join(format!("bb-log-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        init(path.clone());
        note("first");
        note("second");
        let text = std::fs::read_to_string(&path).unwrap();
        // other tests run at the same time and write their lines in between
        let line = |end: &str| text.lines().position(|l| l.ends_with(end));
        assert!(line(" first").unwrap() < line(" second").unwrap());
        let _ = std::fs::remove_file(&path);
    }
}
