// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Launch log: what happened the last time Steam started a game, gathered
//! from Steam's own logs, Proton's log (when PROTON_LOG is on) and the mod
//! logs in the game folder, with the exit code explained in plain words.

use crate::{library, paths};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub time: String,
    pub text: String,
    /// info | warn | error | step
    pub level: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Exit {
    pub time: String,
    pub code: i64,
    pub meaning: String,
    pub pid: u32,
    /// The launch command itself (the first process Steam tracked), whose
    /// exit code is the one that matters; the others are helpers.
    pub main: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileTail {
    pub name: String,
    pub path: PathBuf,
    pub modified: String,
    /// Written to during this launch.
    pub fresh: bool,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchLog {
    pub appid: Option<u32>,
    pub title: Option<String>,
    pub started: Option<String>,
    pub running: bool,
    pub verdict: String,
    pub steam: Vec<Line>,
    pub exits: Vec<Exit>,
    pub files: Vec<FileTail>,
}

fn steam_logs() -> PathBuf {
    paths::home().join(".local/share/Steam/logs")
}

/// The last `max` bytes of a file, as lossy text starting at a line boundary.
fn tail_text(path: &Path, max: u64) -> String {
    let Ok(mut f) = std::fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max {
        let _ = f.seek(SeekFrom::Start(len - max));
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let t = String::from_utf8_lossy(&buf).replace('\r', "");
    if len > max {
        t.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or(t)
    } else {
        t
    }
}

/// "[2026-01-15 09:47:24] rest" -> ("2026-01-15 09:47:24", "rest")
fn split_ts(l: &str) -> Option<(&str, &str)> {
    let r = l.strip_prefix('[')?;
    let (ts, rest) = r.split_once("] ")?;
    (ts.len() == 19 && ts.is_ascii() && ts.as_bytes()[4] == b'-').then_some((ts, rest))
}

fn level(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("error") || t.contains("failed") || t.contains("execvpe") || (t.contains(" fault") || t.contains("fault:") || t.starts_with("fault") || t.contains("segmentation fault") || t.contains("page fault")) || t.contains("exit code 127") {
        "error"
    } else if t.contains("warn") || t.starts_with("w:") {
        "warn"
    } else if t.contains("using wrapper") || t.contains("launching subprocess") || t.contains("launchapp") {
        "step"
    } else {
        "info"
    }
}

pub fn explain(code: i64) -> String {
    match code {
        0 => "exited normally".into(),
        -1 => "stopped by Steam (game closed, or Steam's reaper ended the process tree)".into(),
        1 => "the game or a launch step reported a general error".into(),
        2 => "a launch step was given bad arguments".into(),
        126 => "a program in the launch chain isn't executable (permissions)".into(),
        127 => "a program in the launch chain wasn't found: a launch wrapper, gamemoderun, or a command in the launch options".into(),
        130 => "interrupted (Ctrl+C)".into(),
        134 => "aborted (SIGABRT): a crash".into(),
        137 => "killed (SIGKILL), often out of memory".into(),
        139 => "crashed with a segmentation fault (SIGSEGV)".into(),
        143 => "terminated (SIGTERM)".into(),
        c if c > 128 && c < 160 => format!("killed by signal {}", c - 128),
        c => format!("exited with code {c}"),
    }
}

/// Start of the most recent launch for `appid` (or any app when None).
/// `text` may hold several Steam logs: "GameAction … LaunchApp" lines are in
/// console_log.txt, "Adding process" lines in console-linux.txt. The latest
/// line decides the app; the launch starts at the first line of its last
/// burst, preferring LaunchApp lines (process lines also appear while a game
/// exits), minus 5 s for bgmod's own lines.
fn last_launch(text: &str, appid: Option<u32>) -> Option<(u32, String)> {
    let mut actions: Vec<(String, u32)> = Vec::new();
    let mut procs: Vec<(String, u32)> = Vec::new();
    for l in text.lines() {
        let Some((ts, rest)) = split_ts(l) else { continue };
        if let Some(i) = rest.find("GameAction [AppID ") {
            if rest.contains("LaunchApp") {
                if let Some(id) = rest[i + 18..].split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()) {
                    actions.push((ts.to_string(), id));
                }
            }
        } else if let Some(id) = rest.strip_prefix("Adding process ").and_then(|r| r.rsplit("gameID ").next()).and_then(|n| n.trim().parse().ok()) {
            procs.push((ts.to_string(), id));
        }
    }
    actions.sort();
    procs.sort();
    let wanted = |id: &u32| appid.is_none_or(|a| a == *id);
    let id = actions.iter().chain(procs.iter()).filter(|(_, id)| wanted(id)).max()?.1;
    let secs = |t: &str| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S").map(|d| d.and_utc().timestamp()).unwrap_or(0);
    let burst_start = |hits: &[(String, u32)]| -> Option<String> {
        let mine: Vec<&String> = hits.iter().filter(|(_, i)| *i == id).map(|(t, _)| t).collect();
        let mut start = (*mine.last()?).clone();
        for t in mine.iter().rev() {
            if secs(&start) - secs(t) > 20 {
                break;
            }
            start = (*t).clone();
        }
        Some(start)
    };
    // Steam's LaunchApp lines mark real launches; "Adding process" lines also
    // appear while a game runs or exits, so they're only the fallback.
    let start = match burst_start(&actions) {
        Some(a) => a,
        None => burst_start(&procs)?,
    };
    let lead = chrono::NaiveDateTime::parse_from_str(&start, "%Y-%m-%d %H:%M:%S")
        .map(|d| (d - chrono::Duration::seconds(5)).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or(start);
    Some((id, lead))
}

/// The game is running while Steam's per-game reaper ("reaper SteamLaunch
/// AppId=N") exists.
pub fn is_running(appid: u32) -> bool {
    let needle = format!("AppId={appid}");
    std::fs::read_dir("/proc")
        .map(|rd| {
            rd.flatten().any(|e| {
                let Ok(c) = std::fs::read(e.path().join("cmdline")) else { return false };
                let args: Vec<&[u8]> = c.split(|b| *b == 0).collect();
                args.first().is_some_and(|a0| a0.ends_with(b"/reaper"))
                    && args.contains(&b"SteamLaunch".as_slice())
                    && args.contains(&needle.as_bytes())
            })
        })
        .unwrap_or(false)
}

fn file_tail(name: &str, path: &Path, since: Option<&str>, lines: usize) -> Option<FileTail> {
    let meta = std::fs::metadata(path).ok()?;
    let modified: chrono::DateTime<chrono::Local> = meta.modified().ok()?.into();
    let m = modified.format("%Y-%m-%d %H:%M:%S").to_string();
    let text = tail_text(path, 256 * 1024);
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    Some(FileTail {
        name: name.into(),
        path: path.into(),
        fresh: since.is_some_and(|s| m.as_str() >= s),
        modified: m,
        lines: all[all.len().saturating_sub(lines)..]
            .iter()
            .map(|l| Line { time: String::new(), text: l.to_string(), level: level(l).into() })
            .collect(),
    })
}

pub fn collect(appid: Option<u32>) -> LaunchLog {
    let console = tail_text(&steam_logs().join("console-linux.txt"), 3 * 1024 * 1024);
    let actions = tail_text(&steam_logs().join("console_log.txt"), 2 * 1024 * 1024);
    let Some((id, started)) = last_launch(&format!("{actions}\n{console}"), appid) else {
        return LaunchLog {
            appid,
            title: None,
            started: None,
            running: false,
            verdict: "No game launch found in Steam's log yet. Start a game and this view fills in live.".into(),
            steam: vec![],
            exits: vec![],
            files: vec![],
        };
    };
    // If Steam ended a session for this app ("Remove N from running list")
    // and the app's processes started again later without a LaunchApp line,
    // that later burst is the launch we want.
    let gp_all = tail_text(&steam_logs().join("gameprocess_log.txt"), 512 * 1024);
    let removed: Vec<String> = gp_all
        .lines()
        .filter_map(|l| {
            let (ts, rest) = split_ts(l)?;
            (rest.trim() == format!("Remove {id} from running list") && ts >= started.as_str()).then(|| ts.to_string())
        })
        .collect();
    let mut started = started;
    if let Some(last_removal) = removed.last() {
        if let Some(next) = console.lines().filter_map(split_ts).find(|(ts, rest)| {
            ts > &last_removal.as_str() && rest.starts_with("Adding process ") && rest.ends_with(&format!("gameID {id}"))
        }) {
            started = chrono::NaiveDateTime::parse_from_str(next.0, "%Y-%m-%d %H:%M:%S")
                .map(|d| (d - chrono::Duration::seconds(5)).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|_| next.0.to_string());
        }
    }
    let game = library::cached().ok().and_then(|g| g.into_iter().find(|g| g.steam_appid == Some(id)));
    let ids = [format!("AppID {id}"), format!("gameID {id}"), format!("AppId={id}"), format!("game {id}")];

    let gp = tail_text(&steam_logs().join("gameprocess_log.txt"), 512 * 1024);
    let mut main_pid: Option<u32> = None;
    let mut exits: Vec<Exit> = Vec::new();
    for l in gp.lines() {
        let Some((ts, rest)) = split_ts(l) else { continue };
        if ts < started.as_str() || !rest.starts_with(&format!("AppID {id} ")) {
            continue;
        }
        let pid_after = |key: &str| rest.split(key).nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<u32>().ok());
        if rest.contains("as a tracked process") && main_pid.is_none() {
            main_pid = pid_after("adding PID ");
        }
        if let (Some(pid), Some(code)) = (pid_after("tracking PID "), rest.rsplit("exit code ").next().and_then(|c| c.trim().parse::<i64>().ok())) {
            exits.push(Exit { time: ts[11..].into(), meaning: explain(code), code, pid, main: Some(pid) == main_pid });
        }
    }
    let running = is_running(id);
    // The launch ends when the last process exits; later bgmod lines belong to other games.
    let end = if running { None } else { exits.last().map(|e| format!("{} {}", &started[..10], e.time)) };

    // Lines from this launch on: anything naming the app, bgmod's own lines
    // ("YYYY-MM-DD HH:MM:SS - …"), pressure-vessel, and errors.
    let mut steam = Vec::new();
    for l in console.lines() {
        let Some((ts, rest)) = split_ts(l) else { continue };
        if ts < started.as_str() || end.as_deref().is_some_and(|e| ts > e) {
            continue;
        }
        let bgmod = rest.is_char_boundary(22) && rest.len() > 22 && rest.as_bytes().get(4) == Some(&b'-') && rest.get(19..22) == Some(" - ");
        let relevant = bgmod
            || ids.iter().any(|i| rest.contains(i.as_str()))
            || rest.starts_with("pressure-vessel")
            || rest.contains("execvpe")
            || rest.starts_with("Proton:")
            || rest.starts_with("wine:");
        if relevant && !rest.contains("Controller") && !rest.contains("Arg ") {
            let text = if bgmod { format!("bgmod: {}", rest.get(22..).unwrap_or("")) } else { rest.to_string() };
            steam.push(Line { time: ts[11..].into(), level: level(&text).into(), text });
        }
    }
    if steam.len() > 400 {
        steam.drain(..steam.len() - 400);
    }

    let mut files = Vec::new();
    if let Some(g) = &game {
        let dir = g.target_dir();
        if let Some(t) = file_tail("OptiScaler.log", &dir.join("OptiScaler.log"), Some(&started), 60) {
            files.push(t);
        }
        if let Some(od) = g.optiscaler.as_ref().filter(|od| **od != dir) {
            if let Some(t) = file_tail("OptiScaler.log", &od.join("OptiScaler.log"), Some(&started), 60) {
                files.push(t);
            }
        }
    }
    if let Some(t) = file_tail("Proton log", &paths::home().join(format!("steam-{id}.log")), Some(&started), 80) {
        files.push(t);
    }

    let wrapper = steam.iter().rev().find_map(|l| l.text.split("Using wrapper: ").nth(1).map(|w| w.trim().to_string()));
    let key_exit = exits.iter().find(|e| e.main).or(exits.last());
    let verdict = match (running, key_exit) {
        (true, _) => "The game is running.".to_string(),
        (false, Some(e)) if e.code == 127 => format!(
            "The game never started: {}.{}",
            e.meaning,
            wrapper
                .map(|w| format!(" GOverlay launched it through the wrapper '{w}' — check the GOverlay tab."))
                .unwrap_or_default()
        ),
        (false, Some(e)) => format!("The game stopped at {}: {}.", e.time, e.meaning),
        (false, None) => "Launch started; no exit recorded yet.".to_string(),
    };
    LaunchLog { appid: Some(id), title: game.map(|g| g.title), started: Some(started), running, verdict, steam, exits, files }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_last_launch_and_explains() {
        let c = "[2026-01-15 09:43:46] GameAction [AppID 1234560, ActionID 1] : LaunchApp changed task to CreatingProcess with \"\"\n\
                 [2026-01-15 09:47:24] Adding process 4242 for gameID 9999990\n";
        // start = first line of the burst, minus 5 s for bgmod's lines
        assert_eq!(last_launch(c, None), Some((9999990, "2026-01-15 09:47:19".into())));
        assert_eq!(last_launch(c, Some(1234560)), Some((1234560, "2026-01-15 09:43:41".into())));
        let burst = "[2026-01-15 10:13:14] Adding process 1 for gameID 7\n[2026-01-15 10:13:18] Adding process 2 for gameID 7\n";
        assert_eq!(last_launch(burst, None), Some((7, "2026-01-15 10:13:09".into())));
        // a game running 9 minutes that adds a child must keep its LaunchApp start
        let long = "[2026-01-15 10:00:00] GameAction [AppID 7, ActionID 3] : LaunchApp changed task to CreatingProcess with \"\"\n\
                    [2026-01-15 10:00:02] Adding process 100 for gameID 7\n[2026-01-15 10:09:00] Adding process 200 for gameID 7\n";
        assert_eq!(last_launch(long, None), Some((7, "2026-01-15 09:59:55".into())));
        assert_eq!(split_ts("[2026-zééééééx] AppID 7"), None, "non-ASCII timestamp must not panic later");
        assert_eq!(level("Loading default config"), "info");
        assert_eq!(level("wine: Unhandled page fault on read access"), "error");
        // a process added while the game exits must not count as a new launch
        let exiting = "[2026-01-15 10:13:10] GameAction [AppID 7, ActionID 3] : LaunchApp changed task to CreatingProcess with \"\"\n\
                       [2026-01-15 10:13:14] Adding process 1 for gameID 7\n[2026-01-15 10:14:01] Adding process 9 for gameID 7\n";
        assert_eq!(last_launch(exiting, None), Some((7, "2026-01-15 10:13:05".into())));
        assert!(explain(127).contains("wasn't found"));
        assert_eq!(split_ts("[2026-01-15 09:47:24] x"), Some(("2026-01-15 09:47:24", "x")));
    }
}
