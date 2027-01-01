//! What is on the bar, what is open, and what happens when something is clicked. The window it is all in is `window`.
use crate::parts::{notes, overlay};
use crate::state::*;
use crate::ui::{Ctx, Out, Spot};
use crate::views::{self, topic};
use crate::windows::Order;
use crate::{layout, render, search};
use smooth_compose::glass::{self, Backdrop, Layer, Shadow};
use smooth_compose::painter::{Painter, Pixmap};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::color::{accent, Color, Palette};
use smooth_core::config::{Bar, MotionSpeed, MotionStyle, StartAt};
use smooth_core::config::{Config, Glass, Island, Theme};
use smooth_core::edit::{Move, TextBox};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Motion, Speed, Style};
use smooth_platform as os;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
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
    /// The bar of another screen wants something of a notification.
    Asked(os::notify::Cmd),
    Weather(Option<Weather>),
    Towns(Vec<Town>),
    /// Files with these words in their names.
    Files(String, Vec<os::files::Hit>),
    /// The pages of the system settings.
    Settings(Vec<os::tasks::Task>),
    Tray(os::tray::Event),
    /// Open this, or close it if it is open.
    Show(What),
    Events(Vec<smooth_core::ics::Event>),
    Github(Vec<(smooth_core::date::Date, u8, u32)>),
    Limits(Vec<smooth_core::usage::Plan>, crate::parts::jobs::Found),
    Lyrics(String, Option<smooth_core::lyrics::Words>),
    /// A colour somebody has picked, as it is written.
    Picked(String),
    WallpaperChanged,
    Wallpapers(Vec<String>),
    Recent(Vec<(String, String)>),
    /// Nobody is there any more, or somebody is again.
    Away(bool),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>, Option<Box<crate::parts::jobs::Report>>),
    Batteries(Vec<os::batteries::Device>),
    Voice(Option<os::voice::Call>),
    InUse(os::privacy::InUse),
    Displays((Option<os::displays::Show>, usize)),
    ChosenIcon(String, String),
    StartPicture(String),
    Said(os::badges::Said),
    /// Nobody uses the computer for as long as the cards wait for, or somebody does again.
    Idle(bool),
    /// The picture of a window.
    Shot(isize, os::image::Pixels),
    ShotsDone,
    /// A key that belongs to us was pressed, wherever the keyboard is.
    Hotkey(String),
    /// The island at the top, by command.
    Island(Option<crate::parts::notch::Try>),
    /// The utility window has written the settings.
    Reload,
    Arrange,
    /// `true`: another one follows at once, so Plasma need not show its panels.
    Quit(bool),
    /// Another picture for a card.
    CardPicture(usize, String),
    Downloads(os::downloads::Report),
    Steam(Option<os::steam::Steam>, Option<Vec<os::steam::Game>>),
    /// The menu of a program with a tray icon.
    TrayRows(String, Vec<os::tray::Row>),
    Copied(smooth_core::stash::StashKind, Option<smooth_core::stash::Picture>),
    /// The colour a window has next to the bar.
    Beside(Color),
    /// How loud the music is, from the bass to the treble.
    Levels([f32; os::audio::BANDS]),
    /// Something was dropped on the bar, there.
    Dropped(Vec<String>, (f32, f32)),
    /// The same over the cards on the desktop.
    Laid(Vec<String>, (f32, f32)),
    /// A screen reader wants something done.
    Reader(u64, crate::reader::Wish),
    /// A screenshot was written to this file.
    Screenshot(String),
    Agents(Option<Vec<smooth_core::agents::Agent>>),
    LockBase(Arc<crate::lockcards::Base>),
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
pub struct Fade {
    start: Instant,
    time: Duration,
}
impl Fade {
    pub fn new(start: Instant, time: Duration) -> Fade {
        Fade { start, time }
    }
    pub fn at(&self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(self.start).as_secs_f32();
        if self.time.is_zero() {
            1.0
        } else {
            (gone / self.time.as_secs_f32()).min(1.0)
        }
    }
}

/// What lies on a piece of glass, painted only when it changes.
pub struct Page {
    pub px: Pixmap,
    pub out: Out,
    pub size: (f32, f32),
}
impl Page {
    pub fn new(px: Pixmap, out: Out, size: (f32, f32)) -> Page {
        Page { px, out, size }
    }
}
/// A piece of glass: an island, or the panel it has become. The one without an island floats.
pub struct Piece {
    island: Option<Island>,
    pub what: What,
    /// Left, top, width, height and how round.
    place: [Animated; 5],
    pub page: Page,
    was: Option<Page>,
    come: Fade,
    dirty: bool,
    /// How far it has gone out of the way.
    pub slide: Animated,
}
impl Piece {
    pub fn island(&self) -> Option<Island> {
        self.island
    }
    pub fn rect(&self, now: Instant) -> Rect {
        let [x, y, w, h, _] = self.place.map(|a| a.value(now));
        rect(x, y + self.slide.value(now), w.max(1.0), h.max(1.0))
    }
    /// Where its page is: in its middle, and at its lower end.
    pub fn on(&self, now: Instant, size: (f32, f32)) -> (f32, f32) {
        let r = self.rect(now);
        (r.cx() - size.0 / 2.0, r.bottom() - size.1)
    }
    fn moves(&self, now: Instant) -> bool {
        self.place.iter().chain([&self.slide]).any(|a| !a.settled(now)) || self.come.at(now) < 1.0
    }
}

/// The list of a panel as a whole, and the panel without it.
struct Long {
    what: What,
    list: Pixmap,
    inside: Vec<Spot>,
    front: Pixmap,
    out: Out,
}
/// Left, top, width and height in pixels.
pub type Part = (i32, i32, i32, i32);
fn wipe(px: &mut Pixmap, (x, y, w, h): Part) {
    let wide = px.width() as usize * 4;
    for row in px.data_mut().chunks_exact_mut(wide).skip(y as usize).take(h as usize) {
        row[x as usize * 4..(x + w) as usize * 4].fill(0);
    }
}

pub struct App {
    pub st: State,
    pub gfx: Rc<Gfx>,
    /// Pixels for a unit of the interface: those of the screen, and what the settings make of them.
    pub scale: f32,
    /// Pixels for a unit of the desktop.
    pub dense: f32,
    /// The screen, in units of the desktop.
    whole: (f32, f32),
    /// The screen, in units of the interface.
    pub screen: (f32, f32),
    /// How high the window is; it stands on the lower edge of the screen.
    pub height: f32,
    pub motion: Motion,
    pub shadow: Shadow,
    pub top: crate::top::Top,
    pub cards: crate::cards::Cards,
    /// What the keyboard is on: which page, its name, and where it was there last.
    pub focus: Option<(What, String, Rect)>,
    /// When the clock was looked at last.
    looked: (Instant, i64),
    /// Text is being marked in this field with the pointer.
    pub marks: Option<Field>,
    /// The bar of a list is held, so far below its upper end.
    pub pulls: Option<f32>,
    pub near: crate::point::Point,
    pub life: crate::life::Life,
    /// Keeps the computer awake for as long as it is there.
    pub awake: Option<os::power::Awake>,
    /// What KWin calls the windows.
    pub uuids: HashMap<isize, String>,
    pub wall: Option<Rc<Bitmap>>,
    behind: Option<Pixmap>,
    pub pieces: Vec<Piece>,
    pub open: Option<What>,
    /// What a panel that floats belongs to.
    pub from: Rect,
    pub pointer: Option<(f32, f32)>,
    hover: Option<(usize, Rect, f32)>,
    pub grab: Option<(Slide, Rect)>,
    pub tools: crate::tools::Tools,
    ticks: u32,
    sound: Sender<os::audio::Cmd>,
    pub net: Sender<os::net::Cmd>,
    media: Sender<os::media::Cmd>,
    notes: Option<Sender<os::notify::Cmd>>,
    /// When to ask for the weather, and for the towns with the name that is being typed.
    weather_at: Option<Instant>,
    towns_at: Option<Instant>,
    face_of: Option<(String, std::time::SystemTime)>,
    /// A menu on top of a panel, and where it was asked for.
    pub over: Option<(What, Rect)>,
    /// There is something new to be painted.
    pub fresh: bool,
    moved: bool,
    /// The volume the system told of while a hand was at it.
    late: Option<os::audio::Sound>,
    /// What was said last, and how far the limits of the assistants were used up.
    said: (String, Instant),
    used_up: HashMap<(String, String, i64), f32>,
    /// How far the list in the panel has scrolled, and parts of a step of the wheel not used yet.
    pub scroll: f32,
    /// Where the list is on its way to. It is painted once for each picture, however often the wheel says something.
    pub glide: Animated,
    /// Until then more of it is likely to come, and the pictures keep to the pace of the screen.
    turning: Option<Instant>,
    /// When the volume was last changed with the wheel.
    loud_at: Option<Instant>,
    /// When to give back what the panel needed that was closed.
    tidy_at: Option<Instant>,
    /// All of that list, painted once. Going up and down only moves it.
    long: Option<Long>,
    turned: f32,
    pub looks: crate::daily::Looks,
    pub away: bool,
    pub board: Option<os::clipboard::Board>,
    /// When to write down what was copied.
    pub save_at: Option<Instant>,
    /// Whether Ctrl is held.
    pub ctrl: bool,
    pub shift: bool,
    /// What windows are to do; `window` takes them from here.
    pub orders: Vec<Order>,
    pub post: Post,
    pub asked: HashSet<String>,
    /// How many apps there is room for, as the row was laid out last.
    fits: usize,
    pub px: RefCell<Pixmap>,
    /// Where there is something in the picture, in pixels. Everywhere else it is empty, and nobody has to look there.
    pub drawn: Vec<Part>,
    /// Where the picture is another one than before.
    pub changed: Vec<Part>,
    pub quit: bool,
    pub trial: bool,
    /// The process that was in front.
    fronted: u32,
    /// The compositor can blur what lies behind the glass.
    pub blurs: bool,
    pub lock: crate::lockcards::Lock,
    /// The switcher with a depth, while it is there.
    pub hall: Option<crate::hall::Hall>,
    /// Instead of the panels of Plasma.
    pub in_place: bool,
    /// On a screen besides the main one, started by the bar of that.
    pub guest: bool,
    pub twin: crate::twin::Twin,
    /// The name of the screen this bar is on.
    pub own: String,
    /// There is a bar on more than one screen: what is set at one is set at all.
    pub twins: bool,
    kept_at: Option<std::time::SystemTime>,
    /// The first time that it runs here.
    first: bool,
    /// Its screen is not that of the laptop, and the number that screen has for `power`.
    pub cabled: bool,
    /// What its maker calls it.
    pub model: String,
    lamp: isize,
    /// Another one takes its place at once.
    pub followed: bool,
}

/// Which one is ours has the number 0 for the views. `known`: its number, where there are several with a cable.
fn own_first(all: Vec<os::power::Screen>, cabled: bool, known: Option<isize>) -> Vec<os::power::Screen> {
    if !cabled {
        return all;
    }
    let mut own: Vec<_> = all.into_iter().filter(|s| s.monitor != 0 && known.is_none_or(|k| k == s.monitor)).collect();
    if own.len() != 1 {
        return vec![];
    }
    own[0].monitor = 0;
    own
}
fn config_file() -> std::path::PathBuf {
    os::util::data_dir().join("config.toml")
}

fn written() -> Option<std::time::SystemTime> {
    std::fs::metadata(config_file()).and_then(|m| m.modified()).ok()
}

impl App {
    /// It has just been put in the place of the panels, and nothing was ever set.
    pub fn greets(&mut self) {
        if self.first && !self.st.cfg.general.welcomed {
            self.first = false;
            self.show(Some(What::Welcome(0)), self.from, Instant::now());
        }
    }
    pub fn new(post: Post, trial: bool, in_place: bool, guest: bool) -> os::Result<App> {
        // One program does what there is to do once; the others only show a bar on their screen.
        let (trial, alone) = (trial || guest, in_place && !guest);
        let first = alone && !trial && written().is_none();
        let gfx = Gfx::new()?;
        let cfg = Config::load(&config_file());
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, os::util::system_look());
        st.user = os::util::user_name();
        st.taskbar_pins = vec![];
        let (a, b, c) = (post.clone(), post.clone(), post.clone());
        let sound = os::audio::start(Arc::new(move |s| a(Msg::Sound(s))));
        let net = os::net::start(Arc::new(move |n| b(Msg::Net(n))), Arc::new(|()| {}));
        let (d, e, f) = (post.clone(), post.clone(), post.clone());
        let media = os::media::start(Arc::new(move |t| d(Msg::Track(t))), Arc::new(move |p| e(Msg::Players(p))));
        let g = post.clone();
        os::tray::start(Arc::new(move |t| g(Msg::Tray(t))));
        let s = post.clone();
        std::thread::spawn(move || s(Msg::Settings(os::tasks::all())));
        if alone {
            let h = post.clone();
            os::keys::start(Arc::new(move |()| h(Msg::Hotkey("start".into()))));
            let k = post.clone();
            os::keys::register(crate::point::wanted(&st.cfg.general), Arc::new(move |id| k(Msg::Hotkey(id))));
        }
        let i = post.clone();
        let hear: os::Post<String> = Arc::new(move |name: String| {
            if name == "switch" {
                i(Msg::Hotkey("switch-stays".into()));
            } else if let Some(m) = match name.as_str() {
                "reload" => Some(Msg::Reload),
                "arrange" => Some(Msg::Arrange),
                "quit" => Some(Msg::Quit(false)),
                "next" => Some(Msg::Quit(true)),
                _ => None,
            } {
                i(m);
            } else if let Some(c) = os::notify::Cmd::named(&name) {
                i(Msg::Asked(c));
            } else if let Some(t) = name.strip_prefix("island") {
                i(Msg::Island(crate::parts::notch::Try::named(t.trim_start_matches('-'))));
            } else if let Some(w) = crate::panel(&name) {
                i(Msg::Show(w));
            }
        });
        if !guest {
            os::serve::remote(hear);
        }
        os::apps::prefer(&st.cfg.look.icons);
        let notes = (st.cfg.reads_notifications() && !guest).then(|| os::notify::start(Arc::new(move |n| f(Msg::Notes(n))), in_place)).or_else(|| guest.then(os::notify::forward));
        std::thread::spawn(move || {
            let mut was = os::apps::sign();
            c(Msg::Apps(os::apps::list(), os::apps::pinned()));
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let is = os::apps::sign();
                if is != was {
                    // An installation writes more than one file.
                    std::thread::sleep(Duration::from_secs(2));
                    was = os::apps::sign();
                    os::apps::forget();
                    c(Msg::Apps(os::apps::list(), os::apps::pinned()));
                }
            }
        });
        let wall = post.clone();
        os::wallpaper::watch(Arc::new(move |()| wall(Msg::WallpaperChanged)));
        let slow = post.clone();
        std::thread::spawn(move || loop {
            slow(Msg::Slow(os::power::battery(), os::power::screens(), os::power::mode()));
            std::thread::sleep(Duration::from_secs(10));
        });
        let mut app = App {
            motion: Motion { reduced: !st.look.animations, ..Default::default() },
            shadow: Shadow::new(1.0, 1.0),
            top: Default::default(),
            cards: Default::default(),
            focus: None,
            looked: (Instant::now(), os::util::now()),
            marks: None,
            pulls: None,
            near: Default::default(),
            life: Default::default(),
            awake: None,
            uuids: Default::default(),
            shift: false,
            scale: st.cfg.general.size.factor(),
            dense: 1.0,
            whole: (1920.0, 1080.0),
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
            tools: crate::tools::Tools::new(&post),
            ticks: 0,
            asked: Default::default(),
            fits: 10,
            px: RefCell::new(Pixmap::new(1, 1).ok_or_else(|| os::Error::other("size"))?),
            drawn: vec![],
            changed: vec![],
            quit: false,
            st,
            gfx,
            sound,
            net,
            media,
            notes,
            weather_at: Some(Instant::now()),
            towns_at: None,
            face_of: None,
            over: None,
            fresh: true,
            moved: true,
            late: None,
            said: (String::new(), Instant::now()),
            used_up: HashMap::new(),
            scroll: 0.0,
            glide: Animated::new(0.0),
            turning: None,
            loud_at: None,
            // Reading all the icons and fonts at the start needs a lot as well.
            tidy_at: Some(Instant::now() + Duration::from_secs(15)),
            long: None,
            turned: 0.0,
            looks: Default::default(),
            away: false,
            board: None,
            save_at: None,
            ctrl: false,
            orders: vec![],
            post,
            trial,
            fronted: 0,
            blurs: false,
            lock: Default::default(),
            hall: None,
            in_place,
            guest,
            twins: guest,
            twin: Default::default(),
            own: String::new(),
            kept_at: None,
            first,
            cabled: false,
            model: String::new(),
            lamp: 0,
            followed: false,
        };
        app.height = app.rest();
        if !trial || guest {
            app.load_stash();
            app.load_day();
            app.twin_begins();
        }
        if !trial {
            app.still_awake();
        }
        app.lock_changed();
        app.icons_wish();
        app.board = crate::clips::listen(&app.post);
        crate::clips::watch_shots(&app.post);
        crate::daily::watch_agents(&app.post);
        app.numbers();
        app.downloads_wanted();
        if alone {
            os::serve::take_jobs();
        }
        Ok(app)
    }
    /// How high the window is with nothing open.
    pub fn rest(&self) -> f32 {
        self.screen.1
    }
    fn ctx(&self) -> Ctx {
        Ctx { apps: self.fits, monitor: 0, w: self.screen.0, h: self.screen.1 }
    }
    /// Another screen or another scale: everything is painted anew.
    pub fn set_screen(&mut self, whole: (f32, f32), dense: f32) {
        (self.whole, self.dense) = (whole, dense);
        self.refit();
    }
    pub fn whole(&self) -> (f32, f32) {
        self.whole
    }
    /// Units of the desktop for one of the interface.
    pub fn factor(&self) -> f32 {
        self.scale / self.dense
    }
    /// As `overlay::scale_of` on Windows: the size from the settings, and a full bar takes everything down with it.
    fn wanted_factor(&self) -> f32 {
        let (st, bar) = (&self.st, &self.st.cfg.bar);
        let size = st.cfg.general.size.factor();
        let dock = layout::split(st);
        let order: Vec<Island> = bar.order.iter().copied().filter(|i| !(dock && *i == Island::Apps) && (*i != Island::Steam || st.steam.is_some()) && !bar.hides(*i)).collect();
        size * if bar.shrink { smooth_core::layout::bar_fit(&order, bar.tray_room(), bar.apps_in_middle, self.whole.0 / size, &|a, b| bar.together(a, b)) } else { 1.0 }
    }
    pub fn refit(&mut self) {
        let f = self.wanted_factor();
        let (screen, scale) = ((self.whole.0 / f, self.whole.1 / f), self.dense * f);
        if self.wall.is_some() && (self.screen, self.scale) == (screen, scale) {
            return;
        }
        // What is measured in units of the interface goes along.
        let by = self.scale / scale;
        self.height *= self.factor() / f;
        self.life.places.iter_mut().for_each(|p| p.r = p.r.scale(by));
        (self.screen, self.scale) = (screen, scale);
        (self.top.dirty, self.cards.dirty) = (true, true);
        self.look();
        self.pieces.clear();
        self.arrange(Instant::now());
    }
    /// The wallpaper, and the colours that follow from it.
    fn look(&mut self) {
        self.language();
        let (w, h) = ((self.screen.0 as u32 / SMALLER).max(1), (self.screen.1 as u32 / SMALLER).max(1));
        let mut p = os::wallpaper::pixels(&os::wallpaper::current(), w, h);
        // A grey wallpaper has no colour to give.
        self.st.accent = smooth_core::color::rgb(0x7aa2f7);
        if let Some(own) = accent(&os::wallpaper::pixels(&os::wallpaper::current(), 320, 180).rgba()) {
            self.st.accent = own;
        }
        p.blur(9);
        p.saturate(1.35);
        self.wall = Some(Bitmap::new(p.w, p.h, p.bgra));
        self.st.wallpaper = self.wall.clone();
        self.colours();
    }
    /// The words, in the language that was chosen or that of the system.
    fn language(&mut self) {
        use smooth_core::i18n;
        let code = i18n::resolve(&self.st.cfg.general.language, self.st.look.language);
        i18n::set_language(i18n::offered().find(|l| l.code == code).map_or("en", |l| l.code));
        i18n::set_typed(&os::util::typed_languages());
        self.gfx.shared.set_locale(i18n::tag());
    }
    fn colours(&mut self) {
        let look = &self.st.cfg.look;
        self.motion.style = if look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy };
        self.motion.speed = match look.speed {
            MotionSpeed::Relaxed => Speed::Relaxed,
            MotionSpeed::Normal => Speed::Normal,
            MotionSpeed::Snappy => Speed::Snappy,
        };
        let st = &mut self.st;
        let dark = match st.cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => st.look.dark,
        };
        let own = if st.cfg.look.accent == "windows" { st.windows_accent() } else { Color::parse(st.cfg.look.accent.as_str()) }.unwrap_or(st.accent);
        st.pal = st.on_surface(Palette::new(dark, own, st.cfg.look.tint));
        self.life.other = Some(st.on_surface(Palette::new(!dark, own, st.cfg.look.tint)));
        let strength = if st.cfg.look.shadow { st.cfg.look.shadow_strength } else { 0.0 };
        self.shadow = Shadow::new(self.scale, strength);
        self.behind = None;
        self.reglaze();
        self.touch(topic::ALL);
    }
    /// Our own icons are of dark or of light glass, as what they lie on. The old ones stay until the new ones are there.
    pub fn reglaze(&mut self) {
        let dark = self.ink(&What::Start).dark;
        if os::own_icons::dark(dark) && self.st.cfg.look.icons == os::own_icons::NAME {
            let had: Vec<String> = self.st.apps.iter().filter(|a| self.st.icons.borrow().contains_key(&a.id)).map(|a| a.id.clone()).collect();
            had.iter().for_each(|k| drop(self.asked.remove(k)));
            self.st.wanted.borrow_mut().extend(had);
        }
    }

    /// Whether the picture on the screen is still right, so that none has to be painted.
    pub fn as_painted(&mut self, now: Instant) -> bool {
        let moves = self.moves(now) || self.lives_on(now) || self.grab.is_some() || self.holds() || self.pieces.iter().any(|p| p.page.out.countdown.is_some());
        // Also the last one, where everything has come to rest.
        let was = std::mem::replace(&mut self.moved, moves);
        !(std::mem::take(&mut self.fresh) || moves || was)
    }
    /// Something of this kind has changed.
    pub fn touch(&mut self, topics: u32) {
        for p in &mut self.pieces {
            // Some have no topic of their own, but colours.
            p.dirty |= topics == topic::ALL || views::topics(&p.what) & topics != 0;
        }
    }
    fn page(&mut self, what: &What, size: (f32, f32)) -> Page {
        if !matches!(what, What::Island(_) | What::Tip(_)) {
            self.long = None;
        }
        // An island is written on in the ink that can be read on the strip.
        let own = self.ink(what);
        let was = std::mem::replace(&mut self.st.pal, own);
        let page = self.written(what, size);
        self.st.pal = was;
        page
    }
    fn written(&self, what: &What, size: (f32, f32)) -> Page {
        let k = self.scale;
        let px = RefCell::new(Pixmap::new((size.0 * k).ceil().max(1.0) as u32, (size.1 * k).ceil().max(1.0) as u32).expect("it has a size"));
        let mut p = Painter::new(&px, &self.gfx.shared, k);
        // What moves by itself is painted by `life`, over it.
        let out = render::view_with(&mut p, &self.st, self.ctx(), what, rect(0.0, 0.0, size.0, size.1), Some(self.scroll), !matches!(what, What::Island(_)));
        for (h, r) in &out.thumbs {
            match self.near.shots.get(h) {
                Some(b) => {
                    let k = (r.w / b.w as f32).min(r.h / b.h as f32);
                    p.image(b, r.center(b.w as f32 * k, b.h as f32 * k), 8.0, 1.0);
                }
                // Its icon is there instead.
                None if self.st.wins.iter().any(|w| w.hwnd == *h && w.minimized) => {}
                // Until there is a picture.
                None => p.fill(*r, 9.0, self.st.pal.card),
            }
        }
        Page { px: px.into_inner(), out, size }
    }
    /// Everything goes where it belongs now.
    pub fn arrange(&mut self, now: Instant) {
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
        // What is painted has to know it as well: the others are in the panel of the last button.
        if std::mem::replace(&mut self.fits, ctx.apps) != ctx.apps {
            self.pieces.iter_mut().filter(|p| views::topics(&p.what) & topic::APPS != 0).for_each(|p| p.dirty = true);
        }
        if let (Some(w), None) = (&self.open, grown) {
            let size = views::size(&self.st, sh, ctx, w);
            let r = match w {
                What::Settings(_) | What::Welcome(_) | What::Switcher | What::Folder(_) => layout::middle(ctx, size),
                What::Menu(_) => layout::at(&self.st, ctx, self.from.x, self.from.y, size),
                // In the middle of the screen, above the dock, wherever its button is.
                What::Start if matches!(self.st.cfg.bar.start_at, StartAt::Left | StartAt::Middle | StartAt::Right) => {
                    let x = match self.st.cfg.bar.start_at {
                        StartAt::Left => 0.0,
                        StartAt::Middle => ctx.w / 2.0,
                        _ => ctx.w,
                    };
                    layout::popover(&self.st, ctx, rect(x, self.from.y, 0.0, self.from.h), size)
                }
                What::Start if layout::split(&self.st) => layout::popover(&self.st, ctx, rect(ctx.w / 2.0, self.from.y, 0.0, self.from.h), size),
                w if overlay::floats(&self.st, w) => layout::popover(&self.st, ctx, self.from, size),
                _ => layout::above(&self.st, ctx, self.from, size, 10.0),
            };
            want.push((None, w.clone(), r));
        }
        if let Some((w, at)) = &self.over {
            want.push((None, w.clone(), layout::at(&self.st, ctx, at.x, at.y, views::size(&self.st, sh, ctx, w))));
        }
        if self.st.cfg.alerts.island && self.st.toast.is_some() && !self.st.notch_says() && self.notes_here() {
            let (w, h) = views::size(&self.st, sh, ctx, &What::Note);
            // Below what is in the middle of the upper edge.
            let y = if layout::split(&self.st) { layout::HEAD_STRIP + 6.0 } else { 12.0 };
            want.push((None, What::Note, rect(((ctx.w - w) / 2.0).round(), y, w, h)));
        }
        // An app came or went and the bar has moved: what the name belonged to is somewhere else now.
        let moves = |p: &Piece| p.island.is_some() && want.iter().any(|(i, _, r)| *i == p.island && (p.place[0].target(), p.place[2].target()) != (r.x, r.w));
        if self.near.tip.as_ref().is_some_and(|t| t.2) && self.pieces.iter().any(moves) {
            self.near.tip = None;
        }
        if let Some((t, from, bar)) = &self.near.tip {
            let w = What::Tip(t.clone());
            let size = views::size(&self.st, sh, ctx, &w);
            want.push((
                None,
                w,
                layout::above(
                    &self.st,
                    ctx,
                    *from,
                    size,
                    if *bar && self.st.cfg.bar.magnify && layout::split(&self.st) {
                        9.0 + crate::life::rises(&self.st)
                    } else if *bar {
                        19.0
                    } else {
                        9.0
                    },
                ),
            ));
        }
        let (panel, island) = (self.motion.panel(), self.motion.island());
        // A notification has a speed of its own.
        let slowly = panel.map(|s| smooth_motion::Spring { omega: s.omega / notes::pace(self.st.cfg.alerts.island_speed), ..s });
        let mut old = std::mem::take(&mut self.pieces);
        for (i, what, r) in want {
            let round = views::radius(&what, r.h);
            let goal = [r.x, r.y, r.w, r.h, round];
            let tip = matches!(what, What::Tip(_));
            let kind = |w: &What| (matches!(w, What::Tip(_)), matches!(w, What::Menu(_)), matches!(w, What::Note));
            let found = old.iter().position(|p| p.island == i && kind(&p.what) == kind(&what)).map(|n| old.swap_remove(n));
            let mut p = match found {
                Some(mut p) => {
                    let other = p.what != what;
                    if other || p.dirty || p.page.size != (r.w, r.h) {
                        self.fresh = true;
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
                    self.fresh = true;
                    let mut place = goal.map(Animated::new);
                    if i.is_none() {
                        // Out of what was clicked.
                        let f = match &self.over {
                            _ if tip => r.inset(r.w * 0.06, r.h * 0.1),
                            // It comes down small and round.
                            _ if what == What::Note => rect(ctx.w / 2.0 - 27.0, -60.0, 54.0, 54.0),
                            Some((w, at)) if *w == what => *at,
                            _ => self.from,
                        };
                        place = [f.x, f.y, f.w, f.h, f.h / 2.0].map(Animated::new);
                        place.iter_mut().zip(goal).for_each(|(a, g)| {
                            a.go(now, g, if what == What::Note { slowly } else { panel });
                        });
                    }
                    Piece {
                        island: i,
                        what: what.clone(),
                        place,
                        page: self.page(&what, (r.w, r.h)),
                        was: None,
                        come: Fade { start: now, time: self.motion.content_in() },
                        dirty: false,
                        slide: Animated::new(0.0),
                    }
                }
            };
            (p.what, p.dirty) = (what, false);
            self.pieces.push(p);
        }
        // What is left is no longer there.
        self.fresh |= !old.is_empty();
        self.fetch();
        self.settle(now);
        self.sides(now);
        self.point();
    }
    /// How far the window begins below the upper edge of the screen.
    pub fn up(&self) -> f32 {
        if self.above() {
            0.0
        } else {
            self.screen.1 - self.height
        }
    }
    /// Is the bar at the upper edge?
    pub fn above(&self) -> bool {
        layout::split(&self.st) || self.st.cfg.bar.edge == smooth_core::config::Edge::Top
    }
    /// How high the window has to be: as high as the screen, always. A window that grows for a panel is for a moment not where its
    /// picture is, and all of the bar flickers. What is empty takes no clicks.
    pub fn needs(&self) -> f32 {
        self.rest()
    }
    pub fn moves(&self, now: Instant) -> bool {
        self.pieces.iter().any(|p| p.moves(now)) || self.life_moves(now) || !self.glide.settled(now) || self.turning.is_some_and(|t| t > now)
    }
    /// What takes clicks; the rest belongs to the windows below. In units of the window.
    pub fn glass(&self, now: Instant) -> Vec<Rect> {
        let up = self.up();
        let mut all: Vec<Rect> = self.pieces.iter().filter(|p| !matches!(p.what, What::Tip(_))).map(|p| p.rect(now).offset(0.0, -up)).collect();
        if self.aside() {
            // The edge of the screen calls it back.
            all.push(rect(0.0, if self.above() { 0.0 } else { self.height - 2.0 }, self.screen.0, 2.0));
        }
        if self.undocked() {
            all.push(rect(0.0, self.height - 2.0, self.screen.0, 2.0));
        }
        all.extend(self.row().map(|r| r.offset(0.0, -up)));
        // Also below the dock.
        if layout::split(&self.st) {
            let dock = self.pieces.iter().find(|p| p.what == What::Island(Island::Apps)).map(|p| p.rect(now).offset(0.0, -up));
            all.extend(dock.filter(|r| r.bottom() < self.height).map(|r| rect(r.x, r.y, r.w, self.height - r.y)));
        }
        all
    }

    fn solid(&self) -> bool {
        self.st.cfg.look.glass == Glass::Solid
    }
    /// The windows behind it shine through. That takes some of the battery, so not while it is to be saved.
    pub fn live(&self) -> bool {
        self.blurs && self.st.cfg.look.glass == Glass::Live && !self.st.battery.is_some_and(|b| b.saver)
    }
    /// What the compositor is to blur, as boxes: it knows no round corners.
    pub fn blurred(&self, now: Instant) -> Vec<(i32, i32, i32, i32)> {
        let up = self.up();
        let mut all: Vec<_> = self.pieces.iter().flat_map(|p| glass::rows(self.spread(p, now).offset(0.0, -up), p.place[4].value(now))).collect();
        if let Some((r, _)) = self.shelf(now) {
            all.extend(glass::rows(r.offset(0.0, -up), 0.0));
        }
        all
    }

    /// Icons that a view would have liked to paint. Reading them takes a moment.
    pub fn fetch(&mut self) {
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().filter(|k| self.asked.insert(k.clone())).collect();
        if !wanted.is_empty() {
            let post = self.post.clone();
            std::thread::spawn(move || wanted.into_iter().for_each(|k| post(Msg::Icon(k.clone(), crate::icons::load(&k, None)))));
        }
    }
    /// Once a second.
    pub fn tick(&mut self, now: Instant) {
        let before = self.st.now;
        self.st.now = os::util::local_now();
        self.agree();
        self.twin_tick(now);
        self.point_tick(now);
        self.life_tick(now);
        self.lock_tick(now);
        let mut what = self.moments(now) | self.look_round(now);
        if self.st.now == before {
            // Only because something was over between two seconds.
            if what != 0 {
                self.touch(what);
                self.arrange(now);
            }
            return;
        }
        self.ticks += 1;
        self.refit();
        if self.st.track.as_ref().is_some_and(|t| t.playing) {
            what |= topic::MEDIA;
        }
        // The clock of the programs stands still while the computer sleeps; the one on the wall does not.
        let wall = os::util::now();
        let slept = (wall - self.looked.1).saturating_sub(self.looked.0.elapsed().as_secs() as i64);
        self.looked = (Instant::now(), wall);
        if (5..=12 * 3600).contains(&slept) {
            if let Some(t) = self.st.timer.as_mut().filter(|t| t.paused.is_none()) {
                t.ends = t.ends.checked_sub(Duration::from_secs(slept as u64)).unwrap_or(t.ends);
            }
        }
        if self.st.now / 60 != before / 60 {
            what |= topic::CLOCK | topic::AGENDA;
            self.count_time(None);
        }
        // The first two looks lie close together: the load is the difference between them.
        if self.ticks.is_multiple_of(2) || self.ticks < 4 {
            self.numbers();
        }
        if let Some(t) = &self.st.timer {
            what |= topic::TIMER | topic::PILL;
            if t.left().is_zero() && t.paused.is_none() {
                let focus = t.focus;
                self.st.timer = None;
                self.timer_over(focus);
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
        if self.tidy_at.take_if(|t| *t <= now).is_some() {
            // Beside the pictures, so that none has to wait for it.
            std::thread::spawn(|| {
                os::apps::rest();
                crate::memory::tidy()
            });
        }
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
        if self.shot_over(now) {
            what |= topic::PILL | topic::NOTES;
        }
        if self.save_at.is_some_and(|t| t <= now) {
            self.save_stash();
        }
        if self.grab.is_none() && self.loud_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(400)) {
            if let Some(s) = self.late.take() {
                self.st.sound = s;
                what |= topic::SOUND;
            }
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
        let all = [
            self.st.shot.map(|s| s.until),
            self.st.volume_until,
            self.st.toast.as_ref().map(|t| t.until),
            self.towns_at,
            self.save_at,
            self.next_look(),
            self.top_next(),
            self.cards_next(),
            self.point_next(),
            self.life_next(),
            self.lock.at,
            self.tidy_at,
            self.late.as_ref().and(self.loud_at).map(|t| t + Duration::from_millis(400)),
        ];
        all.into_iter().flatten().map(|t| t.saturating_duration_since(now) + Duration::from_millis(5)).min()
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Say it now, or when it is its turn.
    pub fn tell(&mut self, note: os::notify::Note, now: Instant) {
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
                let several = self.cabled && screens.iter().filter(|s| s.monitor != 0).count() > 1;
                let known = several.then(|| os::power::number_of(&self.model)).flatten();
                self.lamp = if self.cabled { known.or(screens.iter().map(|s| s.monitor).find(|m| *m != 0)).unwrap_or(0) } else { 0 };
                let screens = own_first(screens, self.cabled, known);
                if (st.battery, &st.screens, st.mode) == (battery, &screens, mode) {
                    return;
                }
                (st.battery, st.mode) = (battery, mode);
                if self.grab.is_none() {
                    st.screens = screens;
                }
                topic::POWER
            }
            Msg::Sound(mut s) => {
                // The same for one program.
                if let Some((Slide::App(exe), _)) = &self.grab {
                    let held = st.sound.sessions.iter().find(|x| x.exe == *exe).map(|x| x.volume);
                    s.sessions.iter_mut().filter(|x| x.exe == *exe).for_each(|x| x.volume = held.unwrap_or(x.volume));
                }
                // What the hand does goes before what comes back late.
                let busy = matches!(self.grab, Some((Slide::Volume, _))) || self.loud_at.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                let volume = (busy && st.sound.device == s.device).then_some(st.sound.volume);
                self.late = volume.filter(|v| *v != s.volume).map(|_| s.clone());
                // The keys for it are of the system, which no longer shows anything itself. Where its slider can be seen, that is enough.
                let turned = st.sound.device == s.device && (st.sound.volume, st.sound.muted) != (s.volume, s.muted);
                let seen = self.grab.is_some() || matches!(self.open, Some(What::Quick(_)));
                st.sound = s;
                st.sound.volume = volume.unwrap_or(st.sound.volume);
                if turned && !seen {
                    st.volume_until = Some(now + Duration::from_millis(1500));
                    topic::SOUND | topic::PILL
                } else {
                    topic::SOUND
                }
            }
            Msg::Net(n) => {
                st.net = n;
                topic::NET
            }
            Msg::Apps(all, pins) => {
                if !st.apps.is_empty() {
                    // Something was installed, or the icons are others now.
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                    self.asked.clear();
                }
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
                self.song();
                topic::MEDIA | topic::PILL
            }
            Msg::Players(p) => {
                st.players = p;
                topic::PLAYERS
            }
            Msg::Asked(c) => {
                if let Some(to) = &self.notes {
                    let _ = to.send(c);
                }
                match c {
                    os::notify::Cmd::Clear => {
                        st.notes.clear();
                        st.line.clear();
                    }
                    os::notify::Cmd::Press(id) | os::notify::Cmd::Remove(id) | os::notify::Cmd::Button(id, _) => self.dismiss(id, now),
                    _ => {}
                }
                topic::NOTES | topic::PILL
            }
            Msg::Notes(os::notify::Event::Denied) => {
                st.notes_denied = true;
                topic::NOTES
            }
            Msg::Notes(os::notify::Event::Call(r)) => {
                self.ringing(Some(*r));
                topic::VIEW
            }
            Msg::Notes(os::notify::Event::All(all, new)) => {
                // It rings for as long as its notification is there.
                st.notch.call.take_if(|c| !all.iter().any(|n| u64::from(n.id) == c.call.id));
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
                if self.twins && !self.guest {
                    os::notify::share(&all);
                }
                st.notes = all;
                let rings = self.st.notch.call.as_ref().map(|c| c.call.id);
                let fresh: Vec<_> = fresh.into_iter().filter(|n| rings != Some(n.id.into()) && !self.code_in(n)).collect();
                fresh.iter().for_each(|n| self.top_message(n.id));
                if self.st.cfg.alerts.in_pill && !self.quiet() {
                    for n in fresh.into_iter().rev() {
                        // The same said twice, by a program and by the phone.
                        let text = format!("{}\n{}", n.title, n.body);
                        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
                        self.said = (text, Instant::now());
                        if !again {
                            self.tell(n, now);
                        }
                    }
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
            Msg::Stats(s, top, report) => {
                self.measured(s, top, report);
                topic::STATS
            }
            Msg::Batteries(v) => {
                st.devices = v;
                self.top_devices();
                topic::POWER
            }
            Msg::Voice(c) => {
                self.call(c);
                topic::VOICE
            }
            Msg::InUse(v) => {
                self.recorded(v);
                topic::PRIVACY
            }
            Msg::Displays(d) => {
                st.displays = d;
                topic::VIEW
            }
            Msg::ChosenIcon(id, p) => {
                self.set(|c| drop(c.bar.icons.insert(id.clone(), p)));
                self.new_icon(&id);
                topic::ICONS
            }
            Msg::StartPicture(p) => {
                self.set(|c| c.bar.start_icon = p);
                topic::ALL
            }
            Msg::Shot(h, p) => {
                self.shot(h, p);
                0
            }
            Msg::ShotsDone => return self.shots_done(),
            Msg::Beside(c) => return self.beside_is(c),
            Msg::Levels(v) => return self.levels(v, now),
            Msg::Reader(id, wish) => return self.reader_wants(id, wish, now),
            Msg::Laid(what, at) => return self.laid(what, at, now),
            Msg::Dropped(files, at) => return self.dropped(files, at, now),
            Msg::Screenshot(file) => return self.screenshot(file, now),
            Msg::Agents(v) => {
                self.agents(v);
                topic::APPS | topic::PILL
            }
            Msg::Hotkey(id) => return self.hotkey(&id, now),
            Msg::Island(None) => return self.top_toggle(),
            Msg::Island(Some(t)) => return self.top_try(t),
            Msg::Idle(on) => {
                self.cards_idle(on);
                return;
            }
            Msg::CardPicture(n, file) => {
                self.card_picture(n, file);
                topic::VIEW
            }
            Msg::Said(s) => {
                self.said(s);
                topic::APPS
            }
            Msg::Downloads(r) => {
                self.downloads(r);
                topic::DOWNLOADS
            }
            Msg::Steam(s, games) => {
                (st.steam, st.games) = (s, games.or(st.games.take()));
                topic::DOWNLOADS | topic::VIEW
            }
            Msg::TrayRows(key, rows) => {
                // A program may have nothing to offer now.
                if !rows.is_empty() {
                    self.show(Some(What::Menu(Menu::Program(key, rows))), self.from, now);
                }
                return;
            }
            Msg::Events(v) => {
                st.events = v;
                topic::AGENDA | topic::PILL
            }
            Msg::Github(v) => {
                st.github = v;
                topic::GITHUB
            }
            Msg::Limits(all, found) => {
                if (&st.accounts, &st.found) == (&all, &found) {
                    return;
                }
                (st.accounts, st.found) = (all, found);
                self.limits();
                topic::LIMITS
            }
            Msg::Lyrics(key, found) => {
                self.sung(key, found);
                topic::MEDIA | topic::WORDS
            }
            Msg::Picked(hex) => {
                self.act(Act::Copy(hex), self.from, now);
                return;
            }
            Msg::WallpaperChanged => {
                st.look = os::util::system_look();
                self.motion.reduced = !self.st.look.animations;
                self.look();
                self.top.dirty = true;
                self.cards.dirty = true;
                topic::ALL
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                topic::VIEW | topic::WALL
            }
            Msg::Recent(v) => {
                st.recent = v;
                topic::SEARCH
            }
            Msg::Away(on) => {
                // Until now somebody was there.
                self.count_time(None);
                self.away = on;
                return;
            }
            Msg::Copied(k, p) => return self.copied(k, p),
            Msg::LockBase(b) => return self.lock_base(b),
            Msg::Reload => {
                match Config::reload(&config_file()) {
                    Some(new) => self.set(|c| *c = new),
                    // Or the next start would begin with nothing.
                    None => self.set(|_| {}),
                }
                return;
            }
            Msg::Arrange => return self.desk_do(crate::parts::desk::Do::Arrange, now),
            Msg::Quit(next) => {
                (self.quit, self.followed) = (true, next);
                return;
            }
            Msg::Show(w) => {
                let to = (self.open.as_ref() != Some(&w)).then_some(w);
                // Next to its own island, as after a click there.
                let start = to == Some(What::Start) && self.st.cfg.bar.start_at != smooth_core::config::StartAt::Pill;
                let own = match &to {
                    _ if start => Some(Island::Apps),
                    // It may be on the bar as a button of its own.
                    Some(What::Widget(i)) => Some(*i),
                    to => to.as_ref().and_then(overlay::panel_owner),
                };
                let of = |i: Island| self.pieces.iter().find(|p| p.island == Some(i)).map(|p| p.rect(now));
                let from = own.and_then(of).or_else(|| of(Island::Pill)).unwrap_or(self.from);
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
                // Whoever has a new icon there wants it to be seen.
                let there: Vec<String> = st.tray.iter().filter(|t| t.available()).map(|t| t.pin_key.clone()).collect();
                if st.cfg.bar.clone().tray_seen(&there) {
                    self.set(|c| drop(c.bar.tray_seen(&there)));
                }
                self.voice_look();
                topic::ALL
            }
            Msg::Tray(_) => return,
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() != q {
                    return;
                }
                st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                st.results.extend(v.iter().map(|f| search::file_hit(&q, f)));
                search::sort(&mut st.results);
                topic::SEARCH | topic::VIEW
            }
            Msg::Settings(v) => {
                st.tasks_of_windows = v;
                return;
            }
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
        if st.active != active && (!self.trial || self.guest) {
            self.near.keep_at = Some(now + crate::point::KEEP);
        }
        (st.wins, st.active, st.attention) = (list, active, attention.into_iter().collect());
        if !self.trial {
            // For the frames per second in the utility window.
            let pid = st.wins.iter().find(|w| w.hwnd == st.active).map_or(0, |w| w.pid);
            if std::mem::replace(&mut self.fronted, pid) != pid {
                os::frames::front(pid);
            }
        }
        if st.wins.iter().any(|w| w.hwnd == active) || self.open.is_none() {
            st.front = active;
        }
        // For the screen time. With no window in front, as over the desktop, the last one keeps counting, as on Windows.
        let front = st.owner.get(&st.active).filter(|id| !id.is_empty()).cloned();
        if front.is_some() && !self.guest {
            self.count_time(front);
        }
        self.browser_sized();
        self.tasks();
        if matches!(&self.open, Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            return self.show(None, self.from, now);
        }
        self.touch(topic::APPS);
        self.arrange(now);
    }
    /// The buttons of the bar: what is pinned, and what has windows.
    pub fn refresh(&mut self) {
        self.tasks();
        self.touch(topic::ALL);
    }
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
            (None, _) => {
                self.starts(id);
                os::apps::launch(id);
            }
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
            // With the icons further down, so that they are there before anybody scrolls to them.
            if w == What::Start {
                self.whole_list(&w, size);
            }
        }
        self.fetch();
    }
    /// Everything, premultiplied RGBA, as large as the window.
    pub fn paint(&mut self, now: Instant) {
        let k = self.scale;
        let (w, h) = ((self.screen.0 * k).round().max(1.0) as u32, (self.height * k).round().max(1.0) as u32);
        let up = self.up();
        self.glides(now);
        self.lives(now);
        if (self.px.get_mut().width(), self.px.get_mut().height()) != (w, h) {
            self.px = RefCell::new(Pixmap::new(w, h).expect("it has a size"));
            self.drawn = vec![(0, 0, w as i32, h as i32)];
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
        // The islands with their shadows and what leaps out of them, and the strip behind them.
        let whole = (0, 0, w as i32, h as i32);
        let mut drawn: Vec<Part> = vec![];
        if self.holds() {
            drawn.push(whole);
        } else {
            let strip = self.shelf(now).map(|s| s.0.offset(0.0, -up));
            // While it grows, its page is larger than the glass, and icons stand out of it.
            let one = |p: &Piece| {
                let (r, at, size) = (p.rect(now), p.on(now, p.page.size), p.page.size);
                let (x, y) = (r.x.min(at.0), r.y.min(at.1));
                rect(x, y, r.right().max(at.0 + size.0) - x, r.bottom().max(at.1 + size.1) - y).offset(0.0, -up).inset(-ABOVE - 8.0, -ABOVE - 8.0)
            };
            let all = self.pieces.iter().map(one).chain(self.pieces.iter().map(|p| self.spread(p, now).offset(0.0, -up).inset(-ABOVE - 8.0, -ABOVE - 8.0))).chain(strip);
            drawn.extend(all.filter_map(|r| {
                let r = r.scale(k);
                let (x, y) = ((r.x.floor() as i32).max(0), (r.y.floor() as i32).max(0));
                let (x2, y2) = ((r.right().ceil() as i32).min(whole.2), (r.bottom().ceil() as i32).min(whole.3));
                (x2 > x && y2 > y).then_some((x, y, x2 - x, y2 - y))
            }));
        }
        let before = std::mem::replace(&mut self.drawn, drawn);
        for r in &before {
            wipe(self.px.get_mut(), *r);
        }
        self.changed = before;
        let new: Vec<Part> = self.drawn.iter().filter(|p| !self.changed.contains(p)).copied().collect();
        self.changed.extend(new);
        let behind = match &self.behind {
            _ if self.live() => Backdrop::Live,
            Some(b) if !self.solid() => Backdrop::Wallpaper(b, (up * k).round() as i32),
            _ => Backdrop::Solid,
        };
        if let Some((r, c)) = self.shelf(now) {
            Painter::new(&self.px, &self.gfx.shared, k).fill(r.offset(0.0, -up), 0.0, c);
        }
        let inks: Vec<_> = self.pieces.iter().map(|p| self.ink(&p.what)).collect();
        let places: Vec<(Rect, f32)> = self.pieces.iter().map(|p| (self.spread(p, now).offset(0.0, -up), p.place[4].value(now))).collect();
        let px = self.px.get_mut();
        // On a strip of glass that ends right below them, their shadows would lie on the window beneath it.
        let flat = layout::split(&self.st) && self.life.shelf.value(now) > 0.5;
        for ((r, _), p) in places.iter().zip(&self.pieces) {
            if flat && matches!(p.what, What::Island(i) if i != Island::Apps) {
                continue;
            }
            self.shadow.paint(px, r.scale(k));
        }
        for ((p, (r, q)), ink) in self.pieces.iter().zip(&places).zip(&inks) {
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
            glass::body(px, r.scale(k), q * k, &behind, ink, 0.0, &layers);
        }
        let p = Painter::new(&self.px, &self.gfx.shared, k);
        for ((r, q), one) in places.iter().zip(&self.pieces) {
            glass::rim(&p, *r, *q, &self.ink(&one.what));
        }
        if let Some((n, r, q)) = self.hover.filter(|h| h.0 < self.pieces.len() && !self.lensed(&self.pieces[h.0])) {
            let at = self.pieces[n].on(now, self.pieces[n].page.size);
            p.fill(r.offset(at.0, at.1 - up), q, self.ink(&self.pieces[n].what).glow);
        }
        if let Some((n, s)) = self.focused() {
            let at = self.pieces[n].on(now, self.pieces[n].page.size);
            let ink = self.ink(&self.pieces[n].what);
            p.stroke(s.r.offset(at.0, at.1 - up).inset(-2.0, -2.0), s.glow.unwrap_or(10.0) + 2.0, 2.0, ink.accent);
        }
        for (n, one) in self.pieces.iter().enumerate().filter(|(_, p)| matches!(p.what, What::Island(_))) {
            let at = one.on(now, one.page.size);
            self.alive(&p, n, (at.0, at.1 - up), now);
        }
        self.held(&p, up);
        drop(p);
        for p in &mut self.pieces {
            if p.come.at(now) >= 1.0 {
                p.was = None;
            }
        }
        self.calm(now);
    }

    /// Where the pointer is on the screen.
    pub fn at(&self) -> (f32, f32) {
        let (x, y) = self.pointer.unwrap_or_default();
        (x, y + self.up())
    }
    /// What is at a point of the window, the topmost first, and where on its page.
    pub fn hit(&self, (x, y): (f32, f32)) -> Option<(usize, Option<Spot>)> {
        let now = Instant::now();
        let y = y + self.up();
        let n = self.pieces.iter().rposition(|p| !matches!(p.what, What::Tip(_)) && p.rect(now).contains(x, y))?;
        let p = &self.pieces[n];
        let at = p.on(now, p.page.size);
        Some((n, p.page.out.spots.iter().rev().find(|s| s.r.contains(x - at.0, y - at.1)).cloned()))
    }
    /// The pointer is somewhere, or something else is under it now.
    fn point(&mut self) {
        let hit = self.pointer.and_then(|p| self.hit(p));
        let hover = hit.and_then(|(n, s)| s.and_then(|s| Some((n, s.r, s.glow?))));
        self.fresh |= hover != self.hover;
        self.hover = hover;
    }
    /// Returns whether anything looks different.
    pub fn moved(&mut self, to: Option<(f32, f32)>) -> bool {
        self.pointer = to;
        let now = Instant::now();
        self.edge(now);
        let lens = self.lens_x();
        if let (Some((slide, r)), Some((x, _))) = (self.grab.clone(), to) {
            self.slide(&slide, ((x - r.x) / r.w).clamp(0.0, 1.0));
            return true;
        }
        let at = self.at();
        if let (Some(f), Some(_)) = (self.marks, to) {
            self.caret_to(f, at.0, true);
            return true;
        }
        if self.pulls.is_some() && to.is_some() {
            return self.pull_bar(now);
        }
        if to.is_none() {
            self.lens_off(now);
        } else if self.drags(at, now) {
            return true;
        }
        let before = self.hover;
        self.point();
        let on = self.pointer.and_then(|p| self.hit(p)).is_some_and(|(n, _)| self.pieces[n].island == Some(Island::Pill) || self.pieces[n].what == What::Note);
        self.note_hold(on && self.st.toast.is_some(), Instant::now());
        let hit = self.pointer.and_then(|p| self.hit(p)).map(|(n, s)| (n, self.open.as_ref() == Some(&self.pieces[n].what), s.map(|s| (s.act, s.label))));
        let other = self.pointed(hit, now);
        // The icons of the dock follow the pointer at every step, not only from one to the next.
        self.hover != before || other || self.lens_x() != lens || self.moves(now)
    }
    /// What the pointer rests on: what a click does, its name, where that is on the screen, and whether it is on the bar.
    pub fn under(&self) -> Option<(Act, Option<String>, Rect, bool)> {
        let now = Instant::now();
        let (n, s) = self.hit(self.pointer?)?;
        let s = s?;
        let p = &self.pieces[n];
        let at = p.on(now, p.page.size);
        Some((s.act, s.tip, s.r.offset(at.0, at.1), matches!(p.what, What::Island(_))))
    }
    pub fn hand(&self) -> bool {
        self.hover.is_some()
    }
    /// Louder by so many steps of the wheel.
    pub fn louder(&mut self, steps: f32, now: Instant) {
        self.turned += steps * 2.0;
        let whole = self.turned.trunc();
        if whole != 0.0 {
            self.turned -= whole;
            let s = &mut self.st;
            s.sound.volume = ((s.sound.volume + whole * 0.02).clamp(0.0, 1.0) * 100.0).round() / 100.0;
            // Where it is to be, not how far: of many of these only the last has to be done, and the sound keeps up with the hand.
            let _ = self.sound.send(os::audio::Cmd::Volume(s.sound.volume));
            self.loud_at = Some(now);
            s.volume_until = Some(now + Duration::from_millis(1500));
            self.touch(topic::SOUND | topic::PILL);
            self.arrange(now);
        }
    }
    /// The wheel was turned, by so many of its steps: louder over the pill and the clock, and further in a list.
    /// `by_hand`: it follows a finger, and is where that is. The steps of a wheel are far apart, and the list glides there.
    /// `inverted`: the system turned it around, for lists.
    pub fn wheel(&mut self, steps: f32, by_hand: bool, inverted: bool, now: Instant) {
        let Some((n, spot)) = self.pointer.and_then(|p| self.hit(p)) else { return };
        if let Some(Act::Tray(k)) = spot.map(|s| s.act) {
            // The programs count upwards.
            let steps = if inverted { steps } else { -steps };
            if let Some(t) = self.st.tray.get(k) {
                os::tray::scroll(t, steps);
            }
            return;
        }
        let p = &self.pieces[n];
        if matches!(p.what, What::Island(Island::Pill | Island::Status)) {
            // A finger moves on without meaning to, and further than a wheel does.
            let up = if inverted { steps } else { -steps };
            self.louder(if by_hand { up * 0.4 } else { up }, now);
            return;
        }
        let Some((r, all)) = p.page.out.body else { return };
        let to = (self.glide.target() + steps * NOTCH).clamp(0.0, (all - r.h).max(0.0));
        if to != self.glide.target() {
            self.glide.go(now, to, self.motion.follow().filter(|_| !by_hand));
            self.turning = Some(now + Duration::from_millis(120));
        }
    }
    pub fn turning_now(&mut self, now: Instant) {
        self.turning = Some(now + Duration::from_millis(120));
    }
    /// It is there at once.
    pub fn scrolled_to(&mut self, to: f32) {
        self.scroll = to;
        self.glide.set(to);
    }
    /// The list of the open panel as far down as it is by now. Only its page is painted for that.
    pub fn glides(&mut self, now: Instant) {
        let to = self.glide.value(now);
        if to == self.scroll {
            return;
        }
        let Some(n) = self.pieces.iter().position(|p| self.open.as_ref() == Some(&p.what)) else { return self.scrolled_to(0.0) };
        let Some((r, all)) = self.pieces[n].page.out.body else { return };
        // Whole pixels: letters stay as sharp as they are at rest.
        let to = ((to.clamp(0.0, (all - r.h).max(0.0)) * self.scale).round() / self.scale).max(0.0);
        if (to - self.scroll).abs() * self.scale < 0.5 {
            if self.glide.settled(now) {
                self.glide.set(self.scroll);
            }
            return;
        }
        self.scroll = to;
        let (what, size) = (self.pieces[n].what.clone(), self.pieces[n].page.size);
        if self.long.as_ref().is_none_or(|l| l.what != what) {
            let own = self.ink(&what);
            let was = std::mem::replace(&mut self.st.pal, own);
            self.long = self.whole_list(&what, size);
            self.st.pal = was;
            self.fetch();
        }
        match self.long.take() {
            Some(l) => {
                let none = Pixmap::new(1, 1).expect("it has a size");
                let mut px = std::mem::replace(&mut self.pieces[n].page.px, none);
                let out = self.slip(&mut px, &l);
                let px = RefCell::new(px);
                render::scroll_bar(&mut Painter::new(&px, &self.gfx.shared, self.scale), &out, self.scroll, self.ink(&what).faint);
                (self.pieces[n].page.px, self.pieces[n].page.out) = (px.into_inner(), out);
                self.long = Some(l);
            }
            // Too long to be kept.
            None => self.pieces[n].page = self.page(&what, size),
        }
        self.point();
    }
    fn whole_list(&self, what: &What, size: (f32, f32)) -> Option<Long> {
        let k = self.scale;
        let sheet = |w: f32, h: f32| Pixmap::new((w * k).ceil().max(1.0) as u32, (h * k).ceil().max(1.0) as u32).map(RefCell::new);
        let front = sheet(size.0, size.1)?;
        let mut p = Painter::new(&front, &self.gfx.shared, k);
        let mut out = Out::default();
        p.inner(rect(0.0, 0.0, size.0, size.1), |p| out = render::front(p, &self.st, self.ctx(), what, true));
        drop(p);
        let (r, all) = out.body?;
        if all * k > 12000.0 || !out.thumbs.is_empty() {
            return None;
        }
        // Between the same pixels as in the panel.
        let part = |v: f32| (v * k).fract() / k;
        let list = sheet(r.w + 1.0, all + 1.0)?;
        let mut p = Painter::new(&list, &self.gfx.shared, k);
        let mut inside = vec![];
        p.inner(rect(part(r.x), part(r.y), r.w, all), |p| inside = render::list(p, &self.st, self.ctx(), what, true));
        drop(p);
        Some(Long { what: what.clone(), list: list.into_inner(), inside, front: front.into_inner(), out })
    }
    /// The page with its list where that is by now.
    fn slip(&self, px: &mut Pixmap, l: &Long) -> Out {
        let k = self.scale;
        let mut out = l.out.clone();
        let Some((r, all)) = out.body else { return out };
        let to = self.scroll.min((all - r.h).max(0.0));
        let (x, y) = ((r.x * k).floor() as usize, (r.y * k).floor() as usize);
        let (w, h) = (((r.w * k).ceil() as usize).min(px.width() as usize - x).min(l.list.width() as usize), ((r.h * k).round() as usize).min(px.height() as usize - y));
        let (wide, long, from) = (px.width() as usize, l.list.width() as usize, (to * k).round() as usize);
        for row in 0..h {
            let at = ((y + row) * wide + x) * 4..((y + row) * wide + x + w) * 4;
            let line = &mut px.data_mut()[at.clone()];
            line.copy_from_slice(&l.front.data()[at]);
            let Some(over) = l.list.data().get((from + row) * long * 4..((from + row) * long + w) * 4) else { continue };
            for (to, c) in line.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0) {
                match c[3] {
                    0 => {}
                    255 => *to = *c,
                    a => {
                        for i in 0..4 {
                            to[i] = (c[i] as u32 + (to[i] as u32 * (255 - a as u32) + 127) / 255).min(255) as u8;
                        }
                    }
                }
            }
        }
        render::seen(&mut out, &l.inside, r, to);
        out
    }
    pub fn released(&mut self, middle: bool, now: Instant) {
        if self.marks.take().is_some() | self.pulls.take().is_some() {
            return;
        }
        match self.grab.take() {
            Some((Slide::Seek, _)) => self.seek(),
            // While it is moved, nothing is written down.
            Some(_) => self.keep(),
            None => self.let_go(middle, now),
        }
    }
    /// Whether a list at this point can go up and down.
    pub fn scrolls_at(&self, at: (f32, f32)) -> bool {
        self.hit(at).is_some_and(|(n, _)| self.pieces[n].page.out.body.is_some_and(|(r, all)| all > r.h))
    }
    pub fn scroll_by(&mut self, by: f32, now: Instant) {
        self.wheel(by / NOTCH, true, false, now);
    }
    pub fn seek(&self) {
        if let Some(t) = &self.st.track {
            let _ = self.media.send(os::media::Cmd::Seek(t.position));
        }
    }
    /// Say yes or no to a call. `false`: its program does not let anybody do that.
    pub fn answer(&self, id: u64, yes: bool) -> bool {
        self.notes.as_ref().is_some_and(|n| os::calls::answer(n, id, yes))
    }
    pub fn pressed(&mut self, right: bool, now: Instant) {
        let Some(at) = self.pointer else { return };
        self.fresh |= self.focus.take().is_some();
        if !right && self.pull_bar(now) {
            return;
        }
        let hit = self.hit(at);
        if self.over.is_some() && !hit.as_ref().is_some_and(|(n, _)| matches!(self.pieces[*n].what, What::Menu(_))) {
            // Next to a menu: only that goes.
            self.over = None;
            return self.arrange(now);
        }
        let Some((n, spot)) = hit else { return };
        if self.open.as_ref() == Some(&self.pieces[n].what) {
            // Somebody uses it, so it stays.
            self.near.soft = false;
        }
        if self.near.tip.take().is_some() {
            self.arrange(now);
        }
        self.near.hush(spot.as_ref().map(|s| &s.act));
        let Some(s) = spot else {
            if right && matches!(self.pieces[n].what, What::Island(_)) {
                self.act(Act::Open(What::Menu(Menu::Bar)), self.from, now);
            }
            return;
        };
        let page = self.pieces[n].on(now, self.pieces[n].page.size);
        let r = s.r.offset(page.0, page.1);
        if let (Act::Slide(slide), false) = (&s.act, right) {
            self.grab = Some((slide.clone(), r));
            self.slide(slide, ((at.0 - r.x) / r.w).clamp(0.0, 1.0));
            return;
        }
        // The rest happens when the button is let go: it may become a drag.
        let at = self.at();
        if let (Act::Field(f), false) = (&s.act, right) {
            // The caret goes where the pointer is, and from there on text can be marked.
            let f = *f;
            self.act(s.act.clone(), r, now);
            self.marks = Some(f);
            return self.caret_to(f, at.0, self.shift);
        }
        self.hold(n, s, r, at, right, now);
    }
    pub fn slide(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.sound.send(os::audio::Cmd::ToggleMute);
                    self.st.sound.muted = false;
                }
                self.st.sound.volume = v;
                let _ = self.sound.send(os::audio::Cmd::Volume(v));
            }
            Slide::App(exe) => {
                let own = || self.sound.send(os::audio::Cmd::SessionMute(exe.clone(), false));
                if v > 0.0 && self.st.sound.sessions.iter().any(|x| x.exe == *exe && x.muted) {
                    let _ = own();
                }
                self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe).for_each(|x| (x.volume, x.muted) = (v, x.muted && v <= 0.0));
                let _ = self.sound.send(os::audio::Cmd::Session(exe.clone(), v));
            }
            Slide::Brightness(m) => {
                self.st.screens.iter_mut().filter(|x| x.monitor == *m).for_each(|x| x.level = v);
                os::power::wish_brightness(if *m == 0 { self.lamp } else { *m }, v);
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                }
            }
            Slide::Voice => self.call_volume(v),
            Slide::Tint => return self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::Shelf => return self.set(|c| c.bar.shelf_strength = 0.15 + 0.85 * v),
            Slide::ShelfTint => return self.set(|c| c.bar.shelf_tint = v),
            Slide::Shadow => return self.set(|c| c.look.shadow_strength = 1.5 * v),
            Slide::Notch => {
                let (least, most) = smooth_core::notch::Notch::SIZE;
                return self.set(|c| c.notch.size = ((least + (most - least) * v) * 20.0).round() / 20.0);
            }
            Slide::IconSize => return self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
        self.touch(topic::SOUND | topic::POWER | topic::MEDIA);
        self.arrange(Instant::now());
    }
    /// Write down what is set.
    fn keep(&mut self) {
        if !self.trial || self.guest {
            let _ = self.st.cfg.save(&config_file());
            self.kept_at = written();
        }
    }
    /// Another bar has written down something else.
    fn agree(&mut self) {
        let is = written();
        if !self.twins || self.grab.is_some() || is == self.kept_at {
            return;
        }
        if self.kept_at.replace(is.unwrap_or(std::time::UNIX_EPOCH)).is_none() {
            return;
        }
        if let Some(new) = Config::reload(&config_file()) {
            // Not written again, or they would go on for ever.
            let was = (std::mem::replace(&mut self.trial, true), std::mem::replace(&mut self.guest, false));
            self.set(|c| *c = new);
            (self.trial, self.guest) = was;
        }
    }
    /// Change what is set, and keep it.
    pub fn set(&mut self, change: impl FnOnce(&mut Config)) {
        let town = self.st.cfg.weather.town.clone();
        let words = self.st.cfg.general.language.clone();
        let keys = |c: &Config| (c.general.win_key, c.general.alt_tab, c.general.clips_key);
        let had = keys(&self.st.cfg);
        change(&mut self.st.cfg);
        if keys(&self.st.cfg) != had && self.in_place && !self.guest && !self.trial {
            os::keys::allow(crate::point::wanted(&self.st.cfg.general));
        }
        if self.guest && !self.st.cfg.general.replace_taskbar {
            self.st.cfg.general.replace_taskbar = true;
            std::thread::spawn(|| os::serve::show("quit"));
        }
        if self.in_place && !self.trial && !self.st.cfg.general.replace_taskbar {
            // The panels of Plasma come back, and this ends. The next time it is asked to replace them it does so again.
            self.st.cfg.general.replace_taskbar = true;
            (self.post)(Msg::Quit(false));
        }
        self.st.cfg.repair();
        if self.grab.is_none() {
            self.keep();
        }
        if self.st.cfg.weather.town != town {
            (self.st.weather, self.weather_at) = (None, Some(Instant::now()));
            self.st.towns.clear();
        }
        if self.st.cfg.general.language != words {
            self.language();
        }
        self.refit();
        self.colours();
        self.top.dirty = true;
        self.cards.dirty = true;
        self.lock_changed();
        self.icons_wish();
        os::apps::prefer(&self.st.cfg.look.icons);
        self.downloads_wanted();
        self.arrange(Instant::now());
    }
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    pub fn types(&self) -> bool {
        self.st.field.is_some_and(|f| f != Field::Desk) || self.switches()
    }
    pub fn show(&mut self, w: Option<What>, from: Rect, now: Instant) {
        self.over = None;
        self.focus = None;
        self.keep_note(true);
        self.near.soft = false;
        self.near.tip = None;
        if w != Some(What::Switcher) && self.open == Some(What::Switcher) {
            self.st.switch.clear();
        }
        if matches!(self.open, Some(What::Welcome(_))) && !matches!(w, Some(What::Welcome(_))) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        self.leave_field();
        self.from = from;
        self.st.start_folder = None;
        let post = self.post.clone();
        match w {
            Some(What::Start | What::Home) => drop(std::thread::spawn(move || post(Msg::Recent(os::apps::recent(6))))),
            Some(What::Settings(_)) if self.st.wallpapers.is_empty() => drop(std::thread::spawn(move || post(Msg::Wallpapers(os::wallpaper::choices(60))))),
            _ => {}
        }
        if self.open != w {
            self.scrolled_to(0.0);
        }
        if matches!(w, Some(What::Settings(_))) {
            self.st.lock_source = os::lockscreen::source();
        }
        self.st.field = (w == Some(What::Start)).then_some(Field::Search);
        self.st.drafts.clear();
        self.st.results.clear();
        if w.is_none() && self.open.is_some() {
            self.tidy_at = Some(now + Duration::from_secs(4));
        }
        self.open = w;
        if self.open == Some(What::Start) {
            self.look_at_face();
        }
        if self.open == Some(What::Clips) {
            self.open_clips();
        }
        self.opened();
        self.shoot();
        self.arrange(now);
    }
    pub fn act(&mut self, a: Act, from: Rect, now: Instant) {
        use os::{audio, net};
        // A menu goes when something of it was chosen. What can be switched on and off in one stays in sight.
        if !matches!(a, Act::Set(_)) && self.over.take().is_some() {
            self.arrange(now);
        }
        if let Some(close) = self.day_act(&a) {
            if close {
                self.show(None, from, now);
            }
            self.touch(topic::VIEW | topic::EDIT | topic::LISTS | topic::AGENDA | topic::PILL | topic::SCREEN);
            return self.arrange(now);
        }
        if let Some(close) = self.tool_act(&a, from, now) {
            if close {
                self.show(None, from, now);
            }
            self.touch(topic::VIEW | topic::EDIT | topic::STATS | topic::APPS);
            return self.arrange(now);
        }
        let st = &mut self.st;
        let (mut close, mut what) = (false, topic::VIEW | topic::EDIT);
        match a {
            Act::Open(What::Menu(m)) | Act::Toggle(What::Menu(m)) => {
                let (x, y) = self.pointer.unwrap_or_default();
                let at = rect(x, y + self.up(), 0.0, 0.0);
                // On a panel it lies on top of that, and the panel stays.
                if self.open.as_ref().is_some_and(|w| !matches!(w, What::Menu(_) | What::Switcher)) && !self.near.soft {
                    self.near.tip = None;
                    self.over = Some((What::Menu(m), at));
                    return self.arrange(now);
                }
                return self.show(Some(What::Menu(m)), at, now);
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
            Act::Desk(d) => return self.desk_do(d, now),
            Act::Notch(d) => {
                self.top_do(d);
                return;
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
                self.starts(&id);
                self.was_used(&id);
                os::apps::launch(&id);
                close = true;
            }
            Act::Url(u) if u.starts_with("ms-settings:windowsupdate") || u.starts_with("ms-settings:appsfeatures") => {
                os::apps::run("plasma-discover", vec!["--mode".into(), if u.contains("update") { "Update" } else { "Installed" }.into()]);
                close = true;
            }
            // The utility window has pages of its own for the settings of the system.
            Act::Url(u) | Act::Setting(u) if crate::controls::page(&u).is_some_and(os::apps::control) => close = true,
            Act::Url(u) | Act::Setting(u) if u.starts_with("ms-settings") || u.starts_with("kcm_") => {
                // Something only Plasma has, or the bar is installed without the utility.
                os::apps::settings(if u.starts_with("kcm_") { &u } else { "" });
                close = true;
            }
            Act::Url(u) if u == "services.msc" || u == "taskmgr.exe" => {
                os::apps::launch("org.kde.plasma-systemmonitor");
                close = true;
            }
            Act::Url(u) if u == "windowsdefender:" => {
                os::apps::settings("kcm_firewall");
                close = true;
            }
            Act::Url(u) if u.starts_with("ms-screenclip:") => {
                os::apps::screenshot();
                close = true;
            }
            Act::Url(u) => {
                os::apps::open(&u);
                close = true;
            }
            Act::Reveal(u) => {
                std::thread::spawn(move || os::apps::reveal(&u));
                close = true;
            }
            Act::Setting(_) => {
                os::apps::settings("");
                close = true;
            }
            Act::Tab(t) => st.tab = t,
            Act::Day(d) => st.day = d,
            Act::Month => st.month ^= true,
            Act::Mixer => st.mixer ^= true,
            Act::Field(f) => self.into_field(f),
            Act::Submit(f) => {
                if !self.submit(f) {
                    self.enter(now);
                }
                return;
            }
            Act::ShowDesktop => {
                self.orders.push(Order::Desktop);
                close = true;
            }
            Act::Result(n) => {
                let Some(h) = st.results.get(n) else { return };
                let a = h.act.clone();
                return self.act(a, from, now);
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
                st.sound.sessions.iter_mut().filter(|x| x.exe == exe).for_each(|x| x.muted = on);
                what |= topic::SOUND;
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
                let note = st.notes.iter().find(|n| n.id == id).or(st.toast.as_ref().map(|t| &t.note));
                // Its program has nothing in mind for a click, but there is a file.
                if let Some(smooth_core::toast::Click::Open(f)) = note.and_then(|n| n.click.clone()) {
                    os::apps::open(&f);
                    self.dismiss(id, now);
                    self.show(None, self.from, now);
                    return;
                }
                let (sender, told) = (note.map(|n| st.sender(n)), note.is_some_and(|n| n.click.is_some()));
                if let Some(to) = self.notes.as_ref().filter(|_| told) {
                    let _ = to.send(os::notify::Cmd::Press(id));
                }
                self.dismiss(id, now);
                if let Some(app) = sender.filter(|a| !a.is_empty()) {
                    match self.st.windows_on(&app, 0).first().map(|w| w.hwnd) {
                        Some(h) => self.orders.push(Order::Activate(h)),
                        // It opens whatever it wants to by itself.
                        None if told => {}
                        None => os::apps::launch(&app),
                    }
                }
                close = true;
            }
            Act::NoteButton(id, n) => {
                if let Some(to) = &self.notes {
                    let _ = to.send(os::notify::Cmd::Button(id, n));
                }
                self.dismiss(id, now);
                close = true;
                what |= topic::NOTES | topic::PILL;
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
            Act::Paste(_) => {
                self.clip_act(&a, now);
                return;
            }
            Act::StashCopy(_) | Act::StashPin(_) | Act::StashDelete(_) | Act::StashClear | Act::Sort(_) => {
                close = self.clip_act(&a, now) || matches!(self.open, Some(What::Menu(_)));
                what |= topic::LISTS;
            }
            Act::Edit(p) => {
                os::apps::run("spectacle", vec!["--edit-existing".into(), p]);
                close = true;
            }
            Act::Awake => {
                self.keep_awake(self.awake.is_none());
                what |= topic::ALL;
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
        if self.st.field.is_some_and(|f| self.submit(f)) {
            return;
        }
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
        if self.switches() {
            return self.switch_key(name, text, now);
        }
        if self.open == Some(What::Clips) && name != "Escape" && self.clips_key(name, now) {
            return;
        }
        if self.ctrl && name == "v" && self.st.field.is_some() {
            let text = self.board.as_ref().and_then(|b| b.text());
            return self.key("", text.map(|t| t.replace(['\n', '\r', '\t'], " ")).as_deref(), now);
        }
        if self.reach(name, text, now) {
            return;
        }
        match name {
            "Escape" => return self.escape(now),
            "Return" | "KP_Enter" => return self.enter(now),
            _ => {}
        }
        let Some(f) = self.st.field else { return };
        let many = self.st.results.len();
        let (ctrl, shift) = (self.ctrl, self.shift);
        if ctrl && matches!(name, "c" | "x") {
            // What nobody is to see is not to be copied either.
            let b = self.st.drafts.entry(f).or_default();
            let s = if f == Field::WifiPassword { String::new() } else { b.selected() };
            if name == "x" && !s.is_empty() {
                b.delete(Move::Left);
            }
            if !s.is_empty() {
                self.copy(&s);
            }
            self.edited(f, now);
            return;
        }
        let b = self.st.drafts.entry(f).or_default();
        match name {
            "a" if ctrl => b.select_all(),
            "Down" if many > 0 => self.st.selected = (self.st.selected + 1) % many,
            "Up" if many > 0 => self.st.selected = (self.st.selected + many - 1) % many,
            "Left" => b.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            "Right" => b.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            "Home" => b.go(Move::Start, shift),
            "End" => b.go(Move::End, shift),
            "BackSpace" => b.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            "Delete" => b.delete(if ctrl { Move::WordRight } else { Move::Right }),
            _ if ctrl && !name.is_empty() => return,
            _ => match text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                Some(t) => b.insert(t),
                None => return,
            },
        }
        if matches!(name, "Down" | "Up") {
            self.touch(topic::EDIT | topic::SEARCH | topic::VIEW);
            return self.arrange(now);
        }
        self.edited(f, now);
    }
    /// Somebody turns to another window. The settings stay, so that what they do can be seen.
    pub fn left(&mut self, now: Instant) {
        if !matches!(self.open, Some(What::Settings(_))) {
            return self.show(None, rect(0.0, 0.0, 0.0, 0.0), now);
        }
        self.over = None;
        self.leave_field();
        self.touch(topic::EDIT | topic::VIEW);
        self.arrange(now);
    }
    /// First what was typed goes, then the folder that is open, and only then the panel.
    fn escape(&mut self, now: Instant) {
        if self.over.take().is_some() {
            return self.arrange(now);
        }
        match self.st.field {
            Some(f) if matches!(f, Field::Search | Field::Filter | Field::Clips | Field::Setting | Field::Tasks) && !self.st.draft(f).is_empty() => {
                self.st.drafts.remove(&f);
                self.edited(f, now);
            }
            Some(Field::FolderName) => {
                // It keeps the one it had.
                self.st.naming_folder = None;
                self.leave_field();
                self.touch(topic::ALL);
                self.arrange(now);
            }
            _ if self.st.start_folder.is_some() && self.open == Some(What::Start) => {
                self.show_folder(None);
                self.touch(topic::ALL);
                self.arrange(now);
            }
            _ => self.show(None, self.from, now),
        }
    }
    /// Something else is written there now.
    pub fn edited(&mut self, f: Field, now: Instant) {
        if f == Field::Town {
            self.towns_at = Some(now + Duration::from_millis(400));
        }
        if f == Field::Clips {
            self.first_clip();
        }
        if f == Field::Search {
            let q = self.st.draft(Field::Search).trim().to_string();
            // The files that still fit stay until those for the new words are there, so that the panel does not shrink
            // and grow again with every letter.
            let mut files = std::mem::take(&mut self.st.results);
            files.retain(|h| q.chars().count() >= 2 && smooth_core::search::score(&q, &h.title).is_some());
            self.st.results = search::refresh(&self.st, &q, &files);
            self.st.selected = 0;
            self.look_for_files(q);
        }
        self.touch(topic::EDIT | topic::SEARCH | topic::VIEW);
        self.arrange(now);
    }
    /// Somebody may have chosen another picture since.
    fn look_at_face(&mut self) {
        let is = os::apps::own_face();
        if is == self.face_of {
            return;
        }
        self.st.own_face = is.as_ref().map(|f| format!("{}{}", crate::icons::FACE, f.0));
        if let Some(k) = &self.st.own_face {
            self.st.icons.borrow_mut().remove(k);
            self.asked.remove(k);
        }
        self.face_of = is;
    }
    /// They come a little later than everything else that is found.
    fn look_for_files(&self, q: String) {
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let turn = LAST.fetch_add(1, SeqCst) + 1;
        if q.chars().count() < 2 || !self.st.cfg.search.files {
            return;
        }
        let post = self.post.clone();
        std::thread::spawn(move || {
            // Not for each letter of somebody who types fast.
            std::thread::sleep(Duration::from_millis(120));
            if LAST.load(SeqCst) == turn {
                let found = os::files::search(&q, 8);
                if LAST.load(SeqCst) == turn {
                    post(Msg::Files(q, found));
                }
            }
        });
    }
    /// Say when a limit of an assistant is nearly used up, and when it is back.
    fn limits(&mut self) {
        use smooth_core::config::Seat;
        use smooth_core::i18n::tr;
        use smooth_core::usage::{self, Turn};
        let now = os::util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if !self.st.cfg.ai.warn || self.quiet() {
            return;
        }
        for (name, t, w) in news {
            let what = crate::views::widgets::window_name(&w);
            let used = crate::views::bar::limit(&self.st.cfg.ai, w.used);
            match t {
                Turn::NearlyOut if w.resets_at > now => {
                    let back = tr("resets in {}").replace("{}", &smooth_core::i18n::span(w.resets_at - now));
                    self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {used}, {back}"));
                }
                Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {used}")),
                Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
            }
        }
    }
}
