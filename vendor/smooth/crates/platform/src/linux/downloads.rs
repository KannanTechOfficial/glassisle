use smooth_core::config::DownloadSource as Source;
use std::path::PathBuf;

/// The points of the graph: the last minute.
pub const HISTORY: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Paused,
    Queued,
    Verifying,
    Installing,
}

impl State {
    pub fn at_work(self) -> bool {
        matches!(self, State::Running | State::Verifying | State::Installing)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Download {
    /// Says which one is meant, for as long as it lasts.
    pub key: String,
    pub name: String,
    pub source: Source,
    /// What the program is called: "Steam", "Edge".
    pub from: &'static str,
    /// Bytes that are here.
    pub done: u64,
    /// `None`: nobody says how much there is to come.
    pub total: Option<u64>,
    /// Bytes per second, smoothed.
    pub speed: f64,
    pub state: State,
    pub picture: Option<PathBuf>,
    pub can_pause: bool,
    /// The speed is what the program writes to the disk, and there is nothing else to know.
    pub disk: bool,
    /// The speed over the last minute, oldest first.
    pub history: Vec<f32>,
}

impl Download {
    fn new(key: String, name: String, source: Source, from: &'static str) -> Self {
        Download { key, name, source, from, done: 0, total: None, speed: 0.0, state: State::Running, picture: None, can_pause: false, disk: false, history: vec![] }
    }
    /// Utility: for tests and pictures.
    pub fn sample(key: &str, source: Source, from: &'static str) -> Self {
        Self::new(key.into(), key.into(), source, from)
    }
    /// 0–1, if the whole is known.
    pub fn share(&self) -> Option<f32> {
        self.total.filter(|t| *t > 0).map(|t| (self.done as f64 / t as f64).min(1.0) as f32)
    }
    /// Seconds until it is done, if that can be told.
    pub fn left(&self) -> Option<i64> {
        let t = self.total?;
        // Over the last twenty seconds, so that the time does not jump with every look.
        let lately: Vec<f64> = self.history.iter().rev().take(10).map(|v| *v as f64).filter(|v| *v > 0.0).collect();
        let speed = if lately.is_empty() { self.speed } else { lately.iter().sum::<f64>() / lately.len() as f64 };
        (self.state == State::Running && self.speed > 16_384.0 && speed > 16_384.0 && t > self.done).then(|| ((t - self.done) as f64 / speed).ceil() as i64)
    }
}

/// All of them as one.
#[derive(Debug, Default, PartialEq)]
pub struct Sum {
    pub done: u64,
    /// Of those that say how much they are: what is here of them, and how much they are. The others, such as
    /// downloads of browsers, are left out of the percent.
    pub known: u64,
    pub total: Option<u64>,
    pub speed: f64,
    pub history: Vec<f32>,
}

impl Sum {
    pub fn of(all: &[Download]) -> Sum {
        let mut s = Sum::default();
        let long = all.iter().map(|d| d.history.len()).max().unwrap_or(0);
        s.history = vec![0.0; long];
        for d in all {
            s.done += d.done;
            if let Some(t) = d.total {
                s.known += d.done;
                s.total = Some(s.total.unwrap_or(0) + t);
            }
            s.speed += d.speed;
            // Newest next to newest.
            for (to, v) in s.history.iter_mut().rev().zip(d.history.iter().rev()) {
                *to += v;
            }
        }
        s
    }
    pub fn share(&self) -> Option<f32> {
        self.total.filter(|t| *t > 0).map(|t| (self.known as f64 / t as f64).min(1.0) as f32)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub all: Vec<Download>,
    /// Those that have just finished.
    pub ready: Vec<Download>,
}

pub enum Cmd {
    /// Whether anybody wants to know.
    On(bool),
    Sources(Vec<Source>),
    /// Pause one, or go on with it. Only for those with `can_pause`.
    Pause(String, bool),
}

/// The browser this program is, by its file: as in `Download::from`.
pub fn browser(exe: &str) -> Option<&'static str> {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    BROWSERS.iter().find(|b| b.0 == file).map(|b| b.1)
}

const BROWSERS: [(&str, &str); 5] = [("msedge.exe", "Edge"), ("chrome.exe", "Chrome"), ("brave.exe", "Brave"), ("opera.exe", "Opera"), ("firefox.exe", "Firefox")];

/// The folder browsers put their files in.
pub fn folder() -> String {
    let dirs = std::fs::read_to_string(crate::util::config_dir().join("user-dirs.dirs")).unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let set = dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"').replace("$HOME", &home));
    set.unwrap_or_else(|| format!("{home}/Downloads"))
}
