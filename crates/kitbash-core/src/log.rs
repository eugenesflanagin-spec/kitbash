// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Append-only manager log, one timestamped line per event.

use std::io::Write;

pub fn line(msg: impl AsRef<str>) {
    let path = crate::paths::log_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%SZ");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{ts} {}", msg.as_ref());
    }
}

pub fn tail(lines: usize) -> String {
    let text = std::fs::read_to_string(crate::paths::log_file()).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}
