//! What is on the bar, what is open, and what happens when something is clicked. The window it is all in is `window`.
use crate::parts::{notes, overlay};
use crate::state::*;
use crate::ui::{Ctx, Out, Spot};
use crate::views::{self, topic};
use crate::windows::Order;
use crate::{layout, render, search};
use smooth_compose::glass::{self, Backdrop, Layer, Shadow};
use smooth_compose::painter::{Painter, Pixmap, CLEAR};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::color::{accent, Color, Palette};
use smooth_core::config::{Config, Island, Theme};
use smooth_core::edit::{Move, TextBox};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Motion};
use smooth_platform as os;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The wallpaper behind the glass is this much smaller than the screen. Blurred, nobody can tell.
const SMALLER: u32 = 8;
/// Room for the shadow above the highest glass.
const ABOVE: f32 = 40.0;

/// What other threads have found out.
pub enum Msg {
    Slow(Option<os::power::Battery>, Vec<os::power::Screen>, Option<os::power::Mode>),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Apps(Vec<os::apps::App>, Vec<String>),
    Icon(String, Option<os::image::Pixels>),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Notes(os::notify::Event),
    Weather(Option<Weather>),
    Towns(Vec<Town>),
    Tray(os::tray::Event),
    Launcher,
}
/// How far one step of the wheel scrolls.
const NOTCH: f32 = 92.0;

fn weather(post: &Post, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max,sunrise,sunset&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let post = post.clone();
    std::thread::spawn(move || post(Msg::Weather(os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
fn towns(post: &Post, name: &str) {
    let lang = smooth_core::i18n::language_code().split('-').next().unwrap_or("en");
    let (post, names) = (post.clone(), feeds::town_names(name));
    std::thread::spawn(move || {
        let ask = |name: &String| {
            let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=50&language={lang}&name={}", smooth_core::search::encode(name));
            Some(feeds::towns(&os::web::get(&url).ok()?, name)).filter(|t| !t.is_empty())
        };
        post(Msg::Towns(names.iter().find_map(ask).unwrap_or_default()));
    });
}
pub type Post = Arc<dyn Fn(Msg) + Send + Sync>;

/// Something that comes in a straight line, from nothing to all of it.
#[derive(Clone, Copy)]
struct Fade {
    start: Instant,
    time: Duration,
}
impl Fade {
    fn at(&self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(self.start).as_secs_f32();
        if self.time.is_zero() {
            1.0
        } else {
            (gone / self.time.as_secs_f32()).min(1.0)
        }
    }
}

/// What lies on a piece of glass, painted only when it changes.
struct Page {
    px: Pixmap,
    out: Out,
    size: (f32, f32),
}
/// A piece of glass: an island, or the panel it has become. The one without an island floats.
struct Piece {
    island: Option<Island>,
    what: What,
    /// Left, top, width, height and how round.
    place: [Animated; 5],
    page: Page,
    was: Option<Page>,
    come: Fade,
    dirty: bool,
}
impl Piece {
    fn rect(&self, now: Instant) -> Rect {
        let [x, y, w, h, _] = self.place.map(|a| a.value(now));
        rect(x, y, w.max(1.0), h.max(1.0))
    }
    /// Where its page is: in its middle, and at its lower end.
    fn on(&self, now: Instant, size: (f32, f32)) -> (f32, f32) {
        let r = self.rect(now);
        (r.cx() - size.0 / 2.0, r.bottom() - size.1)
    }
    fn moves(&self, now: Instant) -> bool {
        self.place.iter().any(|a| !a.settled(now)) || self.come.at(now) < 1.0
    }
}

pub struct App {
    pub st: State,
    pub gfx: Rc<Gfx>,
    pub scale: f32,
    /// The screen, in units of the interface.
    pub screen: (f32, f32),
    /// How high the window is; it stands on the lower edge of the screen.
    pub height: f32,
    motion: Motion,
    shadow: Shadow,
    wall: Option<Rc<Bitmap>>,
    behind: Option<Pixmap>,
    pieces: Vec<Piece>,
    open: Option<What>,
    /// What a panel that floats belongs to.
    from: Rect,
    pointer: Option<(f32, f32)>,
    hover: Option<(usize, Rect, f32)>,
    grab: Option<(Slide, Rect)>,
    sampler: os::stats::Sampler,
    ticks: u32,
    sound: Sender<os::audio::Cmd>,
    net: Sender<os::net::Cmd>,
    media: Sender<os::media::Cmd>,
    notes: Option<Sender<os::notify::Cmd>>,
    /// When to ask for the weather, and for the towns with the name that is being typed.
    weather_at: Option<Instant>,
    towns_at: Option<Instant>,
    /// How far the list in the panel has scrolled, and parts of a step of the wheel not used yet.
    scroll: f32,
    turned: f32,
    /// What windows are to do; `window` takes them from here.
    pub orders: Vec<Order>,
    post: Post,
    asked: HashSet<String>,
    px: RefCell<Pixmap>,
    /// Where everything was in the last picture. Empty if more than places has changed since.
    last: Vec<(Rect, f32)>,
    /// What of the picture is different from the last one, in pixels: left, top, width, height.
    pub changed: (i32, i32, i32, i32),
    pub quit: bool,
    pub trial: bool,
}

/// The page of the system settings of Plasma that is there for one of Windows. For what it has none for, all of them.
fn page(address: &str) -> &'static str {
    const PAGES: [(&str, &str); 21] = [
        ("bluetooth", "kcm_bluetooth"),
        ("network", "kcm_networkmanagement"),
        ("sound", "kcm_pulseaudio"),
        ("volume", "kcm_pulseaudio"),
        ("notifications", "kcm_notifications"),
        ("power", "kcm_powerdevilprofilesconfig"),
        ("battery", "kcm_powerdevilprofilesconfig"),
        ("display", "kcm_kscreen"),
        ("nightlight", "kcm_nightlight"),
        ("personal", "kcm_lookandfeel"),
        ("startupapps", "kcm_autostart"),
        ("defaultapps", "kcm_componentchooser"),
        ("mousetouchpad", "kcm_touchpad"),
        ("keyboard", "kcm_keyboard"),
        ("easeofaccess", "kcm_access"),
        ("regionlanguage", "kcm_regionandlang"),
        ("dateandtime", "kcm_clock"),
        ("yourinfo", "kcm_users"),
        ("otherusers", "kcm_users"),
        ("about", "kcm_about-distro"),
        ("storagesense", "kcm_disks"),
    ];
    PAGES.iter().find(|p| address.contains(p.0)).map_or("", |p| p.1)
}
fn config_file() -> std::path::PathBuf {
    os::util::data_dir().join("config.toml")
}

impl App {
    pub fn new(post: Post, trial: bool, in_place: bool) -> os::Result<App> {
        let gfx = Gfx::new()?;
        let cfg = Config::load(&config_file());
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, os::util::system_look());
        st.user = std::env::var("USER").unwrap_or_default();
        st.taskbar_pins = vec![];
        let (a, b, c) = (post.clone(), post.clone(), post.clone());
        let sound = os::audio::start(Arc::new(move |s| a(Msg::Sound(s))));
        let net = os::net::start(Arc::new(move |n| b(Msg::Net(n))), Arc::new(|()| {}));
        let (d, e, f) = (post.clone(), post.clone(), post.clone());
        let media = os::media::start(Arc::new(move |t| d(Msg::Track(t))), Arc::new(move |p| e(Msg::Players(p))));
        let g = post.clone();
        os::tray::start(Arc::new(move |t| g(Msg::Tray(t))));
        if in_place {
            let h = post.clone();
            os::keys::start(Arc::new(move |()| h(Msg::Launcher)));
        }
        let notes = st.cfg.reads_notifications().then(|| os::notify::start(Arc::new(move |n| f(Msg::Notes(n)))));
        std::thread::spawn(move || c(Msg::Apps(os::apps::list(), os::apps::pinned())));
        let slow = post.clone();
        std::thread::spawn(move || loop {
            slow(Msg::Slow(os::power::battery(), os::power::screens(), os::power::mode()));
            std::thread::sleep(Duration::from_secs(10));
        });
        let mut app = App {
            motion: Motion { reduced: !st.look.animations, ..Default::default() },
            shadow: Shadow::new(1.0, 1.0),
            scale: 1.0,
            screen: (1920.0, 1080.0),
            height: 0.0,
            wall: None,
            behind: None,
            pieces: vec![],
            open: None,
            from: rect(0.0, 0.0, 0.0, 0.0),
            pointer: None,
            hover: None,
            grab: None,
            sampler: Default::default(),
            ticks: 0,
            asked: Default::default(),
            px: RefCell::new(Pixmap::new(1, 1).ok_or_else(|| os::Error::other("size"))?),
            last: vec![],
            changed: (0, 0, 0, 0),
            quit: false,
            st,
            gfx,
            sound,
            net,
            media,
            notes,
            weather_at: Some(Instant::now()),
            towns_at: None,
            scroll: 0.0,
            turned: 0.0,
            orders: vec![],
            post,
            trial,
        };
        app.height = app.rest();
        app.numbers();
        Ok(app)
    }
    /// How high the window is with nothing open.
    pub fn rest(&self) -> f32 {
        layout::STRIP + ABOVE
    }
    fn ctx(&self) -> Ctx {
        Ctx { apps: 10, monitor: 0, w: self.screen.0, h: self.screen.1 }
    }
    /// Another screen or another scale: everything is painted anew.
    pub fn set_screen(&mut self, screen: (f32, f32), scale: f32) {
        if self.wall.is_some() && (self.screen, self.scale) == (screen, scale) {
            return;
        }
        (self.screen, self.scale) = (screen, scale);
        self.look();
        self.pieces.clear();
        self.arrange(Instant::now());
    }
    /// The wallpaper, and the colours that follow from it.
    fn look(&mut self) {
        let (w, h) = ((self.screen.0 as u32 / SMALLER).max(1), (self.screen.1 as u32 / SMALLER).max(1));
        let mut p = os::wallpaper::pixels(&os::wallpaper::current(), w, h);
        if let Some(own) = accent(&os::wallpaper::pixels(&os::wallpaper::current(), 320, 180).rgba()) {
            self.st.accent = own;
        }
        p.blur(9);
        p.saturate(1.35);
        self.wall = Some(Bitmap::new(p.w, p.h, p.bgra));
        self.st.wallpaper = self.wall.clone();
        self.colours();
    }
    fn colours(&mut self) {
        let st = &mut self.st;
        let dark = match st.cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => st.look.dark,
        };
        let own = Color::parse(st.cfg.look.accent.as_str()).unwrap_or(st.accent);
        st.pal = Palette::new(dark, own, st.cfg.look.tint);
        let strength = if st.cfg.look.shadow { st.cfg.look.shadow_strength } else { 0.0 };
        self.shadow = Shadow::new(self.scale, strength);
        self.behind = None;
        self.touch(topic::ALL);
    }

    /// Something of this kind has changed.
    fn touch(&mut self, topics: u32) {
        for p in &mut self.pieces {
            p.dirty |= views::topics(&p.what) & topics != 0;
        }
    }
    fn page(&self, what: &What, size: (f32, f32)) -> Page {
        let k = self.scale;
        let px = RefCell::new(Pixmap::new((size.0 * k).ceil().max(1.0) as u32, (size.1 * k).ceil().max(1.0) as u32).expect("it has a size"));
        let mut p = Painter::new(&px, &self.gfx.shared, k);
        let out = render::view_at(&mut p, &self.st, self.ctx(), what, rect(0.0, 0.0, size.0, size.1), Some(self.scroll));
        Page { px: px.into_inner(), out, size }
    }
    /// Everything goes where it belongs now.
    pub fn arrange(&mut self, now: Instant) {
        self.last.clear();
        let mut ctx = self.ctx();
        let sh = &self.gfx.shared;
        let grown = self.open.as_ref().and_then(|w| Some((overlay::grows_from(&self.st, w)?, views::size(&self.st, sh, ctx, w))));
        let mut want: Vec<(Option<Island>, What, Rect)> = vec![];
        for (i, r) in layout::islands(&self.st, sh, &mut ctx, grown) {
            let what = match (&self.open, grown) {
                (Some(w), Some((g, _))) if g == i => w.clone(),
                _ => What::Island(i),
            };
            want.push((Some(i), what, r));
        }
        if let (Some(w), None) = (&self.open, grown) {
            let size = views::size(&self.st, sh, ctx, w);
            let r = match w {
                What::Settings(_) => layout::middle(ctx, size),
                What::Menu(_) => layout::at(&self.st, ctx, self.from.x, self.from.y, size),
                w if overlay::floats(&self.st, w) => layout::popover(&self.st, ctx, self.from, size),
                _ => layout::above(&self.st, ctx, self.from, size, 10.0),
            };
            want.push((None, w.clone(), r));
        }
        let (panel, island) = (self.motion.panel(), self.motion.island());
        let mut old = std::mem::take(&mut self.pieces);
        for (i, what, r) in want {
            let round = views::radius(&what, r.h);
            let goal = [r.x, r.y, r.w, r.h, round];
            let found = old.iter().position(|p| p.island == i).map(|n| old.swap_remove(n));
            let mut p = match found {
                Some(mut p) => {
                    let other = p.what != what;
                    if other || p.dirty || p.page.size != (r.w, r.h) {
                        let page = self.page(&what, (r.w, r.h));
                        let before = std::mem::replace(&mut p.page, page);
                        if other {
                            p.was = Some(before);
                            p.come = Fade { start: now, time: self.motion.content_in() };
                        }
                    }
                    let spring = if other || matches!(what, What::Island(_)) && p.place[3].target() != r.h { panel } else { island };
                    p.place.iter_mut().zip(goal).filter(|(a, g)| a.target() != *g).for_each(|(a, g)| {
                        a.go(now, g, spring);
                    });
                    p
                }
                None => {
                    let mut place = goal.map(Animated::new);
                    if i.is_none() {
                        // Out of what was clicked.
                        let f = self.from;
                        place = [f.x, f.y, f.w, f.h, f.h / 2.0].map(Animated::new);
                        place.iter_mut().zip(goal).for_each(|(a, g)| {
                            a.go(now, g, panel);
                        });
                    }
                    Piece { island: i, what: what.clone(), place, page: self.page(&what, (r.w, r.h)), was: None, come: Fade { start: now, time: self.motion.content_in() }, dirty: false }
                }
            };
            (p.what, p.dirty) = (what, false);
            self.pieces.push(p);
        }
        self.fetch();
        self.point();
    }
    /// How high the window has to be for all of it.
    pub fn needs(&self, now: Instant) -> f32 {
        let top = self.pieces.iter().map(|p| p.place[1].target().min(if p.moves(now) { p.place[1].value(now) } else { f32::MAX })).fold(self.screen.1, f32::min);
        (self.screen.1 - top + ABOVE).ceil().clamp(self.rest(), self.screen.1)
    }
    pub fn moves(&self, now: Instant) -> bool {
        self.pieces.iter().any(|p| p.moves(now))
    }
    /// What takes clicks; the rest belongs to the windows below. In units of the window.
    pub fn glass(&self, now: Instant) -> Vec<Rect> {
        let up = self.screen.1 - self.height;
        self.pieces.iter().map(|p| p.rect(now).offset(0.0, -up)).collect()
    }

    /// Icons that a view would have liked to paint. Reading them takes a moment.
    fn fetch(&mut self) {
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().filter(|k| self.asked.insert(k.clone())).collect();
        if !wanted.is_empty() {
            let post = self.post.clone();
            std::thread::spawn(move || wanted.into_iter().for_each(|k| post(Msg::Icon(k.clone(), crate::icons::load(&k, None)))));
        }
    }
    fn numbers(&mut self) {
        let ask = os::stats::Ask { disks: self.ticks.is_multiple_of(10) || self.st.stats.disks.is_empty(), ..Default::default() };
        let mut s = self.sampler.sample(&ask);
        let st = &mut self.st;
        if !ask.disks {
            s.disks = std::mem::take(&mut st.stats.disks);
        }
        st.cpu.push_back(s.cpu);
        st.traffic.push_back((s.down as f32, s.up as f32));
        while st.cpu.len() > 60 {
            st.cpu.pop_front();
        }
        while st.traffic.len() > 60 {
            st.traffic.pop_front();
        }
        st.stats = s;
    }
    /// Once a second.
    pub fn tick(&mut self, now: Instant) {
        let before = self.st.now;
        self.st.now = os::util::local_now();
        let mut what = self.moments(now);
        if self.st.now == before {
            // Only because something was over between two seconds.
            if what != 0 {
                self.touch(what);
                self.arrange(now);
            }
            return;
        }
        self.ticks += 1;
        if self.st.track.as_ref().is_some_and(|t| t.playing) {
            what |= topic::MEDIA;
        }
        if self.st.now / 60 != before / 60 {
            what |= topic::CLOCK | topic::AGENDA;
        }
        // The first two looks lie close together: the load is the difference between them.
        if self.ticks.is_multiple_of(2) || self.ticks < 4 {
            self.numbers();
            what |= topic::STATS;
        }
        if let Some(t) = &self.st.timer {
            what |= topic::TIMER | topic::PILL;
            if t.left().is_zero() {
                self.st.timer = None;
            }
        }
        if what != 0 {
            self.touch(what);
            self.arrange(now);
        }
    }
    /// What is only there for a while, and what is to be asked for now.
    fn moments(&mut self, now: Instant) -> u32 {
        let st = &mut self.st;
        let mut what = 0;
        if st.volume_until.is_some_and(|t| t <= now) {
            st.volume_until = None;
            what |= topic::SOUND | topic::PILL;
        }
        if st.music_paused.is_some_and(|t| t.elapsed() >= State::MUSIC_STAYS) {
            what |= topic::MEDIA;
        }
        if st.toast.as_ref().is_some_and(|t| t.until <= now) {
            self.note_over(now);
            what |= topic::NOTES | topic::PILL;
        }
        if self.weather_at.is_some_and(|t| t <= now) {
            self.weather_at = self.st.cfg.weather.town.as_ref().map(|t| {
                weather(&self.post, t);
                now + Duration::from_secs(30 * 60)
            });
        }
        if self.towns_at.is_some_and(|t| t <= now) {
            self.towns_at = None;
            let q = self.st.draft(Field::Town).trim().to_string();
            if q.chars().count() > 1 {
                towns(&self.post, &q);
            }
        }
        what
    }
    /// How long until `tick` has something to do, if that is before the next second.
    pub fn next(&self, now: Instant) -> Option<Duration> {
        let all = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.towns_at];
        all.into_iter().flatten().map(|t| t.saturating_duration_since(now) + Duration::from_millis(5)).min()
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Say it now, or when it is its turn.
    fn tell(&mut self, note: os::notify::Note, now: Instant) {
        let time = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        let t = Toast { note, until: now + time, to: To::Sender };
        if self.st.toast.is_none() {
            return self.begin(t, time, now);
        }
        self.st.line.add(t, time);
        // Whoever speaks now makes room soon.
        if let Some(t) = self.st.toast.as_mut().filter(|_| !self.st.note_held) {
            t.until = t.until.min(now + notes::SHORT);
        }
    }
    fn begin(&mut self, mut t: Toast, time: Duration, now: Instant) {
        let time = time + if self.st.cfg.alerts.full { notes::reading(&t.note.body) } else { Duration::ZERO };
        t.until = now + time;
        self.st.toast = Some(t);
        self.st.said_more = views::bar::said_more(&self.st, &self.gfx.shared);
        (self.st.note_held, self.st.note_time, self.st.note_step) = (false, time, notes::Step::Said);
    }
    /// It has been said. Then it is the turn of the next one.
    fn note_over(&mut self, now: Instant) {
        (self.st.toast, self.st.note_held, self.st.said_more) = (None, false, 0.0);
        if let Some((t, time)) = self.st.line.next() {
            self.begin(t, time, now);
        }
    }
    /// It does not leave while the pointer is on it.
    fn note_hold(&mut self, on: bool, now: Instant) {
        if std::mem::replace(&mut self.st.note_held, on) == on {
            return;
        }
        let time = self.st.note_time;
        if let Some(t) = &mut self.st.toast {
            t.until = now + if on { Duration::from_secs(600) } else { time.min(notes::SHORT) };
        }
    }
    fn dismiss(&mut self, id: u32, now: Instant) {
        if let Some(to) = self.notes.as_ref().filter(|_| id != 0) {
            let _ = to.send(os::notify::Cmd::Remove(id));
        }
        self.st.notes.retain(|n| n.id != id);
        self.st.line.forget(id);
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.note_over(now);
        }
    }
    pub fn hear(&mut self, m: Msg, now: Instant) {
        let st = &mut self.st;
        let what = match m {
            Msg::Slow(battery, screens, mode) => {
                if (st.battery, &st.screens, st.mode) == (battery, &screens, mode) {
                    return;
                }
                (st.battery, st.mode) = (battery, mode);
                if self.grab.is_none() {
                    st.screens = screens;
                }
                topic::POWER
            }
            Msg::Sound(s) => {
                // What the hand does goes before what comes back late.
                let volume = matches!(self.grab, Some((Slide::Volume, _))).then_some(st.sound.volume);
                st.sound = s;
                st.sound.volume = volume.unwrap_or(st.sound.volume);
                topic::SOUND
            }
            Msg::Net(n) => {
                st.net = n;
                topic::NET
            }
            Msg::Apps(all, pins) => {
                st.names = all.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
                st.apps = all;
                st.taskbar_pins = pins;
                let pins = st.pins().to_vec();
                smooth_core::tasks::pins_first(&mut st.order, &pins);
                self.tasks();
                topic::APPS
            }
            Msg::Track(t) => {
                match t.as_ref().and_then(|t| t.cover.clone()) {
                    Some(p) if st.cover.as_ref().is_some_and(|c| Arc::ptr_eq(&c.0, &p)) => {}
                    Some(p) => {
                        let tint = accent(&p.rgba());
                        st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                    }
                    None => st.cover = None,
                }
                let was = std::mem::replace(&mut st.track, t).is_some_and(|t| t.playing);
                if st.track.as_ref().is_some_and(|t| t.playing) {
                    st.music_paused = None;
                } else if was {
                    st.music_paused = Some(now);
                }
                topic::MEDIA | topic::PILL
            }
            Msg::Players(p) => {
                st.players = p;
                topic::PLAYERS
            }
            Msg::Notes(os::notify::Event::Denied) => {
                st.notes_denied = true;
                topic::NOTES
            }
            Msg::Notes(os::notify::Event::All(all, new)) => {
                st.notes_denied = false;
                // One that was closed elsewhere has nothing more to say here either.
                if st.toast.as_ref().is_some_and(|t| t.note.id != 0 && !all.iter().any(|n| n.id == t.note.id)) {
                    st.toast.iter_mut().for_each(|t| t.until = now);
                }
                let fresh: Vec<_> = all.iter().filter(|n| new.contains(&n.id) && !st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                // Pictures go by the name of their file, and that is used again.
                for f in fresh.iter().filter_map(|n| n.face.as_ref()) {
                    let k = format!("{}{}", crate::icons::FACE, f.path);
                    st.icons.borrow_mut().remove(&k);
                    self.asked.remove(&k);
                }
                st.notes = all;
                if st.cfg.alerts.in_pill && !self.quiet() {
                    fresh.into_iter().rev().for_each(|n| self.tell(n, now));
                }
                topic::NOTES | topic::PILL
            }
            Msg::Weather(w) => {
                if w.is_none() {
                    // No connection yet, most likely.
                    self.weather_at = Some(now + Duration::from_secs(60));
                    return;
                }
                st.weather = w;
                topic::WEATHER | topic::CLOCK
            }
            Msg::Launcher => {
                let to = (self.open != Some(What::Start)).then_some(What::Start);
                let from = self.pieces.iter().find(|p| p.island == Some(Island::Pill)).map_or(self.from, |p| p.rect(now));
                return self.show(to, from, now);
            }
            Msg::Tray(os::tray::Event::Icons(all)) => {
                let mut icons = st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in all.iter().enumerate() {
                    icons.insert(format!("tray:{i}"), t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone())));
                }
                drop(icons);
                st.tray = all;
                topic::ALL
            }
            Msg::Tray(_) => return,
            Msg::Towns(v) => {
                st.towns = v;
                topic::VIEW | topic::EDIT
            }
            Msg::Icon(k, p) => {
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                topic::ICONS
            }
        };
        self.touch(what);
        self.arrange(now);
    }

    /// The windows of other programs, the last used first.
    pub fn windows(&mut self, list: Vec<os::wins::Win>, active: isize, attention: Vec<isize>, now: Instant) {
        let st = &mut self.st;
        let same = st.active == active && st.wins == list && st.attention.len() == attention.len() && attention.iter().all(|h| st.attention.contains(h));
        if same {
            return;
        }
        st.owner.clear();
        for w in &list {
            let id = match os::apps::owner(&w.aumid) {
                Some((id, name)) => {
                    st.names.entry(id.clone()).or_insert(name);
                    id
                }
                None => {
                    st.names.entry(w.aumid.clone()).or_insert_with(|| if w.aumid.is_empty() { w.title.clone() } else { w.aumid.clone() });
                    w.aumid.clone()
                }
            };
            st.owner.insert(w.hwnd, id);
        }
        (st.wins, st.active, st.attention) = (list, active, attention.into_iter().collect());
        self.tasks();
        if matches!(&self.open, Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            return self.show(None, self.from, now);
        }
        self.touch(topic::APPS);
        self.arrange(now);
    }
    /// The buttons of the bar: what is pinned, and what has windows.
    fn tasks(&mut self) {
        let st = &mut self.st;
        let pins = st.pins().to_vec();
        let pairs: Vec<(isize, String)> = st.wins.iter().filter_map(|w| Some((w.hwnd, st.owner.get(&w.hwnd)?.clone()))).collect();
        st.tasks = smooth_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
    }
    /// A click on an app: bring it forward, go through its windows, or put it away.
    fn app(&mut self, id: &str) {
        let w: Vec<(isize, bool)> = self.st.windows_on(id, 0).iter().map(|w| (w.hwnd, w.minimized)).collect();
        let in_use = w.iter().find(|w| w.0 == self.st.active && !w.1);
        match (w.first(), in_use) {
            (None, _) => os::apps::launch(id),
            (Some(_), Some(one)) if w.len() == 1 => self.orders.push(Order::Minimize(one.0)),
            // The one that was used the longest ago comes next, so clicking again goes through all of them.
            (Some(_), Some(_)) => self.orders.push(Order::Activate(w[w.len() - 1].0)),
            (Some(first), None) => self.orders.push(Order::Activate(first.0)),
        }
    }
    /// For trying it out: a click on an app, and how its windows are.
    pub fn click(&mut self, id: &str) {
        self.act(Act::App(id.into()), self.from, Instant::now());
    }
    pub fn windows_of(&self, id: &str) -> String {
        let one = |w: &&os::wins::Win| {
            if w.minimized {
                "minimised"
            } else if w.hwnd == self.st.active {
                "in use"
            } else {
                "behind"
            }
        };
        let all: Vec<&str> = self.st.windows_on(id, 0).iter().map(one).collect();
        format!("{id}: {}", if all.is_empty() { "no window".into() } else { all.join(", ") })
    }
    /// Paint what can be opened once, where nobody sees it: letters and pictures that were painted before are there at once.
    pub fn warm(&mut self) {
        for w in [What::Home, What::Day, What::Start, What::Quick(Quick::Main)] {
            let size = views::size(&self.st, &self.gfx.shared, self.ctx(), &w);
            self.page(&w, size);
        }
        self.fetch();
    }
    /// Everything, premultiplied RGBA, as large as the window.
    pub fn paint(&mut self, now: Instant) -> &mut Pixmap {
        let k = self.scale;
        let (w, h) = ((self.screen.0 * k).round().max(1.0) as u32, (self.height * k).round().max(1.0) as u32);
        let up = self.screen.1 - self.height;
        if (self.px.get_mut().width(), self.px.get_mut().height()) != (w, h) {
            self.px = RefCell::new(Pixmap::new(w, h).expect("it has a size"));
            self.last.clear();
        }
        if self.behind.is_none() {
            // Of the whole screen, once, so that nothing has to be done for it while the window grows.
            let px = RefCell::new(Pixmap::new(w, (self.screen.1 * k).round().max(1.0) as u32).expect("it has a size"));
            if let Some(b) = &self.wall {
                let p = Painter::new(&px, &self.gfx.shared, k);
                p.image(b, p.area(), 0.0, 1.0);
            }
            self.behind = Some(px.into_inner());
        }
        // Pieces that are coming change where they are, too.
        let there: Vec<(Rect, f32)> = self.pieces.iter().map(|p| (p.rect(now).offset(0.0, -up), p.come.at(now))).collect();
        let mut part: Option<Rect> = None;
        for (a, b) in self.last.iter().zip(&there).filter(|(a, b)| a != b) {
            for r in [a.0, b.0].into_iter().chain(part) {
                part = Some(part.map_or(r, |o| {
                    let (x, y) = (o.x.min(r.x), o.y.min(r.y));
                    rect(x, y, o.right().max(r.right()) - x, o.bottom().max(r.bottom()) - y)
                }));
            }
        }
        self.changed = match part.filter(|_| self.last.len() == there.len()) {
            Some(r) => {
                let r = r.inset(-ABOVE - 8.0, -ABOVE - 8.0).scale(k);
                let (x, y) = ((r.x as i32).max(0), (r.y as i32).max(0));
                (x, y, (r.right().ceil() as i32).min(w as i32) - x, (r.bottom().ceil() as i32).min(h as i32) - y)
            }
            None => (0, 0, w as i32, h as i32),
        };
        self.last = there;
        let behind = self.behind.as_ref().map_or(Backdrop::Solid, |b| Backdrop::Wallpaper(b, (up * k).round() as i32));
        let px = self.px.get_mut();
        px.fill(CLEAR);
        let places: Vec<(Rect, f32)> = self.pieces.iter().map(|p| (p.rect(now).offset(0.0, -up), p.place[4].value(now))).collect();
        for (r, _) in &places {
            self.shadow.paint(px, r.scale(k));
        }
        for (p, (r, q)) in self.pieces.iter().zip(&places) {
            let come = p.come.at(now);
            let corner = |s: (f32, f32)| {
                let (x, y) = p.on(now, s);
                ((x * k).round() as i32, ((y - up) * k).round() as i32)
            };
            let mut layers = vec![];
            // First what was there goes, then the new comes.
            if let Some(b) = p.was.as_ref().filter(|_| come < 0.4) {
                layers.push(Layer { px: &b.px, at: corner(b.size), opacity: 1.0 - come / 0.4 });
            }
            let show = if p.was.is_some() { ((come - 0.3) / 0.7).max(0.0) } else { come };
            layers.push(Layer { px: &p.page.px, at: corner(p.page.size), opacity: show });
            glass::body(px, r.scale(k), q * k, &behind, &self.st.pal, 0.0, &layers);
        }
        let p = Painter::new(&self.px, &self.gfx.shared, k);
        for (r, q) in &places {
            glass::rim(&p, *r, *q, &self.st.pal);
        }
        if let Some((n, r, q)) = self.hover.filter(|h| h.0 < self.pieces.len()) {
            let at = self.pieces[n].on(now, self.pieces[n].page.size);
            p.fill(r.offset(at.0, at.1 - up), q, self.st.pal.glow);
        }
        for p in &mut self.pieces {
            if p.come.at(now) >= 1.0 {
                p.was = None;
            }
        }
        self.px.get_mut()
    }

    /// What is at a point of the window, the topmost first, and where on its page.
    fn hit(&self, (x, y): (f32, f32)) -> Option<(usize, Option<Spot>)> {
        let now = Instant::now();
        let y = y + self.screen.1 - self.height;
        let n = self.pieces.iter().rposition(|p| p.rect(now).contains(x, y))?;
        let p = &self.pieces[n];
        let at = p.on(now, p.page.size);
        Some((n, p.page.out.spots.iter().rev().find(|s| s.r.contains(x - at.0, y - at.1)).cloned()))
    }
    /// The pointer is somewhere, or something else is under it now.
    fn point(&mut self) {
        let hit = self.pointer.and_then(|p| self.hit(p));
        self.hover = hit.and_then(|(n, s)| s.and_then(|s| Some((n, s.r, s.glow?))));
    }
    /// Returns whether anything looks different.
    pub fn moved(&mut self, to: Option<(f32, f32)>) -> bool {
        self.pointer = to;
        if let (Some((slide, r)), Some((x, _))) = (self.grab.clone(), to) {
            self.slide(&slide, ((x - r.x) / r.w).clamp(0.0, 1.0));
            return true;
        }
        let before = self.hover;
        self.point();
        let on = self.pointer.and_then(|p| self.hit(p)).is_some_and(|(n, _)| self.pieces[n].island == Some(Island::Pill));
        self.note_hold(on && self.st.toast.is_some(), Instant::now());
        if self.hover != before {
            self.last.clear();
        }
        self.hover != before
    }
    pub fn hand(&self) -> bool {
        self.hover.is_some()
    }
    /// The wheel was turned, by so many of its steps: louder over the pill and the clock, and further in a list.
    pub fn wheel(&mut self, steps: f32, now: Instant) {
        let Some((n, _)) = self.pointer.and_then(|p| self.hit(p)) else { return };
        let p = &self.pieces[n];
        if matches!(p.what, What::Island(Island::Pill | Island::Status)) {
            self.turned -= steps * 2.0;
            let whole = self.turned.trunc();
            if whole != 0.0 {
                self.turned -= whole;
                let _ = self.sound.send(os::audio::Cmd::Step(whole as i32));
                let s = &mut self.st;
                s.sound.volume = (s.sound.volume + whole * 0.02).clamp(0.0, 1.0);
                s.volume_until = Some(now + Duration::from_millis(1500));
                self.touch(topic::SOUND | topic::PILL);
                self.arrange(now);
            }
            return;
        }
        let Some((r, all)) = p.page.out.body else { return };
        let to = (self.scroll + steps * NOTCH).clamp(0.0, (all - r.h).max(0.0));
        if to != self.scroll {
            self.scroll = to;
            self.pieces[n].dirty = true;
            self.arrange(now);
        }
    }
    pub fn released(&mut self) {
        if let (Some((Slide::Seek, _)), Some(t)) = (self.grab.take(), &self.st.track) {
            let _ = self.media.send(os::media::Cmd::Seek(t.position));
        }
    }
    pub fn pressed(&mut self, right: bool, now: Instant) {
        let Some(at) = self.pointer else { return };
        let Some((n, spot)) = self.hit(at) else { return };
        let Some(s) = spot else { return };
        let page = self.pieces[n].on(now, self.pieces[n].page.size);
        let r = s.r.offset(page.0, page.1);
        if let (Act::Slide(slide), false) = (&s.act, right) {
            self.grab = Some((slide.clone(), r));
            self.slide(slide, ((at.0 - r.x) / r.w).clamp(0.0, 1.0));
            return;
        }
        let act = if right { s.alt } else { s.act };
        self.act(act, r, now);
    }
    fn slide(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                self.st.sound.volume = v;
                let _ = self.sound.send(os::audio::Cmd::Volume(v));
            }
            Slide::App(exe) => {
                self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe).for_each(|x| x.volume = v);
                let _ = self.sound.send(os::audio::Cmd::Session(exe.clone(), v));
            }
            Slide::Brightness(_) => {
                self.st.screens.iter_mut().for_each(|x| x.level = v);
                std::thread::spawn(move || os::power::set_brightness(v));
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                }
            }
            Slide::Tint => return self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::Shadow => return self.set(|c| c.look.shadow_strength = 1.5 * v),
            _ => return,
        }
        self.touch(topic::SOUND | topic::POWER | topic::MEDIA);
        self.arrange(Instant::now());
    }
    /// Change what is set, and keep it.
    fn set(&mut self, change: impl FnOnce(&mut Config)) {
        let town = self.st.cfg.weather.town.clone();
        change(&mut self.st.cfg);
        self.st.cfg.repair();
        if !self.trial {
            let _ = self.st.cfg.save(&config_file());
        }
        if self.st.cfg.weather.town != town {
            (self.st.weather, self.weather_at) = (None, Some(Instant::now()));
            self.st.towns.clear();
        }
        self.colours();
        self.arrange(Instant::now());
    }
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    pub fn types(&self) -> bool {
        self.st.field.is_some()
    }
    pub fn show(&mut self, w: Option<What>, from: Rect, now: Instant) {
        self.from = from;
        if self.open != w {
            self.scroll = 0.0;
        }
        self.st.field = (w == Some(What::Start)).then_some(Field::Search);
        self.st.drafts.clear();
        self.st.results.clear();
        self.open = w;
        self.arrange(now);
    }
    fn act(&mut self, a: Act, from: Rect, now: Instant) {
        use os::{audio, net};
        let st = &mut self.st;
        let (mut close, mut what) = (false, topic::VIEW | topic::EDIT);
        match a {
            Act::Open(What::Menu(m)) | Act::Toggle(What::Menu(m)) => {
                if !matches!(m, Menu::App(_) | Menu::Power | Menu::Note(_)) {
                    return;
                }
                let (x, y) = self.pointer.unwrap_or_default();
                return self.show(Some(What::Menu(m)), rect(x, y + self.screen.1 - self.height, 0.0, 0.0), now);
            }
            Act::Pin(id) => {
                let mut v = st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
                self.tasks();
                (close, what) = (true, topic::ALL);
            }
            Act::Unpin(id) => {
                let mut v = st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
                self.tasks();
                (close, what) = (true, topic::ALL);
            }
            Act::HideApp(id) => {
                self.set(|c| c.bar.hidden_apps.push(id));
                self.tasks();
                (close, what) = (true, topic::ALL);
            }
            Act::CloseApp(id) => {
                let all: Vec<isize> = st.wins.iter().filter(|w| st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.hwnd).collect();
                self.orders.extend(all.into_iter().map(Order::Close));
                close = true;
            }
            Act::EndTask(id) => {
                let pids: HashSet<u32> = st.wins.iter().filter(|w| st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                os::procs::end(pids.into_iter().collect());
                close = true;
            }
            Act::Tray(i) | Act::TrayMenu(i) => {
                let right = matches!(a, Act::TrayMenu(_));
                if let Some(t) = st.tray.get(i) {
                    os::tray::click(t, if right { os::tray::Click::Right } else { os::tray::Click::Left }, from.cx() as i32, from.y as i32);
                }
                close = true;
            }
            Act::Open(w) => return self.show(Some(w), from, now),
            Act::Toggle(w) => {
                let to = (self.open.as_ref() != Some(&w)).then_some(w);
                return self.show(to, from, now);
            }
            Act::Close => close = true,
            Act::App(id) => {
                self.app(&id);
                close = true;
            }
            Act::Windows(id) => return self.show(Some(What::Windows(id)), from, now),
            Act::Window(h) => {
                self.orders.push(Order::Activate(h));
                close = true;
            }
            Act::CloseWindow(h) => self.orders.push(Order::Close(h)),
            Act::Launch(id) | Act::NewWindow(id) => {
                os::apps::launch(&id);
                close = true;
            }
            Act::Url(u) if u.starts_with("ms-settings:") => {
                os::apps::settings(page(&u));
                close = true;
            }
            Act::Url(u) | Act::Reveal(u) => {
                os::apps::open(&u);
                close = true;
            }
            Act::Setting(_) => {
                os::apps::settings("");
                close = true;
            }
            Act::Tab(t) => st.tab = t,
            Act::Day(d) => st.day = d,
            Act::Month => st.month ^= true,
            Act::Sort(s) => st.sort = s,
            Act::Mixer => st.mixer ^= true,
            Act::Field(f) => st.field = Some(f),
            Act::Submit(_) => return self.enter(now),
            Act::Result(n) => {
                let Some(h) = st.results.get(n) else { return };
                let a = h.act.clone();
                return self.act(a, from, now);
            }
            Act::Timer(s) => {
                st.timer = Some(Timer { total: s, ends: now + Duration::from_secs(s.max(0) as u64), paused: None, focus: false });
                what |= topic::TIMER | topic::PILL;
            }
            Act::TimerPause => {
                if let Some(t) = &mut st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = now + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                what |= topic::TIMER | topic::PILL;
            }
            Act::TimerStop => {
                st.timer = None;
                what |= topic::TIMER | topic::PILL;
            }
            Act::Mute => {
                st.sound.muted ^= true;
                let _ = self.sound.send(audio::Cmd::ToggleMute);
                what |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                let _ = self.sound.send(audio::Cmd::SessionMute(exe, on));
            }
            Act::Output(id) => {
                let _ = self.sound.send(audio::Cmd::Device(id));
            }
            Act::Wifi(on) => {
                st.net.wifi = Some(on);
                let _ = self.net.send(net::Cmd::WifiPower(on));
                what |= topic::NET;
            }
            Act::Bluetooth(on) => {
                st.net.bluetooth = Some(on);
                let _ = self.net.send(net::Cmd::BluetoothPower(on));
                what |= topic::NET;
            }
            Act::RefreshWifi => {
                let _ = self.net.send(net::Cmd::Scan);
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    (st.wifi_ask, st.field) = (Some(ssid), Some(Field::WifiPassword));
                    st.drafts.insert(Field::WifiPassword, TextBox::default());
                } else {
                    let _ = self.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.net.send(net::Cmd::Disconnect);
            }
            Act::Mode(m) => {
                st.mode = Some(m);
                std::thread::spawn(move || os::power::set_mode(m));
                what |= topic::POWER;
            }
            Act::Session(s) => {
                let verb = match s {
                    Session::Lock => "lock",
                    Session::Sleep => "sleep",
                    Session::SignOut => "sign out",
                    Session::Restart => "restart",
                    Session::ShutDown => "shut down",
                };
                std::thread::spawn(move || os::power::session(verb));
                close = true;
            }
            Act::Set(change) => {
                self.set(|c| change(c));
                return;
            }
            Act::Town(t) => {
                (st.field, st.drafts) = (None, Default::default());
                self.set(|c| c.weather.town = Some(t));
                return;
            }
            Act::Media(c) => {
                if let Some(t) = st.track.as_mut().filter(|_| c == os::media::Cmd::Toggle) {
                    // Do not wait for the player to answer.
                    (t.position, t.at, t.playing) = (t.now(), now, !t.playing);
                }
                let _ = self.media.send(c);
                what |= topic::MEDIA;
            }
            Act::NoteOpen(id) => {
                let sender = st.notes.iter().find(|n| n.id == id).or(st.toast.as_ref().map(|t| &t.note)).map(|n| st.sender(n));
                self.dismiss(id, now);
                if let Some(app) = sender.filter(|a| !a.is_empty()) {
                    match self.st.windows_on(&app, 0).first().map(|w| w.hwnd) {
                        Some(h) => self.orders.push(Order::Activate(h)),
                        None => os::apps::launch(&app),
                    }
                }
                close = true;
            }
            Act::NoteDismiss(id) => {
                self.dismiss(id, now);
                what |= topic::NOTES | topic::PILL;
            }
            Act::NotesClear => {
                if let Some(to) = &self.notes {
                    let _ = to.send(os::notify::Cmd::Clear);
                }
                st.notes.clear();
                st.line.clear();
                self.note_over(now);
                what |= topic::NOTES | topic::PILL;
            }
            Act::Quit => self.quit = true,
            // What Linux has no answer for yet.
            _ => return,
        }
        if close {
            self.touch(what);
            return self.show(None, from, now);
        }
        self.touch(what);
        self.arrange(now);
    }
    fn enter(&mut self, now: Instant) {
        let none = rect(0.0, 0.0, 0.0, 0.0);
        match self.st.field {
            Some(Field::Search) => {
                if let Some(a) = self.st.results.get(self.st.selected).map(|h| h.act.clone()) {
                    self.act(a, none, now);
                }
            }
            Some(Field::WifiPassword) => {
                let word = self.st.drafts.remove(&Field::WifiPassword).map(|t| t.display_text()).unwrap_or_default();
                if let (Some(ssid), false) = (self.st.wifi_ask.take(), word.is_empty()) {
                    let _ = self.net.send(os::net::Cmd::Connect(ssid, Some(word)));
                }
                self.st.field = None;
                self.touch(topic::VIEW | topic::EDIT);
                self.arrange(now);
            }
            Some(Field::Town) => {
                if let Some(t) = self.st.towns.first().cloned() {
                    self.act(Act::Town(t), none, now);
                }
            }
            _ => {}
        }
    }
    /// The weather of the first town with this name, as if it had been typed and chosen.
    pub fn town(&mut self, name: &str) -> Option<Town> {
        let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=50&language=en&name={}", smooth_core::search::encode(name));
        let t = feeds::towns(&os::web::get(&url).ok()?, name).into_iter().next()?;
        self.set(|c| c.weather.town = Some(t.clone()));
        Some(t)
    }
    /// A key by its name, and what it writes.
    pub fn key(&mut self, name: &str, text: Option<&str>, now: Instant) {
        match name {
            "Escape" => return self.show(None, self.from, now),
            "Return" | "KP_Enter" => return self.enter(now),
            _ => {}
        }
        let Some(f) = self.st.field else { return };
        let many = self.st.results.len();
        let b = self.st.drafts.entry(f).or_default();
        match name {
            "Down" if many > 0 => self.st.selected = (self.st.selected + 1) % many,
            "Up" if many > 0 => self.st.selected = (self.st.selected + many - 1) % many,
            "Left" => b.go(Move::Left, false),
            "Right" => b.go(Move::Right, false),
            "Home" => b.go(Move::Start, false),
            "End" => b.go(Move::End, false),
            "BackSpace" => b.delete(Move::Left),
            "Delete" => b.delete(Move::Right),
            _ => match text.filter(|t| !t.chars().any(char::is_control)) {
                Some(t) => b.insert(t),
                None => return,
            },
        }
        if f == Field::Town {
            self.towns_at = Some(now + Duration::from_millis(400));
        }
        if f == Field::Search && !matches!(name, "Down" | "Up") {
            let q = self.st.draft(Field::Search).trim().to_string();
            self.st.results = if q.is_empty() { vec![] } else { search::results(&self.st, &q) };
            self.st.selected = 0;
        }
        self.touch(topic::EDIT | topic::SEARCH | topic::VIEW);
        self.arrange(now);
    }
}
