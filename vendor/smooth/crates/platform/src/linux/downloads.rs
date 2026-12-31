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

const BROWSERS: [(&str, &str); 8] =
    [("msedge", "Edge"), ("chrome", "Chrome"), ("google-chrome-stable", "Chrome"), ("chromium", "Chrome"), ("brave", "Brave"), ("opera", "Opera"), ("firefox", "Firefox"), ("firefox-bin", "Firefox")];

/// The folder browsers put their files in.
pub fn folder() -> String {
    let dirs = std::fs::read_to_string(crate::util::config_dir().join("user-dirs.dirs")).unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let set = dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"').replace("$HOME", &home));
    set.unwrap_or_else(|| format!("{home}/Downloads"))
}

/// Files that browsers have not finished yet end like this.
const PARTS: [&str; 4] = ["crdownload", "part", "opdownload", "partial"];

/// Something that is watched, and what is needed for the next look.
struct Seen {
    d: Download,
    at: std::time::Instant,
}
impl Seen {
    /// So much of it is here now.
    fn step(&mut self, done: u64) {
        let past = self.at.elapsed().as_secs_f64().max(0.05);
        self.at = std::time::Instant::now();
        let now = done.saturating_sub(self.d.done) as f64 / past;
        self.d.done = done;
        self.d.speed = if self.d.history.is_empty() { now } else { self.d.speed * 0.6 + now * 0.4 };
        self.d.history.push(self.d.speed as f32);
        if self.d.history.len() > HISTORY {
            self.d.history.remove(0);
        }
    }
}
/// Which browser has it open.
fn holder(p: &std::path::Path) -> &'static str {
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let open = std::fs::read_dir(e.path().join("fd")).into_iter().flatten().flatten().any(|f| std::fs::read_link(f.path()).is_ok_and(|l| l == p));
        if let Some(b) = open.then(|| browser(&crate::procs::path(pid))).flatten() {
            return b;
        }
    }
    "Browser"
}
/// How large the files are going to be, from the lists that Chrome and those made from it keep. Only their paths and sizes are read.
fn sizes() -> Vec<(String, u64)> {
    let mut out = vec![];
    for b in ["google-chrome", "google-chrome-beta", "chromium", "BraveSoftware/Brave-Browser", "microsoft-edge", "vivaldi", "opera", "thorium"] {
        let dir = crate::util::config_dir().join(b);
        let own = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path().join("History"));
        for f in own.chain([dir.join("History")]) {
            // One who has not written there today gets nothing.
            let fresh = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 86400);
            let Some(db) = crate::sqlite::Db::open(&f).filter(|_| fresh) else { continue };
            let rows = db.rows(c"SELECT current_path, total_bytes FROM downloads WHERE total_bytes > 0 ORDER BY id DESC LIMIT 20", 0);
            out.extend(rows.into_iter().flatten().filter_map(|r| Some((r.first()?.clone(), r.get(1)?.parse().ok()?))));
        }
    }
    out
}
/// `a.zip.crdownload` will be `a.zip`. Firefox writes `x8dK2.a.zip.part` beside an empty `a.zip`.
fn name_of(file: &str) -> Option<String> {
    let (name, end) = file.rsplit_once('.')?;
    if !PARTS.contains(&end) {
        return None;
    }
    let own = name.split_once('.').filter(|(a, b)| end == "part" && a.len() == 8 && b.contains('.')).map_or(name, |s| s.1);
    // Before it is known where it goes.
    Some(if own.starts_with("Unconfirmed ") || own.starts_with(".com.google") { "Download".into() } else { own.to_string() })
}
/// What Steam gets, from the file it keeps for each game.
fn steam(libs: &[PathBuf], root: Option<&PathBuf>) -> Vec<(Download, u64)> {
    let mut out = vec![];
    for f in libs.iter().flat_map(|l| std::fs::read_dir(l.join("steamapps"))).flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if !n.starts_with("appmanifest_") {
            continue;
        }
        let Ok(t) = std::fs::read_to_string(f.path()) else { continue };
        let one = |k: &str| smooth_core::feeds::vdf(&t, k).into_iter().next();
        let number = |k: &str| one(k).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let (all, done) = (number("BytesToDownload"), number("BytesDownloaded"));
        // 4: all of it is here, and nothing else goes on.
        if all == 0 || done >= all || number("StateFlags") == 4 {
            continue;
        }
        let (id, name) = (one("appid").unwrap_or_default(), one("name").unwrap_or_default());
        let mut d = Download::new(format!("steam:{id}"), name, Source::Steam, "Steam");
        d.total = Some(all);
        d.picture = root.and_then(|r| crate::steam::picture(&r.join(format!("appcache/librarycache/{id}")), &["library_header.jpg", "header.jpg"]));
        out.push((d, done));
    }
    out
}

/// Tells what comes in, every other second while something does. Jobs of other programs, such as copying, come from `serve`.
pub fn start(post: crate::Post<Report>) -> std::sync::mpsc::Sender<Cmd> {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::{Duration, Instant};
    let (send, get) = channel::<Cmd>();
    std::thread::spawn(move || {
        let (mut on, mut sources) = (false, vec![Source::Steam, Source::Browsers]);
        let mut seen: Vec<Seen> = vec![];
        let mut said = Report::default();
        let (mut root, mut libs, mut round) = (None, vec![], 0_u32);
        loop {
            // A look at a folder costs nothing, so it is quick to notice; a moment longer while there is nothing.
            let wait = if on { Duration::from_millis(if seen.is_empty() { 3000 } else { 2000 }) } else { Duration::from_secs(3600) };
            match get.recv_timeout(wait) {
                Ok(Cmd::On(yes)) => on = yes,
                Ok(Cmd::Sources(s)) => sources = s,
                Ok(Cmd::Pause(key, pause)) => crate::serve::job(&key, if pause { "suspendRequested" } else { "resumeRequested" }),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let mut now: Vec<(Download, u64)> = vec![];
            let mut ready = vec![];
            if on && sources.contains(&Source::Browsers) {
                let dir = folder();
                let mut told = None;
                for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let file = f.file_name().to_string_lossy().into_owned();
                    let (Some(name), Ok(m)) = (name_of(&file), f.metadata()) else { continue };
                    let key = f.path().to_string_lossy().into_owned();
                    let known = seen.iter().find(|s| s.d.key == key);
                    // One that was left behind long ago does not go on.
                    let old = m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() > 120);
                    if old && known.is_none() {
                        continue;
                    }
                    let from = known.map_or_else(|| holder(&f.path()), |s| s.d.from);
                    let mut total = known.and_then(|s| s.d.total);
                    // It may take a moment until the browser has written it down. After that there is nothing to wait for.
                    if total.is_none() && file.ends_with(".crdownload") && known.is_none_or(|s| s.d.history.len() < 6) {
                        total = told.get_or_insert_with(sizes).iter().find(|s| s.0 == key).map(|s| s.1);
                    }
                    let d = Download { total: total.filter(|t| *t >= m.len()), ..Download::new(key, name, Source::Browsers, from) };
                    now.push((d, m.len()));
                }
                now.extend(crate::serve::jobs());
            }
            if on && sources.contains(&Source::Steam) {
                if round.is_multiple_of(20) {
                    (root, libs) = (crate::steam::root(), crate::steam::libs());
                }
                now.extend(steam(&libs, root.as_ref()));
            }
            round = round.wrapping_add(1);
            for s in std::mem::take(&mut seen) {
                if now.iter().any(|n| n.0.key == s.d.key) {
                    seen.push(s);
                } else {
                    // Gone: either it is all there under its own name, or somebody has stopped it.
                    let whole = std::path::Path::new(&s.d.key).with_file_name(&s.d.name).metadata().is_ok_and(|m| m.len() > 0 && m.len() >= s.d.done);
                    let all = s.d.total.is_some_and(|t| s.d.done as f64 >= t as f64 * 0.98);
                    if on && (whole && s.d.key.starts_with('/') || all) {
                        ready.push(s.d);
                    }
                }
            }
            for (d, done) in now {
                match seen.iter_mut().find(|s| s.d.key == d.key) {
                    Some(s) => {
                        let (history, speed, was) = (std::mem::take(&mut s.d.history), s.d.speed, s.d.done);
                        s.d = Download { history, speed, done: was, ..d };
                        s.step(done);
                    }
                    None => seen.push(Seen { d: Download { done, ..d }, at: Instant::now() }),
                }
            }
            let report = Report { all: seen.iter().map(|s| s.d.clone()).collect(), ready };
            if report != said {
                said = Report { ready: vec![], all: report.all.clone() };
                post(report);
            }
        }
    });
    send
}
impl Download {
    pub(crate) fn job(key: String, name: String, from: &'static str) -> Self {
        Self::new(key, name, Source::Browsers, from)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_part_will_be() {
        assert_eq!(name_of("a.zip.crdownload").as_deref(), Some("a.zip"));
        assert_eq!(name_of("Unconfirmed 1234.crdownload").as_deref(), Some("Download"));
        assert_eq!(name_of("x8dK2abc.a.zip.part").as_deref(), Some("a.zip"));
        assert_eq!(name_of("a.zip"), None);
    }
}
