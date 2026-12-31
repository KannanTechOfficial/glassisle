//! What the views and the state have from the parts of the shell that are made for Windows only. The same as there, word for word:
//! a view that needs something else of them does not compile here, so the two cannot drift apart unnoticed.

pub mod desk {
    use crate::state::*;
    use crate::ui::{Ctx, Out, Ui};
    use crate::views::desk::{self as view, Card};
    use smooth_compose::Bitmap;
    use smooth_core::desk::{self, CardSize, CardStyle, Kind};
    use smooth_core::{rect, Rect};
    use smooth_platform::Result;

    /// What can be done with a card.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Do {
        Arrange,
        Done,
        Add(Kind),
        Remove(usize),
        Size(usize, CardSize),
        Style(usize, CardStyle),
        Seconds(usize),
        /// Type into a note.
        Write(usize),
        /// Another picture.
        Choose(usize),
        /// Folders: a new one with a name and these apps, more of them, one less, one to the front, and another name.
        NewFolder(String, Vec<String>),
        Put(usize, Vec<String>),
        Take(usize, String),
        First(usize, String),
        Rename(usize),
        /// Sleep at once; the others are asked for twice.
        Session(usize, Session),
    }

    /// What the cards need to know to be painted. Part of the state.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DeskState {
        /// The note that is being typed into.
        pub writing: Option<usize>,
        pub arranging: bool,
        /// The one moved last; the arrow keys go on with it.
        pub chosen: Option<usize>,
        /// Clicked once.
        pub asked: Option<(usize, Session)>,
        /// Something is being held over this folder, which would keep it.
        pub over: Option<usize>,
        /// Folders in which something is moving.
        pub play: Vec<Play>,
        /// This one is open: its icon has become the window, until that is back.
        pub open: Option<usize>,
        /// How much of its cell an icon of Windows takes; 0 while nobody knows.
        pub icon: f32,
    }

    /// A folder that is as large as an icon, on its way.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Play {
        pub n: usize,
        /// Swollen, because something is held over it: 0 to 1.
        pub grow: f32,
        /// How far the last app is on its way to its place.
        pub land: Option<f32>,
    }

    impl Play {
        /// One step of `dt` seconds. `over`: something is held over it. `false` once it has come to rest.
        fn step(&mut self, dt: f32, over: bool, landing: f32) -> bool {
            let to = if over { 1.0 } else { 0.0 };
            self.grow += (to - self.grow) * (1.0 - (-dt * 20.0).exp());
            if (self.grow - to).abs() < 0.01 {
                self.grow = to;
            }
            self.land = self.land.map(|l| l + dt / landing.max(0.001)).filter(|l| *l < 1.0);
            self.grow != to || self.land.is_some()
        }
    }

    /// Pixels for one unit of a card.
    pub fn unit_of(area: Rect, scale: f32) -> f32 {
        desk::unit(area.w, area.h, scale)
    }

    fn whole(r: Rect) -> Rect {
        rect(r.x.round(), r.y.round(), r.w.round().max(1.0), r.h.round().max(1.0))
    }

    /// Paint one card off the screen, glass included. `wall`: the small blurred wallpaper of its screen, and that screen.
    pub fn paint(gfx: &smooth_compose::Gfx, st: &State, card: &Card, r: Rect, unit: f32, wall: Option<(&Bitmap, Rect)>, arranging: bool) -> Result<(Vec<u8>, Out)> {
        let mut out = Out::default();
        let ctx = Ctx { apps: 0, monitor: 0, w: desk::MEANT.0, h: desk::MEANT.1 };
        let bgra = gfx.offscreen(r.w as u32, r.h as u32, unit, |p| {
            let behind = wall.map(|(b, all)| (b, rect((all.x - r.x) / unit, (all.y - r.y) / unit, all.w / unit, all.h / unit)));
            view::ground(p, &card.palette(st), card.item.style, view::glass_of(st, card, p.area()), behind);
            let mut ui = Ui::new(p, st, ctx);
            view::draw(&mut ui, card);
            out = ui.out;
            if arranging {
                view::grips(p, &st.pal, st.desk.chosen == Some(card.n));
            }
        })?;
        Ok((bgra, out))
    }

    /// Where the strip with what can be added goes, and how large one unit of it is. At the top, above the title; on a small
    /// screen it gets a little smaller, but never too small to read.
    pub fn strip_place(area: Rect, scale: f32) -> (Rect, f32) {
        let unit = (scale * desk::factor(area.w / scale, area.h / scale).clamp(0.8, 1.25)).min(area.w / (view::TOOLS.0 + 40.0));
        let (w, h) = (view::TOOLS.0 * unit, view::TOOLS.1 * unit);
        (whole(rect(area.cx() - w / 2.0, area.y + 20.0 * unit, w, h)), unit)
    }

    /// Paint what can be added, and the way out.
    pub fn strip(gfx: &smooth_compose::Gfx, st: &State, r: Rect, unit: f32) -> Result<(Vec<u8>, Out)> {
        let mut out = Out::default();
        let bgra = gfx.offscreen(r.w as u32, r.h as u32, unit, |p| {
            p.fill(p.area(), 22.0, st.pal.solid);
            p.stroke(p.area(), 22.0, 1.0, st.pal.rim);
            let mut ui = Ui::new(p, st, Ctx { apps: 0, monitor: 0, w: desk::MEANT.0, h: desk::MEANT.1 });
            view::tools(&mut ui);
            out = ui.out;
        })?;
        Ok((bgra, out))
    }
}

pub mod notch {
    use crate::state::*;
    use smooth_compose::Bitmap;
    use smooth_core::color::Color;
    use smooth_core::notch::{self as core, Activity, Places};
    use smooth_platform::calls::Ringing;
    use std::rc::Rc;
    use std::time::Instant;

    /// What is open: the day, or one of the activities.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Tab {
        Day,
        /// The notifications that came in before.
        Notes,
        One(Activity),
    }

    impl Tab {
        pub fn activity(self) -> Option<Activity> {
            match self {
                Tab::Day | Tab::Notes => None,
                Tab::One(a) => Some(a),
            }
        }
    }

    /// The forms it takes.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Face {
        /// The time.
        Rest,
        Pill,
        /// The same without text.
        Icons,
        Bubble(Activity),
        /// Something is said.
        Moment,
        /// A message somebody points at.
        Grown,
        Open(Tab),
        Ringing,
    }

    /// What can be done with it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Do {
        Open(Tab),
        Answer(u64),
        /// Also for a call that cannot be declined from here: then it is only hidden.
        Decline(u64),
    }

    /// What it says by itself. Messages and the volume come from where the pill has them.
    #[derive(Clone, Debug, PartialEq)]
    pub enum Say {
        /// By its key.
        Device(String),
        Battery,
    }

    impl Say {
        pub fn activity(&self) -> Activity {
            match self {
                Say::Device(_) => Activity::Devices,
                Say::Battery => Activity::Charging,
            }
        }
    }

    pub struct Call {
        pub call: Ringing,
        pub face: Option<Rc<Bitmap>>,
    }

    impl Call {
        pub fn new(call: Ringing) -> Call {
            let face = call.face.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
            Call { call, face }
        }
    }

    /// Something made up, to try it out. It stands in for everything else.
    #[derive(Default)]
    pub struct Sample {
        pub track: Option<smooth_platform::media::Track>,
        pub cover: Option<(Rc<Bitmap>, Option<Color>)>,
        pub downloads: Vec<smooth_platform::downloads::Download>,
        pub toast: Option<Toast>,
        pub ringing: Option<Call>,
        pub until: Option<Instant>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Try {
        Call,
        Music,
        Download,
        Message,
    }

    impl Try {
        pub fn named(s: &str) -> Option<Try> {
            Some(match s {
                "call" => Try::Call,
                "music" => Try::Music,
                "download" => Try::Download,
                "message" => Try::Message,
                _ => return None,
            })
        }
    }

    /// What the views need to know. Part of the state.
    #[derive(Default)]
    pub struct NotchState {
        pub places: Places,
        pub open: Option<Tab>,
        /// The screen it is open on, or where somebody points at the message.
        pub on: isize,
        pub grown: bool,
        pub says: Option<(Say, Instant)>,
        pub call: Option<Call>,
        /// Messages nobody has looked at, by their numbers, and when they came.
        pub fresh: Vec<(u32, Instant)>,
        /// What went on the last time, and until when something of it is new.
        pub known: Vec<core::Fact>,
        pub news: Option<Instant>,
        /// Until when the pill has names for that.
        pub told: Option<Instant>,
        /// When the music stopped.
        pub paused: Option<Instant>,
        /// When the battery of a device, or that of this computer, became low.
        pub low: Option<Instant>,
        pub empty: Option<Instant>,
        pub sample: Option<Box<Sample>>,
        /// It was switched on or off a moment ago: things move between here and the bar until then.
        pub moving: Option<Instant>,
    }

    impl NotchState {
        pub fn moving(&self) -> bool {
            self.moving.is_some_and(|t| t > Instant::now())
        }
        pub fn ringing(&self) -> Option<&Call> {
            self.sample.as_ref().map_or(self.call.as_ref(), |s| s.ringing.as_ref())
        }
        /// For looking at one without anybody calling.
        pub fn ring(&mut self, call: Ringing) {
            self.call = Some(Call::new(call));
        }
    }
}

pub mod notes {
    use crate::state::*;
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    /// How much of the island is there.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Step {
        /// Small and round, on its way down.
        Drop,
        #[default]
        Said,
        /// Small and round again, on its way up.
        Leave,
    }

    pub fn pace(s: smooth_core::config::NoteSpeed) -> f32 {
        use smooth_core::config::NoteSpeed;
        match s {
            NoteSpeed::Fast => 0.8,
            NoteSpeed::Smooth => 1.0,
            NoteSpeed::Slow => 1.5,
        }
    }

    /// More than that wait in the list of the home panel only. The oldest go first.
    const MOST: usize = 5;

    /// With others waiting nothing is said for longer.
    pub const SHORT: Duration = Duration::from_millis(3000);

    /// What waits, each with the time it is to be said for.
    #[derive(Debug, Default)]
    pub struct Line {
        waits: VecDeque<(Toast, Duration)>,
    }

    impl Line {
        pub fn len(&self) -> usize {
            self.waits.len()
        }
        /// Words of our own answer what the user has just done, so they do not wait behind others.
        pub fn add(&mut self, t: Toast, time: Duration) {
            if ours(&t) {
                self.waits.retain(|w| !ours(&w.0));
                self.waits.push_front((t, time));
            } else {
                self.waits.push_back((t, time));
            }
            if self.waits.len() > MOST {
                // One of ours may be in front.
                let at = self.waits.iter().position(|w| !ours(&w.0)).unwrap_or(0);
                self.waits.remove(at);
            }
        }
        pub fn next(&mut self) -> Option<(Toast, Duration)> {
            let (t, time) = self.waits.pop_front()?;
            Some((t, if self.waits.is_empty() { time } else { time.min(SHORT) }))
        }
        pub fn forget(&mut self, id: u32) {
            self.waits.retain(|w| w.0.note.id != id);
        }
        /// For a picture of it.
        pub fn demo(&mut self, all: impl Iterator<Item = smooth_platform::notify::Note>) {
            all.for_each(|note| self.waits.push_back((Toast { note, until: Instant::now(), to: To::Sender }, SHORT)));
        }
        pub fn clear(&mut self) {
            self.waits.clear();
        }
    }

    /// How much longer one stays that has more to say than a line.
    pub fn reading(body: &str) -> Duration {
        let more = body.chars().count().saturating_sub(60) as u64;
        Duration::from_millis((more * 45).min(9000))
    }
    fn ours(t: &Toast) -> bool {
        t.note.aumid.is_empty() && t.note.app == smooth_core::NAME
    }
}

pub mod jobs {
    /// The longer side of a picture that is looked at closely.
    pub const BIG: u32 = 720;

    /// What the search for limits came upon.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Found {
        /// A change to local sign-in state can mean a different account.
        pub codex_since: Option<i64>,
        /// Accounts T3 Code knows; `None` when it is not on this PC.
        pub t3: Option<usize>,
        /// The Claude app writes its limits down here.
        pub claude: bool,
        /// Accounts in each source of one's own.
        pub own: Vec<usize>,
    }

    /// What to measure.
    pub struct StatsAsk {
        pub disks: bool,
        pub disk_activity: bool,
        pub gpu: bool,
        pub celsius: bool,
        pub top: Option<smooth_core::stats::By>,
        /// What the task manager shows now, if it is open.
        pub tasks: Option<crate::views::taskman::Need>,
    }
    /// The computer in detail, and the lists that were asked for.
    pub struct Report {
        pub machine: smooth_platform::machine::Machine,
        pub procs: Option<Vec<smooth_platform::procs::Proc>>,
        pub users: Option<Vec<smooth_platform::procs::User>>,
        pub services: Option<Vec<smooth_platform::services::Service>>,
        pub startup: Option<Vec<smooth_platform::startup::Entry>>,
    }
}

pub mod overlay {
    use crate::state::*;
    use smooth_core::config::{Island, StartAt};

    /// Which island a panel grows out of, if it does.
    pub fn grows_from(st: &State, w: &What) -> Option<Island> {
        if floats(st, w) {
            None
        } else {
            panel_owner(w)
        }
    }

    /// Does it open beside the bar, with nothing on the bar moving?
    pub fn floats(st: &State, w: &What) -> bool {
        // Nothing grows out of what is not on the bar.
        panel_owner(w).is_some_and(|i| st.cfg.bar.hides(i) || crate::layout::split(st))
            || panel_owner(w).is_some() && (section_of(st, w).is_some() || st.cfg.bar.floating_panels || *w == What::Start && st.cfg.bar.start_at != StartAt::Pill)
    }

    /// Utility: the section of a group this panel belongs to. It opens around the whole group then.
    pub fn section_of(st: &State, w: &What) -> Option<Island> {
        let i = match w {
            What::Widget(i) => *i,
            What::Weather => Island::Status,
            What::Start if st.cfg.bar.start_at != StartAt::Pill => return None,
            w => panel_owner(w)?,
        };
        // What is not on the bar has no place there. Its panel belongs to the clock then, which leads to it.
        let i = if st.cfg.bar.hides(i) { Island::Status } else { i };
        st.cfg.bar.group_of(i).filter(|_| !st.cfg.bar.hides(i)).map(|_| i)
    }

    /// The island that normally expands, even when the panel is set to float.
    pub fn panel_owner(w: &What) -> Option<Island> {
        match w {
            What::Home | What::Start | What::Code | What::Clips | What::Shot | What::Update | What::Player => Some(Island::Pill),
            What::Quick(_) | What::Day => Some(Island::Status),
            _ => None,
        }
    }
}

pub mod update {
    /// Utility: this copy is part of Windows All-in-One Utility and gets new versions with it. Fetching one
    /// from here would put the original in its place, so it neither looks nor fetches.
    pub const ON: bool = false;

    /// Utility: what the program is called that this copy belongs to. The edition of the Microsoft Store has a name of its own.
    pub const PART_OF: &str = match option_env!("UTILITY_EDITION") {
        Some(e) if matches!(e.as_bytes(), b"store") => "Desktop Utility & Widgets",
        _ => smooth_core::NAME,
    };
}

pub mod web {
    use crate::state::State;
    use smooth_platform::browsers::{self, Browser, Kind};

    /// The browser an app of the bar or of Start is, and the path of its program.
    pub fn browser_of(st: &State, id: &str) -> Option<(&'static Kind, String)> {
        // A web page installed as an app runs in the browser, but it is not the browser.
        if id.starts_with("steam:") || id.contains("_crx_") || id.contains('!') && !id.starts_with("Mozilla.") {
            return None;
        }
        let from_app = st.app(id).map(|a| a.target.clone());
        let from_id = id.contains(":\\").then(|| id.to_string());
        let from_pin = st.shortcuts.iter().find(|s| s.id == id).map(|s| s.program.clone());
        let from_window = st.wins.iter().find(|w| st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.exe.clone());
        [from_app, from_id, from_pin, from_window].into_iter().flatten().find_map(|p| Some((browsers::kind_of(&p)?, p)))
    }

    /// What the browser itself calls it.
    pub fn private_label(f: browsers::Family) -> &'static str {
        use smooth_core::i18n::tr;
        match f {
            browsers::Family::Edge => tr("New InPrivate window"),
            browsers::Family::Chrome => tr("New Incognito window"),
            _ => tr("New private window"),
        }
    }

    /// The browser the search button uses: the chosen one, else the one of Windows, else the first.
    pub fn chosen(st: &State) -> Option<&Browser> {
        let by_id = st.browsers.iter().find(|b| b.kind.id == st.cfg.search.browser);
        by_id.or_else(|| st.browsers.iter().find(|b| b.default)).or(st.browsers.first())
    }
}

pub mod lock {
    use crate::views::desk::{self as view, Card};
    use smooth_compose::Bitmap;
    use smooth_core::{desk, rect};
    use smooth_platform::image::Pixels;

    /// Lay a premultiplied picture onto another.
    pub fn lay(on: &mut Pixels, (x, y): (i32, i32), p: &Pixels) {
        for row in 0..p.h as i32 {
            for col in 0..p.w as i32 {
                let (tx, ty) = (x + col, y + row);
                if tx < 0 || ty < 0 || tx >= on.w as i32 || ty >= on.h as i32 {
                    continue;
                }
                let from = ((row as u32 * p.w + col as u32) * 4) as usize;
                let to = ((ty as u32 * on.w + tx as u32) * 4) as usize;
                let rest = 255 - p.bgra[from + 3] as u32;
                for c in 0..4 {
                    on.bgra[to + c] = (p.bgra[from + c] as u32 + (on.bgra[to + c] as u32 * rest + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// All cards of the lock screen on a screen of this size. `wall`: its small blurred copy.
    pub fn onto(gfx: &smooth_compose::Gfx, st: &crate::state::State, wall: &Bitmap, (w, h): (u32, u32), scale: f32) -> Vec<((i32, i32), Pixels)> {
        let area = rect(0.0, 0.0, w as f32, h as f32);
        let unit = crate::desk::unit_of(area, scale);
        let mut out = vec![];
        for (n, item) in st.cfg.desktop.on(true) {
            let mut card = Card { item: item.clone(), n, light_ink: true };
            let (cw, ch) = view::size(st, &gfx.shared, &card);
            let r = desk::place(item, (cw * unit, ch * unit), area);
            let r = rect(r.x.round(), r.y.round(), r.w.round(), r.h.round());
            card.light_ink = view::light_behind(wall, rect(r.x / area.w, r.y / area.h, r.w / area.w, r.h / area.h)) < view::LIGHT;
            if let Ok((bgra, _)) = crate::desk::paint(gfx, st, &card, r, unit, Some((wall, area)), false) {
                out.push(((r.x as i32, r.y as i32), Pixels { w: r.w as u32, h: r.h as u32, bgra }));
            }
        }
        out
    }
}

pub mod icons {
    use smooth_platform::{apps, image, image::Pixels};
    use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

    /// Pixels of an app icon; depends on how fine the screens are.
    /// Enough for a large one in the dock while it grows under the pointer.
    pub static SIZE: AtomicI32 = AtomicI32::new(96);
    /// Pictures that came with notifications.
    pub const FACE: &str = "face:";
    /// Pictures to look at closely: only a few of them are kept.
    pub const BIG: &str = "big:";

    /// Slow; runs on a worker thread.
    pub fn load(key: &str, _window: Option<isize>) -> Option<Pixels> {
        for (start, max) in [(BIG, super::jobs::BIG), (crate::views::steam::COVER, 280), ("wall:", 280), (FACE, 128), ("preview:", 256), (crate::views::desk::PICTURE, 1280)] {
            if let Some(p) = key.strip_prefix(start) {
                // Of what is no picture, the icon.
                return image::load(p, max)
                    .ok()
                    .or_else(|| [BIG, "preview:"].contains(&start).then(|| image::glimpse(p, max)).flatten())
                    .or_else(|| (start == "preview:").then(|| apps::icon(p, 128)).flatten());
            }
        }
        if key.starts_with("tray:") || key.is_empty() {
            return None;
        }
        apps::icon(key, SIZE.load(Relaxed) as u32)
    }
}
