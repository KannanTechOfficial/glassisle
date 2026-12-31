//! What a day is made of: to-dos, appointments, the timer, songs, what was used and for how long, and what the tools for AI tell.
use crate::app::{App, Msg, Post};
use crate::parts::jobs::Found;
use crate::state::*;
use crate::views::topic;
use smooth_core::agents::{Agent, Phase};
use smooth_core::config::Island;
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::start::{StartPins, Tile, AMONG_ALL};
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{feeds, ics, lyrics, quickadd, store, usage};
use smooth_platform as os;
use smooth_platform::clipboard::Clip;
use smooth_platform::notify::Note;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A login code can be copied from the pill for that long.
const CODE: Duration = Duration::from_secs(30);

fn file(name: &str) -> PathBuf {
    os::util::data_dir().join(name)
}
fn home(rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest)
}
fn age(p: &Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// What has changed and is not written down yet.
#[derive(Default)]
pub struct Unsaved {
    todos: bool,
    own: bool,
    used: bool,
    screen: bool,
}
/// When to look again.
pub struct Looks {
    calendars: Option<Instant>,
    github: Option<Instant>,
    limits: Option<Instant>,
    lyrics: Option<Instant>,
    save: Option<Instant>,
    /// The song that is wanted, and all that are known.
    wish: Option<String>,
    songs: std::collections::HashMap<String, lyrics::Words>,
    /// The app in front, and since when that is not counted yet.
    front: (String, i64),
    unsaved: Unsaved,
}
impl Default for Looks {
    fn default() -> Self {
        let now = Some(Instant::now());
        Looks { calendars: now, github: now, limits: now, lyrics: None, save: None, wish: None, songs: Default::default(), front: (String::new(), os::util::now()), unsaved: Default::default() }
    }
}

/// Calendars from last year to next year; one that cannot be fetched keeps its last copy.
fn calendars(post: &Post, urls: Vec<String>) {
    let post = post.clone();
    std::thread::spawn(move || {
        let today = Date::of(os::util::local_now());
        let dir = file("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let name = u.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
            let copy = dir.join(format!("{name:016x}.ics"));
            let text = match os::web::get(u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &os::util::to_local));
        }
        all.sort_by_key(|e| e.start);
        post(Msg::Events(all));
    });
}
fn github(post: &Post, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let (post, url) = (post.clone(), format!("https://github.com/users/{user}/contributions"));
    std::thread::spawn(move || {
        if let Ok(t) = os::web::get(&url) {
            post(Msg::Github(feeds::contributions(&t)));
        }
    });
}
/// The words of what is playing, from the free library at lrclib.net. Only as many questions as it takes.
fn words(post: &Post, key: String, asks: Vec<String>, duration: f64) {
    let post = post.clone();
    std::thread::spawn(move || {
        let (mut all, mut failed) = (vec![], false);
        for url in asks {
            match os::web::get(&url) {
                Ok(j) => all.push(lyrics::songs(&j)),
                Err(_) => failed = true,
            }
            if all.last().is_some_and(|a| lyrics::pick(a, duration).is_some()) {
                break;
            }
        }
        let found = lyrics::choose(&all, duration);
        post(Msg::Lyrics(key, (!failed || !found.lines.is_empty()).then_some(found)));
    });
}
/// The limits the tools left on this computer, and whatever else the settings name.
fn limits(post: &Post, cfg: &smooth_core::config::Ai) {
    let (post, cfg) = (post.clone(), cfg.clone());
    std::thread::spawn(move || {
        let mut all = vec![];
        let app = home(".config/Claude/plan-usage-history.json");
        let claude = app.is_file();
        if cfg.claude {
            let f = file("claude.json");
            all.extend(std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)));
            all.extend(std::fs::read_to_string(&app).ok().and_then(|t| usage::claude_app(&t, os::util::now())));
        }
        let codex_home = std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map_or_else(|| home(".codex"), PathBuf::from);
        let codex_since = age(&codex_home.join("auth.json"));
        if cfg.codex {
            all.extend(codex(codex_home.join("sessions"), codex_since));
        }
        let t3_home = std::env::var_os("T3CODE_HOME").map_or_else(|| home(".t3"), PathBuf::from);
        let files: Option<Vec<PathBuf>> = std::fs::read_dir(t3_home.join("caches")).ok().map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect());
        let mut t3: Vec<_> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { codex_since, t3: files.map(|_| t3.len()), claude, own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        post(Msg::Limits(all, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let Ok(mut kept) = KEPT.lock() else { return String::new() };
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
fn codex(root: PathBuf, since: Option<i64>) -> Option<usage::Plan> {
    use std::io::{Read, Seek, SeekFrom};
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.truncate(5);
    usage::newest_codex(&files, since, |f| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        Some(b)
    })
}

fn song_key(t: &os::media::Track) -> String {
    format!("{}\n{}\n{:.0}", t.title, t.artist, t.duration)
}

impl App {
    pub fn load_day(&mut self) {
        let st = &mut self.st;
        st.todos = store::load(&file("todos.json"));
        st.own = store::load(&file("events.json"));
        st.screen = store::load(&file("screen.json"));
        st.used = store::load(&file("recent-apps.json"));
        // Those ticked off before today have done their duty.
        let today = Date::of(os::util::local_now());
        st.todos.retain(|t| !(t.done && t.day < today));
        let old = os::util::local_now() - 90 * 86400;
        st.own.retain(|e| e.start > old);
        st.autostart = crate::kde::autostart();
    }
    pub fn save_day(&mut self) {
        self.looks.save = None;
        let u = std::mem::take(&mut self.looks.unsaved);
        if self.trial && !self.guest {
            return;
        }
        let guest = self.guest;
        let st = &self.st;
        let done = [
            !u.todos || store::save(&file("todos.json"), &st.todos).is_ok(),
            !u.own || store::save(&file("events.json"), &st.own).is_ok(),
            guest || !u.used || store::save(&file("recent-apps.json"), &st.used).is_ok(),
            guest || !u.screen || store::save(&file("screen.json"), &st.screen).is_ok(),
        ];
        for (name, wrote) in [("todos.json", u.todos), ("events.json", u.own), ("recent-apps.json", u.used && !guest), ("screen.json", u.screen && !guest)] {
            if wrote {
                self.twin_wrote(name);
            }
        }
        if done.contains(&false) {
            eprintln!("something could not be written to {}", os::util::data_dir().display());
        }
    }
    /// Was this changed here, and is not written yet?
    pub fn unsaved(&self, name: &str) -> bool {
        let u = &self.looks.unsaved;
        match name {
            "todos.json" => u.todos,
            "events.json" => u.own,
            "recent-apps.json" => u.used,
            "screen.json" => u.screen,
            _ => self.save_at.is_some(),
        }
    }
    fn save_in(&mut self, time: Duration) {
        let at = Instant::now() + time;
        self.looks.save = Some(self.looks.save.map_or(at, |s| s.min(at)));
    }
    /// Look again at something the settings name.
    pub fn look_again(&mut self) {
        let now = Some(Instant::now());
        (self.looks.calendars, self.looks.github, self.looks.limits) = (now, now, now);
    }
    pub fn next_look(&self) -> Option<Instant> {
        let l = &self.looks;
        [l.calendars, l.github, l.limits, l.lyrics, l.save, self.st.code.as_ref().map(|c| c.until)].into_iter().flatten().min()
    }
    /// What is due now.
    pub fn look_round(&mut self, now: Instant) -> u32 {
        let due = |t: &mut Option<Instant>| t.take_if(|t| *t <= now).is_some();
        let (cfg, mut what) = (&self.st.cfg, 0);
        if due(&mut self.looks.calendars) {
            if cfg.feeds.calendars.is_empty() {
                self.st.events.clear();
            } else {
                calendars(&self.post, cfg.feeds.calendars.clone());
                self.looks.calendars = Some(now + Duration::from_secs(30 * 60));
            }
        }
        if due(&mut self.looks.github) && !cfg.feeds.github.is_empty() {
            github(&self.post, &cfg.feeds.github);
            self.looks.github = Some(now + Duration::from_secs(60 * 60));
        }
        if due(&mut self.looks.limits) {
            limits(&self.post, &cfg.ai);
            let often = cfg.bar.order.contains(&Island::Ai);
            self.looks.limits = Some(now + Duration::from_secs(if often { 60 } else { 600 }));
        }
        if due(&mut self.looks.lyrics) {
            self.ask_lyrics();
        }
        if due(&mut self.looks.save) {
            self.save_day();
        }
        if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
            self.st.code = None;
            what |= topic::PILL;
        }
        what
    }

    // The words of songs.

    pub fn song(&mut self) {
        let song = self.st.track.as_ref().filter(|t| self.st.cfg.home.lyrics && !t.title.is_empty());
        let key = song.map(song_key);
        let found = key.as_ref().and_then(|k| self.looks.songs.get(k)).cloned();
        if key.is_none() || found.is_some() {
            self.looks.lyrics = None;
        } else if self.looks.wish != key {
            // Somebody may be going through a list.
            self.looks.lyrics = Some(Instant::now() + Duration::from_millis(900));
        }
        self.looks.wish = key;
        if self.st.lyrics != found {
            self.st.lyrics = found;
            self.touch(topic::MEDIA | topic::WORDS);
        }
    }
    fn ask_lyrics(&mut self) {
        let Some(t) = self.st.track.as_ref().filter(|t| self.looks.wish.as_ref() == Some(&song_key(t))) else { return };
        let (key, asks, duration) = (song_key(t), lyrics::asks(&t.title, &t.artist, t.duration), t.duration);
        if self.looks.songs.len() > 200 {
            self.looks.songs.clear();
        }
        if asks.is_empty() {
            self.looks.songs.insert(key, Default::default());
            return self.song();
        }
        words(&self.post, key, asks, duration);
    }
    pub fn sung(&mut self, key: String, found: Option<lyrics::Words>) {
        match found {
            Some(w) => drop(self.looks.songs.insert(key, w)),
            // No network yet, most likely.
            None => self.looks.lyrics = Some(Instant::now() + Duration::from_secs(60)),
        }
        self.song();
    }

    // What was used.

    /// The app in front is another one, or some time has passed. Nothing counts while nobody is there.
    pub fn count_time(&mut self, front: Option<String>) {
        let now = os::util::now();
        let secs = now - std::mem::replace(&mut self.looks.front.1, now);
        if (1..=300).contains(&secs) && !self.looks.front.0.is_empty() && !self.away {
            let (day, id) = (self.st.today(), self.looks.front.0.clone());
            self.st.screen.add(day, &id, secs);
            self.looks.unsaved.screen = true;
            self.save_in(Duration::from_secs(60));
            self.touch(topic::SCREEN);
        }
        if let Some(f) = front {
            if self.looks.front.0 != f {
                self.was_used(&f);
                self.looks.front.0 = f;
            }
        }
    }
    pub fn was_used(&mut self, id: &str) {
        if self.st.cfg.search.recent_apps && self.st.used.add(id) {
            self.looks.unsaved.used = true;
            self.save_in(Duration::from_secs(30));
        }
    }

    // Words of our own.

    pub fn say(&mut self, title: &str, body: &str) {
        let note = Note {
            id: 0,
            app: smooth_core::NAME.into(),
            aumid: String::new(),
            title: title.into(),
            body: body.into(),
            at: os::util::now(),
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        };
        self.tell(note, Instant::now());
        self.touch(topic::PILL | topic::NOTES);
    }
    /// A login code in a message can be copied with a click. True if there was one.
    pub fn code_in(&mut self, n: &Note) -> bool {
        let Some(digits) = smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)).filter(|_| self.st.cfg.alerts.codes) else { return false };
        let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
        let gone = self.st.stash.push(StashKind::Code { code: digits.clone(), from: from.clone() }, os::util::now(), None);
        self.stash_changed(gone);
        self.st.code = Some(Code { digits, from, copied: false, until: Instant::now() + CODE });
        self.touch(topic::PILL);
        true
    }
    pub fn copy(&mut self, t: &str) -> bool {
        self.board.as_ref().is_some_and(|b| b.put(Clip::Text(t.into())))
    }

    // Start.

    fn arrange_in(&mut self, all: bool, f: impl FnOnce(&mut StartPins)) {
        let mut pins = self.st.tiles_of(all);
        if all && pins.0.is_empty() {
            // The apps are being read. What is not known must not be kept as if it were all.
            return;
        }
        f(&mut pins);
        self.set(|c| {
            if all {
                c.bar.all_folders = pins.only_folders();
            } else {
                c.bar.start_pins = Some(pins);
            }
        });
        if self.st.start_folder.is_some() && self.st.start_folder().is_none() {
            // It has been taken apart.
            self.st.start_folder = None;
        }
        self.touch(topic::SEARCH | topic::VIEW);
        self.arrange(Instant::now());
    }
    pub fn leave_field(&mut self) {
        let Some(f) = self.st.field.take() else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => {
                self.set(|c| c.look.font = t);
                self.gfx.shared.set_family(&self.st.cfg.look.font);
                self.touch(topic::ALL);
            }
            Field::FolderName => match self.st.naming_folder.take() {
                Some(Naming::Start(id)) => self.arrange_in(id >= AMONG_ALL, |p| p.rename(id, &t)),
                Some(Naming::Desk(n)) => self.name_card(n, &t),
                None => {}
            },
            Field::Device => {
                let Some(key) = self.st.naming.take() else { return };
                let own = self.st.devices.iter().any(|d| d.key == key && d.name == t);
                self.set(|c| {
                    // Without a name it gets its own back.
                    if t.is_empty() || own {
                        c.bar.device_names.remove(&key);
                    } else {
                        c.bar.device_names.insert(key, t);
                    }
                });
            }
            Field::Github => {
                // An address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name);
                self.look_again();
            }
            _ => {}
        }
    }
    /// Somebody wants to type there. What a field held before takes effect.
    pub fn into_field(&mut self, f: Field) {
        if self.st.field == Some(f) {
            return;
        }
        self.leave_field();
        let has = match f {
            Field::Name => Some(self.st.cfg.general.name.clone()),
            Field::Font => Some(self.st.cfg.look.font.clone()),
            Field::Github => Some(self.st.cfg.feeds.github.clone()),
            _ => None,
        };
        if let Some(t) = has {
            self.st.drafts.insert(f, TextBox::new(&t));
        }
        self.st.field = Some(f);
        self.touch(topic::VIEW | topic::EDIT);
    }

    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.touch(topic::TIMER | topic::PILL | topic::CLOCK);
    }
    pub fn timer_over(&mut self, focus: bool) {
        self.say(if focus { tr("Focus is over") } else { tr("Time is up") }, "");
        os::audio::ding();
    }

    /// Enter in a field, or the button next to it. `false` if somebody else knows about it.
    pub fn submit(&mut self, f: Field) -> bool {
        let text = self.st.draft(f).trim().to_string();
        match f {
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return true };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.looks.unsaved.todos = true;
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.looks.unsaved.own = true;
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                self.st.drafts.insert(f, TextBox::default());
                self.save_in(Duration::from_millis(500));
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    self.st.drafts.insert(f, TextBox::default());
                    self.st.field = None;
                    self.timer(s, false);
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    self.st.drafts.insert(f, TextBox::default());
                    self.st.field = None;
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                    self.look_again();
                }
            }
            Field::Limits => {
                let from = text.trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || Path::new(&from).is_file() {
                    self.st.drafts.insert(f, TextBox::default());
                    self.st.field = None;
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                    self.look_again();
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github | Field::Device | Field::FolderName => self.leave_field(),
            _ => return false,
        }
        self.touch(topic::LISTS | topic::AGENDA | topic::EDIT | topic::VIEW);
        self.arrange(Instant::now());
        true
    }

    /// What this file knows about. `None` if it is something else; else whether what is open is to close.
    pub fn day_act(&mut self, a: &Act) -> Option<bool> {
        match a {
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(*i) {
                    t.done ^= true;
                }
                self.looks.unsaved.todos = true;
                self.save_in(Duration::from_millis(500));
            }
            Act::TodoDelete(i) => {
                if *i < self.st.todos.len() {
                    self.st.todos.remove(*i);
                }
                self.looks.unsaved.todos = true;
                self.save_in(Duration::from_millis(500));
            }
            Act::EventDelete(i) => {
                if *i < self.st.own.len() {
                    self.st.own.remove(*i);
                }
                self.looks.unsaved.own = true;
                self.save_in(Duration::from_millis(500));
            }
            Act::Timer(s) => self.timer(*s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                    }
                }
            }
            Act::Copy(t) => {
                if self.copy(t) {
                    let gone = self.st.stash.push(StashKind::Text(t.clone()), os::util::now(), None);
                    self.stash_changed(gone);
                    self.say(tr("Copied"), t);
                }
                return Some(true);
            }
            Act::TestNote => self.say(tr("Notification island"), tr("Notifications appear here")),
            Act::ScreenDay(d) => self.st.screen_day = (*d).clamp(-59, 0),
            Act::NameDevice(key) => {
                let now = self.st.devices.iter().find(|d| d.key == *key).map_or(String::new(), |d| self.st.device_name(d).to_string());
                self.leave_field();
                self.st.naming = Some(key.clone());
                self.st.drafts.insert(Field::Device, TextBox::new(&now));
                self.st.field = Some(Field::Device);
            }
            Act::StartPin(id, on) => self.arrange_in(false, |p| p.set_pin(id, *on)),
            Act::StartTile(Tile::App(id)) | Act::AllTile(Tile::App(id)) => {
                self.was_used(id);
                os::apps::launch(id);
                return Some(true);
            }
            Act::StartTile(Tile::Folder(id)) | Act::AllTile(Tile::Folder(id)) => self.show_folder(Some(*id)),
            Act::StartBack => self.show_folder(None),
            Act::EditFolder(id) => {
                self.show_folder(Some(*id));
                if let Some(name) = self.st.start_folder().map(|f| f.name.clone()) {
                    self.st.naming_folder = Some(Naming::Start(*id));
                    let mut t = TextBox::new(&name);
                    t.select_all();
                    self.st.drafts.insert(Field::FolderName, t);
                    self.st.field = Some(Field::FolderName);
                }
            }
            Act::Ungroup(id) => self.arrange_in(*id >= AMONG_ALL, |p| p.ungroup(*id)),
            Act::AllGroup(app, with) => self.arrange_in(true, |p| {
                p.group(&Tile::App(app.clone()), with, tr("New folder"));
            }),
            Act::Group(app, with) => self.arrange_in(false, |p| {
                p.set_pin(app, true);
                p.group(&Tile::App(app.clone()), with, tr("New folder"));
            }),
            Act::MoveOut(id, app) => self.arrange_in(*id >= AMONG_ALL, |p| {
                p.move_out(*id, app);
            }),
            Act::Wallpaper(p) => {
                let (p, post) = (p.clone(), self.post.clone());
                std::thread::spawn(move || {
                    if os::wallpaper::set(&p) {
                        post(Msg::WallpaperChanged);
                    }
                });
            }
            Act::ColorPicker => {
                let post = self.post.clone();
                std::thread::spawn(move || {
                    // Not with a panel of ours in front of what is to be picked.
                    std::thread::sleep(Duration::from_millis(350));
                    if let Some(c) = os::util::pick_colour() {
                        post(Msg::Picked(c));
                    }
                });
                return Some(true);
            }
            Act::Autostart(on) => {
                if let Err(e) = crate::kde::set_autostart(*on) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.autostart = crate::kde::autostart();
            }
            Act::Claude(c) => {
                let done = match c {
                    Claude::Code => crate::claude::setup(),
                    Claude::Off => crate::claude::undo(),
                    Claude::App => Ok(()),
                };
                match done {
                    Ok(()) => self.set(|s| s.ai.claude = *c != Claude::Off),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::claude::ready();
                self.looks.limits = Some(Instant::now());
            }
            Act::Agent(id) => {
                let link = os::agents::root().and_then(|r| os::agents::link(&r, id));
                link.into_iter().for_each(|l| os::apps::open(&l));
                return Some(true);
            }
            Act::Admin(id) => {
                os::apps::admin(id);
                return Some(true);
            }
            Act::RestartExplorer => {
                os::services::again("plasma-plasmashell.service");
                return Some(true);
            }
            Act::FolderToDesk(id) => {
                let folder = self.st.tiles_of(*id >= AMONG_ALL).folder(*id).cloned();
                if let Some(f) = folder {
                    self.desk_do(crate::desk::Do::NewFolder(f.name, f.apps), Instant::now());
                }
                return Some(true);
            }
            // Plasma has no live captions, and this copy is built on this computer.
            Act::Captions => self.say(tr("Live captions"), tr("Not available")),
            Act::LookForUpdate | Act::Update => self.say(smooth_core::NAME, tr("This is the newest version")),
            _ => return None,
        }
        Some(false)
    }
    /// The agents of T3 Code have moved on. What matters most is told, unless the user is looking there anyway.
    pub fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = smooth_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        if !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app) || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    pub fn show_folder(&mut self, id: Option<u32>) {
        self.leave_field();
        self.st.start_folder = id;
        self.st.field = Some(Field::Search);
        self.scrolled_to(0.0);
    }
}

/// Look what the agents of T3 Code do, as soon as something was written there. Without it there is no hurry.
pub fn watch_agents(post: &Post) {
    let post = post.clone();
    std::thread::spawn(move || {
        let mut had = None;
        loop {
            let now = os::agents::root().and_then(|r| Some((os::agents::stamp(&r)?, r)));
            if now.as_ref().map(|n| n.0) != had {
                had = now.as_ref().map(|n| n.0);
                let rows = now.as_ref().and_then(|n| os::agents::read(&n.1));
                post(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r, smooth_core::agents::Maker::T3))));
            }
            std::thread::sleep(Duration::from_secs(if now.is_some() { 2 } else { 60 }));
        }
    });
}
