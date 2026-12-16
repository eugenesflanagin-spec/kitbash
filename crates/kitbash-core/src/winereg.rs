// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Minimal editor for Wine's text registry files (`user.reg`). Edits keys
//! in place and leaves every other line untouched, so a Proton prefix never
//! has to be opened with a different Wine version (which would "update" it).

use anyhow::{bail, ensure, Context, Result};
use std::path::{Path, PathBuf};

pub struct RegFile {
    path: PathBuf,
    lines: Vec<String>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `Software\Wine\DllOverrides` -> `[Software\\Wine\\DllOverrides]` header prefix.
fn header(key: &str) -> String {
    format!("[{}]", key.replace('\\', "\\\\"))
}

/// Registry string value, quoted and escaped.
pub fn string(v: &str) -> String {
    format!("\"{}\"", esc(v))
}

pub fn dword(v: u32) -> String {
    format!("dword:{v:08x}")
}

/// Linux path -> Windows path through Wine's Z: drive.
pub fn z_path(p: &Path) -> String {
    format!("Z:{}", p.display().to_string().replace('/', "\\"))
}

/// True if any running process uses this prefix (Wine keeps the registry in
/// memory and would overwrite our edit on exit).
pub fn prefix_in_use(prefix: &Path) -> bool {
    let want = prefix.to_string_lossy().trim_end_matches('/').to_string();
    let Ok(rd) = std::fs::read_dir("/proc") else { return false };
    rd.flatten().any(|e| {
        let env = std::fs::read(e.path().join("environ")).unwrap_or_default();
        env.split(|b| *b == 0).any(|kv| {
            let kv = String::from_utf8_lossy(kv);
            kv.strip_prefix("WINEPREFIX=").is_some_and(|v| v.trim_end_matches('/') == want)
                || kv
                    .strip_prefix("STEAM_COMPAT_DATA_PATH=")
                    .map(|v| v.trim_end_matches('/'))
                    .is_some_and(|v| !v.is_empty() && (want == v || want.starts_with(&format!("{v}/"))))
        })
    })
}

impl RegFile {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        ensure!(text.starts_with("WINE REGISTRY Version 2"), "{} is not a Wine registry file", path.display());
        Ok(RegFile { path: path.into(), lines: text.split('\n').map(String::from).collect() })
    }

    fn section(&self, key: &str) -> Option<(usize, usize)> {
        let h = header(key).to_lowercase();
        let start = self.lines.iter().position(|l| l.to_lowercase().starts_with(&h))?;
        let end = self.lines[start + 1..]
            .iter()
            .position(|l| l.starts_with('['))
            .map(|i| start + 1 + i)
            .unwrap_or(self.lines.len());
        Some((start, end))
    }

    fn value_line(name: &str) -> String {
        if name.is_empty() { "@=".into() } else { format!("\"{}\"=", esc(name)) }
    }

    /// Raw value text (`"..."` or `dword:...`) of `name` under `key`; "" = default value.
    pub fn get(&self, key: &str, name: &str) -> Option<String> {
        let (s, e) = self.section(key)?;
        let p = Self::value_line(name).to_lowercase();
        self.lines[s + 1..e]
            .iter()
            .find(|l| l.to_lowercase().starts_with(&p))
            .map(|l| l[p.len()..].to_string())
    }

    pub fn set(&mut self, key: &str, name: &str, raw: &str) {
        let line = format!("{}{raw}", Self::value_line(name));
        match self.section(key) {
            Some((s, e)) => {
                let p = Self::value_line(name).to_lowercase();
                match self.lines[s + 1..e].iter().position(|l| l.to_lowercase().starts_with(&p)) {
                    Some(i) => self.lines[s + 1 + i] = line,
                    None => {
                        // keep values before the blank line that ends the section
                        let mut at = e;
                        while at > s + 1 && self.lines[at - 1].trim().is_empty() {
                            at -= 1;
                        }
                        self.lines.insert(at, line);
                    }
                }
            }
            None => {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let mut at = self.lines.len();
                while at > 0 && self.lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                let block = vec![String::new(), format!("{} {ts}", header(key)), line];
                self.lines.splice(at..at, block);
            }
        }
    }

    pub fn delete(&mut self, key: &str, name: &str) {
        if let Some((s, e)) = self.section(key) {
            let p = Self::value_line(name).to_lowercase();
            if let Some(i) = self.lines[s + 1..e].iter().position(|l| l.to_lowercase().starts_with(&p)) {
                self.lines.remove(s + 1 + i);
            }
        }
    }

    pub fn delete_section(&mut self, key: &str) {
        if let Some((s, mut e)) = self.section(key) {
            // also drop the blank separator line before it
            let s = if s > 0 && self.lines[s - 1].trim().is_empty() { s - 1 } else { s };
            if e > self.lines.len() {
                e = self.lines.len();
            }
            // a section at the end of the file: keep the file's trailing newline
            if e == self.lines.len() {
                while e > s + 1 && self.lines[e - 1].is_empty() {
                    e -= 1;
                }
            }
            self.lines.drain(s..e);
        }
    }

    /// Write atomically, keeping a one-time `.kitbash-orig` copy of the file
    /// as it was before kitbash first touched it.
    pub fn save(&self) -> Result<()> {
        let orig = self.path.with_extension("reg.kitbash-orig");
        if !orig.exists() {
            std::fs::copy(&self.path, &orig)?;
        }
        let tmp = self.path.with_extension("reg.kitbash-tmp");
        std::fs::write(&tmp, self.lines.join("\n"))?;
        let check = RegFile::load(&tmp);
        if check.is_err() {
            let _ = std::fs::remove_file(&tmp);
            bail!("refusing to write a malformed {}", self.path.display());
        }
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "WINE REGISTRY Version 2\n;; All keys relative to REGISTRY\\\\User\\\\S-1\n\n#arch=win64\n\n[Software\\\\Wine\\\\DllOverrides] 1700000000\n#time=1da\n\"dxgi\"=\"native,builtin\"\n\n[Software\\\\Zed] 1700000000\n\"a\"=\"b\"\n";

    #[test]
    fn edits_preserve_other_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("user.reg");
        std::fs::write(&p, SAMPLE).unwrap();
        let mut r = RegFile::load(&p).unwrap();
        assert_eq!(r.get("Software\\Wine\\DllOverrides", "dxgi").as_deref(), Some("\"native,builtin\""));
        r.set("Software\\Wine\\DllOverrides", "version", &string("native,builtin"));
        r.set("Software\\Example\\App", "InstallPath", &string("Z:\\x\\"));
        r.set("Software\\Example\\App", "Version", &dword(1));
        r.save().unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("\"dxgi\"=\"native,builtin\"\n\"version\"=\"native,builtin\"\n\n[Software\\\\Zed]"));
        assert!(t.contains("[Software\\\\Example\\\\App] "));
        assert!(t.contains("\"InstallPath\"=\"Z:\\\\x\\\\\""));
        assert!(t.contains("\"Version\"=dword:00000001"));

        let mut r = RegFile::load(&p).unwrap();
        r.delete("Software\\Wine\\DllOverrides", "version");
        r.delete_section("Software\\Example\\App");
        r.save().unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim_end(), SAMPLE.trim_end());
        assert_eq!(std::fs::read_to_string(p.with_extension("reg.kitbash-orig")).unwrap(), SAMPLE);
    }
}
