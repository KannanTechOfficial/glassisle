// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Frame rate of a game on Linux, from the log of MangoHud.
//!
//! No system service counts the frames of other programs. MangoHud does it
//! inside the game and writes them to a file. While frames are counted, a file
//! called `on` lies in our folder; the bar then starts games through MangoHud,
//! with that folder for the log and nothing of MangoHud on the screen.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A log that is older belongs to a game that has ended or stands still.
const FRESH: Duration = Duration::from_secs(3);
/// So long the logs of games that have ended are left alone.
const KEEP: Duration = Duration::from_secs(3600);

pub struct Session {
    folder: PathBuf,
}

/// In the home folder, because games in the container of Steam see that too.
fn folder() -> Option<PathBuf> {
    let set = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let cache = set("XDG_CACHE_HOME").or_else(|| Some(set("HOME")?.join(".cache")))?;
    Some(cache.join("glassisle/frames"))
}

fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

fn age(path: &Path) -> Option<Duration> {
    let changed = fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(
        SystemTime::now()
            .duration_since(changed)
            .unwrap_or_default(),
    )
}

fn logs(folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    all.map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "csv"))
        .collect()
}

impl Session {
    pub fn start() -> Result<Self, String> {
        if !installed("mangohud") {
            return Err("Counting frames needs MangoHud: sudo apt install mangohud".to_owned());
        }
        let folder = folder().ok_or("There is no home folder")?;
        let made = fs::create_dir_all(&folder)
            .and_then(|()| fs::write(folder.join("on"), std::process::id().to_string()));
        made.map_err(|error| format!("Couldn't prepare the frame log: {error}"))?;
        for log in logs(&folder) {
            if age(&log).is_some_and(|age| age > KEEP) {
                let _ = fs::remove_file(log);
            }
        }
        Ok(Self { folder })
    }

    pub fn rate(&self, pid: u32) -> Option<f32> {
        let process = PathBuf::from(format!("/proc/{pid}"));
        let environ = fs::read(process.join("environ")).ok()?;
        // Whoever starts a game through MangoHud with a log of their own has it counted too.
        let folder = output_folder(&environ)?;
        let running: Vec<(PathBuf, Duration)> = logs(&folder)
            .into_iter()
            .filter_map(|log| age(&log).map(|age| (log, age)))
            .filter(|(_, age)| *age <= FRESH)
            .collect();
        let names = names(&process);
        let own = running
            .iter()
            .filter(|(log, _)| names.iter().any(|name| belongs(log, name)))
            .min_by_key(|(_, age)| *age);
        // A game may draw in another process than the one with the window.
        let log = own.or(match running.as_slice() {
            [only] => Some(only),
            _ => None,
        })?;
        last_rate(&read_ends(&log.0)?)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.folder.join("on"));
    }
}

/// Where the MangoHud of a process writes its log.
fn output_folder(environ: &[u8]) -> Option<PathBuf> {
    let config = environ
        .split(|byte| *byte == 0)
        .find_map(|entry| entry.strip_prefix(b"MANGOHUD_CONFIG="))?;
    let config = std::str::from_utf8(config).ok()?;
    let folder = config
        .split(',')
        .find_map(|part| part.trim().strip_prefix("output_folder="))?;
    Some(PathBuf::from(folder)).filter(|folder| folder.is_absolute())
}

/// What a process may be called in the name of its log.
fn names(process: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(program) = fs::read_link(process.join("exe")) {
        names.extend(
            program
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()),
        );
    }
    if let Ok(line) = fs::read(process.join("cmdline")) {
        let first = line.split(|byte| *byte == 0).next().unwrap_or_default();
        // Wine has the path of Windows there.
        let first = String::from_utf8_lossy(first);
        names.extend(first.rsplit(['/', '\\']).next().map(str::to_owned));
    }
    names.retain(|name| !name.is_empty());
    names
}

/// `game_2026-12-31_19-08-18.csv` is the log of `game` or `game.exe`.
fn belongs(log: &Path, name: &str) -> bool {
    let stem = |name: &str| name.strip_suffix(".exe").unwrap_or(name).to_lowercase();
    let Some(log) = log.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let mut parts = log.rsplitn(3, '_').skip(2);
    parts.next().is_some_and(|game| stem(game) == stem(name))
}

/// The beginning of the log, with the names of the columns, and its end.
fn read_ends(log: &Path) -> Option<String> {
    let mut file = File::open(log).ok()?;
    let mut start = Vec::new();
    file.by_ref().take(2048).read_to_end(&mut start).ok()?;
    let length = file.metadata().ok()?.len();
    if length > 2048 {
        file.seek(SeekFrom::Start(length.saturating_sub(1024).max(2048)))
            .ok()?;
        file.take(4096).read_to_end(&mut start).ok()?;
    }
    Some(String::from_utf8_lossy(&start).into_owned())
}

fn last_rate(log: &str) -> Option<f32> {
    let mut lines = log.lines();
    let columns: Vec<&str> = lines
        .by_ref()
        .map(|line| line.split(',').collect::<Vec<_>>())
        .find(|columns| columns.contains(&"fps") && columns.contains(&"frametime"))?;
    let at = columns.iter().position(|column| *column == "fps")?;
    // The last line may be half written, and one may be cut where the end begins.
    lines
        .rev()
        .map(|line| line.split(',').collect::<Vec<_>>())
        .find(|values| values.len() == columns.len())
        .and_then(|values| values[at].parse::<f32>().ok())
        .filter(|rate| rate.is_finite() && (0.1..=10_000.0).contains(rate))
}

/// The folder and its `on` go with the counter; this is for an exit without that.
pub fn stop_by_name() {
    if let Some(folder) = folder() {
        let _ = fs::remove_file(folder.join("on"));
    }
}

/// The bar says which window is in front, followed by its own process.
pub fn foreground_pid() -> u32 {
    let said = std::env::var_os("XDG_RUNTIME_DIR")
        .and_then(|dir| fs::read_to_string(Path::new(&dir).join("glassisle-front")).ok());
    said.as_deref()
        .and_then(|said| front(said, |bar| Path::new(&format!("/proc/{bar}")).exists()))
        .unwrap_or(0)
}

fn front(said: &str, runs: impl Fn(u32) -> bool) -> Option<u32> {
    let (front, bar) = said.trim().split_once(' ')?;
    bar.parse().ok().filter(|bar| runs(*bar))?;
    front.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "os,cpu,gpu\nUbuntu,Core i5,Iris\nfps,frametime,cpu_load,elapsed\n62.7,15.9,23,500\n59.5,16.7,24,1000\n";

    #[test]
    fn the_last_whole_line_counts() {
        assert_eq!(last_rate(LOG), Some(59.5));
        assert_eq!(last_rate(&format!("{LOG}144.2,6")), Some(59.5));
        assert_eq!(last_rate(&format!("{LOG}144.2,6.9,20,1500\n")), Some(144.2));
        assert_eq!(last_rate("os,cpu\nUbuntu,i5\n"), None);
        assert_eq!(last_rate("fps,frametime\ninf,0\n"), None);
    }

    #[test]
    fn a_log_belongs_to_its_game() {
        let log = Path::new("/x/my_game_2026-12-31_19-08-18.csv");
        assert!(belongs(log, "my_game"));
        assert!(belongs(log, "My_Game.exe"));
        assert!(!belongs(log, "my"));
        assert!(!belongs(Path::new("/x/summary.csv"), "summary"));
    }

    #[test]
    fn the_folder_is_the_one_the_game_was_given() {
        let environ =
            b"A=1\0MANGOHUD_CONFIG=alpha=0,output_folder=/home/a/log,autostart_log=1\0B=2\0";
        assert_eq!(output_folder(environ), Some(PathBuf::from("/home/a/log")));
        assert_eq!(output_folder(b"A=1\0"), None);
        assert_eq!(output_folder(b"MANGOHUD_CONFIG=output_folder=log\0"), None);
    }

    #[test]
    fn a_long_log_is_read_at_both_ends() {
        let file = std::env::temp_dir().join(format!("glassisle-frames-{}", std::process::id()));
        let mut long = LOG.to_owned();
        (0..2000).for_each(|n| long.push_str(&format!("60.0,16.6,20,{n}\n")));
        long.push_str("75.5,13.2,20,9999\n");
        fs::write(&file, long).unwrap();
        let read = read_ends(&file);
        fs::remove_file(&file).unwrap();
        assert_eq!(last_rate(&read.unwrap()), Some(75.5));
    }

    #[test]
    fn the_front_counts_while_the_bar_runs() {
        assert_eq!(front("4711 12\n", |bar| bar == 12), Some(4711));
        assert_eq!(front("4711 12\n", |_| false), None);
        assert_eq!(front("", |_| true), None);
    }
}
