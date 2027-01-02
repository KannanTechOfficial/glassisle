//! What lives on the bar: it steps aside, its icons grow, hop and can be dragged, and a strip lies behind it. The rules are those of
//! `overlay.rs`, `surface.rs` and `input.rs`.
use crate::app::{App, Msg, Piece};
use crate::state::*;
use crate::ui::{Drawn, Spot, Sprite};
use crate::views::topic;
use crate::windows::Order;
use smooth_compose::painter::Painter;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Hide, Island, Shelf};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::start::{Drag, Target, Tile, Zone};
use smooth_core::{rect, Rect};
use smooth_motion::Animated;
use smooth_platform as os;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Where an island goes when it leaves, how near the pointer an icon grows, and how much. As in `overlay.rs` and `surface.rs`.
const GONE: f32 = 76.0;
const NEAR: f32 = 92.0;
const GROWTH: f32 = 1.4;
/// In a dock they push each other aside, and so they can grow more, and more of them do.
const DOCK_GROWTH: f32 = 1.25;
const DOCK_NEAR: f32 = 2.0;
/// How far the largest one stands out of the dock.
pub fn rises(st: &crate::state::State) -> f32 {
    (DOCK_GROWTH - 1.0) * st.cfg.bar.icon_size
}
const LEAP: f32 = 15.0;
const APP_DRAG: f32 = 6.0;
const ISLAND_DRAG: f32 = 14.0;

/// How much of the bar is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    Gone,
}
impl Side {
    pub fn of(away: bool, called: bool, used: bool, news: bool) -> Side {
        match (away && !called && !used, news) {
            (false, _) => Side::Here,
            (true, true) => Side::Pill,
            (true, false) => Side::Gone,
        }
    }
    fn shows(self, i: Island) -> bool {
        self == Side::Here || self == Side::Pill && i == Island::Pill
    }
}

static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Where a window is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub hwnd: isize,
    pub full: bool,
    pub max: bool,
    /// On the desktop that is shown, and not minimised.
    pub seen: bool,
    pub r: Rect,
}

/// A picture on the bar.
struct Pic {
    x: Animated,
    size: Animated,
    hop: Option<Instant>,
}
/// What the held button is doing.
#[derive(Default)]
enum Grab {
    #[default]
    None,
    Press {
        piece: What,
        spot: Box<Spot>,
        from: Rect,
        at: (f32, f32),
        right: bool,
    },
    App(String),
    Island(Island),
    Pin,
}

pub struct Life {
    side: Side,
    /// The pointer has called the bar back, and when it goes again.
    called: bool,
    /// With two rows: it was the lower one.
    low: bool,
    leave_at: Option<Instant>,
    pub places: Vec<Place>,
    pics: HashMap<String, Pic>,
    near: Animated,
    x: f32,
    levels: [Animated; 5],
    playing: Option<String>,
    /// Apps that are starting: how many windows they had, and how often they still hop.
    starting: Vec<(String, usize, u8)>,
    hop_at: Option<Instant>,
    /// With the dock at an edge of its own, it alone has gone.
    docked: bool,
    pub shelf: Animated,
    /// The colours of the theme that is not chosen, and whether the islands were written on for the dark last.
    pub other: Option<Palette>,
    ink: bool,
    beside: Option<Color>,
    /// The window that is the colour of.
    beside_of: isize,
    /// The islands lie on a window that fills the screen, without a strip, and have its colour themselves.
    worn: bool,
    beside_at: Option<Instant>,
    grab: Grab,
    group_at: Option<Instant>,
    /// Something moved in the last picture.
    moved: bool,
    /// When the next picture of what moves slowly is due.
    slow_at: Option<Instant>,
    /// Files are held over this app, and when its window comes up.
    over: Option<(String, Instant)>,
}
impl Default for Life {
    fn default() -> Life {
        let rest = Animated::new(0.0);
        Life {
            side: Side::Here,
            called: false,
            low: false,
            leave_at: None,
            places: vec![],
            pics: HashMap::new(),
            near: rest,
            x: 0.0,
            levels: [rest; 5],
            playing: None,
            starting: vec![],
            hop_at: None,
            docked: true,
            shelf: rest,
            other: None,
            ink: false,
            beside: None,
            beside_of: 0,
            worn: false,
            beside_at: None,
            grab: Grab::None,
            group_at: None,
            moved: false,
            slow_at: None,
            over: None,
        }
    }
}
/// How high and how wide a hopping icon is, `t` of the way through. The keys are those of `play::hop`.
fn hop(t: f32) -> (f32, f32, f32) {
    let through = |keys: &[(f32, f32)], rest: f32| {
        let mut was = (0.0, rest);
        for k in keys {
            if t <= k.0 {
                let s = ((t - was.0) / (k.0 - was.0)).clamp(0.0, 1.0);
                return was.1 + (k.1 - was.1) * s * s * (3.0 - 2.0 * s);
            }
            was = *k;
        }
        rest
    };
    (
        through(&[(0.08, 0.0), (0.36, 1.0), (0.64, 0.0), (0.80, 0.16), (1.0, 0.0)], 0.0),
        through(&[(0.08, 1.08), (0.24, 0.95), (0.60, 0.98), (0.70, 1.10), (1.0, 1.0)], 1.0),
        through(&[(0.08, 0.88), (0.24, 1.07), (0.60, 1.02), (0.70, 0.88), (1.0, 1.0)], 1.0),
    )
}
/// The colour of the islands on a strip of that colour, see `overlay::beside`.
fn beside(strip: Color, pal: &Palette) -> Color {
    if pal.text.contrast(strip) >= READS {
        strip
    } else {
        strip.mix(pal.solid, 0.82)
    }
}
/// From here on small letters can be read.
const READS: f32 = 5.0;
/// The islands in the colour of the strip, as strong as `k`. A dark app beside a light bar gets letters that are light, and the
/// other way round: `other` are the colours of the other theme.
fn inked(strip: Color, k: f32, own: Palette, other: Option<Palette>) -> Palette {
    let on = |p: &Palette| p.tint.0.mix(strip, k).alpha(1.0);
    let mut p = match other {
        Some(o) if own.text.contrast(on(&own)) < READS && o.text.contrast(on(&o)) > own.text.contrast(on(&own)) => o,
        _ => own,
    };
    let c = beside(strip, &p);
    p.tint = (p.tint.0.mix(c, k), p.tint.1.mix(c, k));
    p
}

impl App {
    pub fn life_next(&self) -> Option<Instant> {
        let l = &self.life;
        [l.leave_at, l.hop_at, l.beside_at, l.group_at, l.slow_at, l.over.as_ref().map(|o| o.1)].into_iter().flatten().min()
    }
    /// The lens over the dock, and music.
    pub fn lives_on(&self, now: Instant) -> bool {
        self.life.near.value(now) > 0.0 || self.slowly(now)
    }
    pub fn life_moves(&self, now: Instant) -> bool {
        let l = &self.life;
        !l.near.settled(now) || !l.shelf.settled(now) || l.pics.values().any(|p| !p.x.settled(now) || !p.size.settled(now) || p.hop.is_some())
    }
    /// What moves all the time, as music does, gets fewer pictures: that saves the battery.
    fn slowly(&self, now: Instant) -> bool {
        let still = self.motion.reduced || self.life.side == Side::Gone;
        !still && (self.life.levels.iter().any(|a| !a.settled(now)) || self.pieces.iter().any(|p| matches!(p.what, What::Island(_)) && p.slide.target() == 0.0 && p.page.out.marquee.is_some()))
    }
    /// The whole picture is another one, also the first one after something has come to rest.
    pub fn lives(&mut self, now: Instant) -> bool {
        let on = self.life_moves(now) || self.slowly(now);
        self.life.slow_at = self.slowly(now).then(|| now + Duration::from_millis(33));
        std::mem::replace(&mut self.life.moved, on) || on
    }
    pub fn life_tick(&mut self, now: Instant) {
        self.life.slow_at.take_if(|t| *t <= now);
        if let Some((app, _)) = self.life.over.take_if(|o| o.1 <= now) {
            if let Some(w) = self.st.windows_on(&app, 0).first().map(|w| w.hwnd) {
                self.orders.push(Order::Activate(w));
            }
        }
        if self.life.leave_at.take_if(|t| *t <= now).is_some() {
            self.life.called = false;
        }
        if self.life.hop_at.take_if(|t| *t <= now).is_some() {
            self.hop(now);
        }
        if self.life.beside_at.take_if(|t| *t <= now).is_some() {
            self.look_beside(now);
        }
        if self.life.group_at.take_if(|t| *t <= now).is_some() {
            if let Some(d) = &mut self.st.pin_drag {
                d.arm();
                self.touch(topic::SEARCH);
                self.arrange(now);
            }
        }
        self.sides(now);
        self.reink(now);
        self.hear_music();
    }

    // Stepping aside.

    pub fn covered(&self) -> bool {
        self.life.places.iter().any(|p| p.full && p.seen && p.hwnd == self.st.active)
    }
    /// The bar stays in front of a game that fills the screen, because somebody wants it to.
    pub fn over_game(&self) -> bool {
        !self.st.cfg.games.step_aside && self.in_game()
    }
    /// A game fills the screen.
    pub fn in_game(&self) -> bool {
        let one = |w: &&os::wins::Win| w.hwnd == self.st.active;
        self.covered() && self.st.wins.iter().find(one).is_some_and(|w| os::glassed::is_game(&w.aumid, &w.exe, &self.st.cfg.games.exes))
    }
    /// Whether a window lies where the bar is, at the upper or at the lower edge.
    fn reached(&self, low: bool) -> bool {
        let (w, h) = (self.screen.0, self.screen.1);
        let own = if crate::layout::split(&self.st) && !low { crate::layout::HEAD_STRIP } else { crate::layout::strip(&self.st) };
        let s = rect(0.0, if low { h - own } else { 0.0 }, w, own);
        let meets = |r: &Rect| r.x < s.right() && r.right() > s.x && r.y < s.bottom() && r.bottom() > s.y;
        self.life.places.iter().any(|p| p.seen && meets(&p.r))
    }
    /// `all`: in units of the desktop.
    pub fn placed(&mut self, mut all: Vec<Place>, now: Instant) {
        let f = self.factor();
        all.iter_mut().for_each(|p| p.r = p.r.scale(1.0 / f));
        if self.life.places != all {
            self.life.places = all;
            self.sides(now);
            self.reink(now);
        }
    }
    /// Whether windows are to be kept off the bar.
    pub fn reserves(&self) -> bool {
        self.st.cfg.bar.reserve_space && self.st.cfg.bar.hide == Hide::Never
    }
    /// It is not all there: the edge of the screen brings it back.
    pub fn aside(&self) -> bool {
        self.life.side != Side::Here
    }
    /// The same of the dock.
    pub fn undocked(&self) -> bool {
        !self.life.docked
    }
    /// What belongs to a row that was called back, besides its islands: the line at the edge the pointer came to. Between the
    /// islands clicks go to the window below, and the moment the row waits before it leaves is enough to cross over.
    pub fn row(&self) -> Option<Rect> {
        if !self.life.called {
            return None;
        }
        let split = crate::layout::split(&self.st);
        let low = if split { self.life.low } else { !self.above() };
        Some(edge_line(self.screen, split, low))
    }
    pub fn called(&mut self, on: bool, now: Instant) {
        if on {
            (self.life.called, self.life.leave_at) = (true, None);
            self.sides(now);
        } else if self.life.called && self.life.leave_at.is_none() {
            self.life.leave_at = Some(now + Duration::from_millis(400));
        }
    }
    pub fn sides(&mut self, now: Instant) {
        let bar = &self.st.cfg.bar;
        let full = self.covered() && !self.over_game();
        let (above, dock) = (self.above(), crate::layout::split(&self.st));
        // Each of two rows goes and comes for itself.
        let hides = |low: bool| full || bar.hide == Hide::Always || bar.hide == Hide::Covered && self.reached(low);
        let (away, sinks) = (hides(!above), dock && hides(true));
        let note = !self.st.cfg.alerts.island && !self.st.notch_says() && self.st.toast.is_some() || self.st.code.is_some();
        let news = self.st.volume_until.is_some_and(|t| t > now) || !full && note;
        let (half, grabs) = (self.screen.1 / 2.0, !matches!(self.life.grab, Grab::None));
        let upper = !dock || self.from.cy() <= half;
        // A press counts for the row it is on: one at the top must not call the dock.
        let high = self.pointer.is_some_and(|p| p.1 <= half);
        let used = self.open.is_some() && !self.near.soft && upper || grabs && (!dock || high);
        let side = Side::of(away, self.life.called && !(dock && self.life.low), used, news);
        let (spring_in, spring_out) = (self.motion.emerge(0.5), self.motion.sink());
        // What was opened from the dock keeps it there, also a preview.
        let held = self.open.is_some() && self.from.cy() > half || grabs && !high;
        let docked = !sinks || self.life.called && self.life.low || held;
        if docked != self.life.docked {
            self.life.docked = docked;
        }
        let gone = GONE.max(crate::layout::strip(&self.st) + 20.0);
        // The island at the top takes the place of the pill. What only the pill can say comes out below it.
        let island = dock && self.top_there();
        let below = island
            && match self.st.pill() {
                Pill::Toast => !self.top_tells(),
                Pill::Shot | Pill::Code => true,
                _ => false,
            };
        if side != self.life.side {
            self.life.side = side;
        }
        for p in &mut self.pieces {
            let Some(i) = p.island() else { continue };
            let far = if above && !(dock && i == Island::Apps) { -gone } else { gone };
            let shown = if dock && i == Island::Apps { docked } else { side.shows(i) && (i != Island::Pill || !island || below) };
            let goal = if shown && i == Island::Pill && below && matches!(p.what, What::Island(_)) {
                42.0
            } else if shown || !matches!(p.what, What::Island(_)) { 0.0 } else { far };
            if p.slide.target() != goal {
                p.slide.go(now, goal, if goal == 0.0 { spring_in } else { spring_out });
            }
        }
        // The strip behind it.
        let max = self.life.places.iter().any(|p| p.max && p.seen);
        let on = side == Side::Here
            && match self.st.cfg.bar.shelf {
                Shelf::Never => false,
                Shelf::Always => true,
                Shelf::Maximised => max,
                Shelf::Open => self.life.places.iter().any(|p| p.seen),
            };
        let goal = if on { self.st.cfg.bar.shelf_strength.clamp(0.15, 1.0) } else { 0.0 };
        if self.life.shelf.target() != goal {
            self.life.shelf.go(now, goal, self.motion.sink());
        }
        let filler = self.filler();
        self.life.worn = dock && self.st.cfg.bar.shelf == Shelf::Never && filler.is_some();
        if (on || self.life.worn) && self.st.cfg.bar.shelf_colour == "app" {
            // Of another window at once; the same one seldom changes.
            let new = filler.is_some_and(|w| w != self.life.beside_of);
            let at = now + Duration::from_millis(if new { 60 } else { 3000 });
            self.life.beside_at = Some(self.life.beside_at.map_or(at, |b| b.min(at)));
        }
        self.reink(now);
    }
    /// The uppermost window that fills the screen.
    fn filler(&self) -> Option<isize> {
        let fills = |h: isize| self.life.places.iter().any(|p| p.hwnd == h && p.seen && (p.max || p.full));
        Some(self.st.active).filter(|h| fills(*h)).or_else(|| self.st.wins.iter().map(|w| w.hwnd).find(|h| fills(*h)))
    }
    /// Which colour the window has where it touches the strip.
    fn look_beside(&mut self, _: Instant) {
        if self.life.shelf.target() == 0.0 && !self.life.worn {
            (self.life.beside, self.life.beside_of) = (None, 0);
            return;
        }
        let top = self.filler();
        // Tried is tried: whoever cannot be asked is not asked again at once.
        self.life.beside_of = top.unwrap_or_default();
        let Some(uuid) = top.and_then(|h| self.uuids.get(&h).cloned()) else { return };
        let (post, above) = (self.post.clone(), self.above());
        std::thread::spawn(move || {
            let Some(p) = os::shots::bus().and_then(|c| os::shots::window(&c, &uuid, os::shots::MOST)) else { return };
            let row = if above { 2 } else { p.h.saturating_sub(3) } as usize * p.w as usize * 4;
            // The one there is most of, not a mean that is nowhere.
            let mut all: HashMap<[u8; 3], u32> = HashMap::new();
            for c in p.bgra[row..].chunks_exact(4).take(p.w as usize) {
                *all.entry([c[0] & 0xf8, c[1] & 0xf8, c[2] & 0xf8]).or_default() += 1;
            }
            if let Some((c, _)) = all.into_iter().max_by_key(|c| c.1) {
                post(Msg::Beside(rgb(u32::from(c[2]) << 16 | u32::from(c[1]) << 8 | u32::from(c[0]))));
            }
        });
    }
    pub fn beside_is(&mut self, c: Color) {
        if self.life.beside != Some(c) {
            self.life.beside = Some(c);
            self.reink(Instant::now());
        }
    }
    fn strip(&self) -> Option<Color> {
        match self.st.cfg.bar.shelf_colour.as_str() {
            "" => None,
            "app" => self.life.beside,
            own => Color::parse(own),
        }
    }
    /// The strip: where it is on the screen, and its colour.
    pub fn shelf(&self, now: Instant) -> Option<(Rect, Color)> {
        let on = self.life.shelf.value(now).clamp(0.0, 1.0);
        if on < 0.01 {
            return None;
        }
        // The dock stands on the wallpaper.
        let high = if crate::layout::split(&self.st) { crate::layout::HEAD_STRIP } else { crate::layout::strip(&self.st) };
        let y = if self.above() { 0.0 } else { self.screen.1 - high };
        let base = self.st.pal.tint.0;
        let c = self.strip().map_or(base, |c| base.mix(c, self.st.cfg.bar.shelf_tint));
        Some((rect(0.0, y, self.screen.0, high), c.alpha(on * c.a)))
    }
    /// The colours of the islands on that strip.
    pub fn on_shelf(&self) -> Palette {
        match self.strip().filter(|_| self.life.shelf.target() > 0.0 || self.life.worn) {
            Some(c) => inked(c, self.st.cfg.bar.shelf_tint.max(0.35), self.st.pal, self.life.other),
            None => self.st.pal,
        }
    }
    /// The colours something is written in.
    pub fn ink(&self, what: &What) -> Palette {
        match what {
            // Over a window that fills the screen everything has its colour, also what is opened.
            _ if self.life.worn => self.on_shelf(),
            What::Island(Island::Apps) if crate::layout::split(&self.st) => self.st.pal,
            What::Island(_) => self.on_shelf(),
            _ => self.st.pal,
        }
    }
    /// Write everything anew when the strip has gone from light to dark.
    fn reink(&mut self, now: Instant) {
        let dark = self.on_shelf().dark;
        if std::mem::replace(&mut self.life.ink, dark) != dark {
            self.reglaze();
            self.touch(topic::ALL);
            self.arrange(now);
        }
    }

    /// The pointer is at the edge of the screen, or has left the bar.
    pub fn edge(&mut self, now: Instant) {
        let dock = crate::layout::split(&self.st);
        let strip = crate::layout::strip(&self.st).max(70.0) + 10.0;
        let near = |f: f32, gone: bool, called: bool| f <= 6.0 && gone || f <= strip && called && self.life.called;
        let (mut back, mut low) = (false, self.life.low);
        if let Some(p) = self.pointer {
            if dock {
                let lower = near(self.height - p.1, self.undocked(), low);
                back = lower || near(p.1, self.aside(), !low);
                low = if back { lower } else { low };
            } else {
                back = near(if self.above() { p.1 } else { self.height - p.1 }, self.aside(), true);
            }
        }
        self.life.low = low;
        match back {
            true => self.called(true, now),
            _ => self.called(false, now),
        }
    }

    // Icons.

    /// The pointer is over the apps, or no longer there.
    fn lens(&mut self, x: Option<f32>, now: Instant) {
        let on = x.is_some() && self.st.cfg.bar.magnify && !self.motion.reduced;
        if let Some(x) = x {
            self.life.x = x;
        }
        let goal = if on { 1.0 } else { 0.0 };
        if self.life.near.target() != goal {
            self.life.near.go(now, goal, self.motion.island());
        }
    }
    /// Where the lens is, while there is one.
    pub fn lens_x(&self) -> Option<f32> {
        (self.life.near.target() > 0.0).then_some(self.life.x)
    }
    /// Whether the icons on it make way for the one at the pointer, as those of a dock do.
    pub fn lensed(&self, p: &Piece) -> bool {
        p.what == What::Island(Island::Apps) && crate::layout::split(&self.st) && self.st.cfg.bar.magnify && !self.motion.reduced
    }
    /// Where a point of the dock is, and how large things are there. What is right at the pointer stays where it is, so that a
    /// click always meets what can be seen.
    fn lens_at(&self, x: f32, now: Instant) -> (f32, f32) {
        use std::f32::consts::PI;
        let reach = crate::views::bar::slot(&self.st) * DOCK_NEAR;
        let more = self.life.near.value(now).clamp(0.0, 1.0) * (DOCK_GROWTH - 1.0);
        let u = ((x - self.life.x) / reach).clamp(-1.0, 1.0);
        (x + more * reach * (u / 2.0 + (PI * u).sin() / (2.0 * PI)), 1.0 + more * (PI * u / 2.0).cos().powi(2))
    }
    /// The body of a piece. That of the dock grows with the icons on it.
    pub fn spread(&self, p: &Piece, now: Instant) -> Rect {
        let r = p.rect(now);
        if !self.lensed(p) {
            return r;
        }
        let (a, b) = (self.lens_at(r.x, now).0, self.lens_at(r.right(), now).0);
        rect(a, r.y, b - a, r.h)
    }
    pub fn lens_off(&mut self, now: Instant) {
        self.lens(None, now);
    }
    /// The app hops until it has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.life.starting.retain(|s| s.0 != id);
        self.life.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.life.hop_at = Some(Instant::now());
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self, now: Instant) {
        let mut list = std::mem::take(&mut self.life.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                if let Some(p) = self.life.pics.get_mut(id) {
                    p.hop = Some(now);
                }
            }
            on
        });
        self.life.starting = list;
        let time = self.motion.hop();
        if !self.life.starting.is_empty() && !time.is_zero() {
            self.life.hop_at = Some(now + time + Duration::from_millis(40));
        }
    }
    /// What gives way under the button.
    fn squeeze(&mut self, key: Option<&String>, down: bool, now: Instant) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        if let Some(p) = key.and_then(|k| self.life.pics.get_mut(k)) {
            p.size.go(now, if down { 0.8 } else { 1.0 }, on);
        }
    }
    /// The pictures of an island go where its page wants them.
    pub fn settle(&mut self, now: Instant) {
        let held = if let Grab::App(id) = &self.life.grab { Some(id.clone()) } else { None };
        let want: Vec<(String, f32)> = self.pieces.iter().filter(|p| matches!(p.what, What::Island(i) if i != Island::Pill)).flat_map(|p| p.page.out.sprites.iter().map(|s| (s.key.clone(), s.r.x))).collect();
        self.life.pics.retain(|k, _| want.iter().any(|w| w.0 == *k));
        let first = self.life.pics.is_empty();
        let (follow, bounce) = (self.motion.follow(), self.motion.bounce());
        for (k, x) in want {
            match self.life.pics.get_mut(&k) {
                Some(p) if p.x.target() != x && held.as_ref() != Some(&k) => drop(p.x.go(now, x, follow)),
                Some(_) => {}
                None => {
                    let mut size = Animated::new(if first { 1.0 } else { 0.35 });
                    size.go(now, 1.0, bounce);
                    self.life.pics.insert(k, Pic { x: Animated::new(x), size, hop: None });
                }
            }
        }
    }
    /// Paint what moves on an island by itself. `at`: where its page begins, in units of the window.
    pub fn alive(&self, p: &Painter, n: usize, at: (f32, f32), now: Instant) {
        let (piece, l) = (&self.pieces[n], &self.life);
        let ink = self.ink(&piece.what);
        let dock = crate::layout::split(&self.st) && piece.what == What::Island(Island::Apps);
        let (up, near) = (dock || !self.above(), l.near.value(now).clamp(0.0, 1.0));
        let apps = piece.what == What::Island(Island::Apps);
        let time = self.motion.hop().as_secs_f32();
        let held = if let Grab::App(id) = &l.grab { Some(id.as_str()) } else { None };
        // Those of the pill are part of its page.
        let mut all: Vec<&Sprite> = piece.page.out.sprites.iter().filter(|_| piece.what != What::Island(Island::Pill)).collect();
        // What is held lies on top.
        all.sort_by_key(|s| held == Some(s.key.as_str()));
        for s in all {
            let Some(pic) = l.pics.get(&s.key) else { continue };
            let mut r = s.r.offset(at.0 + pic.x.value(now) - s.r.x, at.1);
            let lens = self.lensed(piece).then(|| self.lens_at(r.cx(), now));
            if let Some((x, _)) = lens {
                r = r.offset(x - r.cx(), 0.0);
            }
            let close = if s.magnify && apps { (1.0 - (r.cx() - l.x).abs() / NEAR).max(0.0) } else { 0.0 };
            let grown = match lens {
                Some((_, k)) if s.magnify => k,
                Some(_) => 1.0,
                None => 1.0 + near * (GROWTH - 1.0) * close * close * (3.0 - 2.0 * close),
            };
            let (high, wide, tall) = match pic.hop {
                Some(t) if time > 0.0 => hop(((now - t).as_secs_f32() / time).min(1.0)),
                _ => (0.0, 1.0, 1.0),
            };
            let size = pic.size.value(now).max(0.05);
            let (w, h) = (r.w * grown * size * wide, r.h * grown * size * tall);
            // It stands on the side towards the edge of the screen.
            let ground = if up { r.bottom() } else { r.y };
            let lost = r.h * grown * (1.0 - size) / 2.0;
            let y = if up { ground - lost - h - high * LEAP } else { ground + lost + high * LEAP };
            let to = rect(r.cx() - w / 2.0, y, w, h);
            crate::ui::draw_sprite(p, &ink, &s.draw, to);
            if let Some(b) = &s.badge {
                b.draw(p, b.place(to));
            }
            if let Drawn::Ring(share, col) = &s.draw {
                p.arc(to.cx(), to.cy(), (to.w - crate::ui::RING) / 2.0, crate::ui::RING, 0.0, share.unwrap_or(0.22), *col);
            }
        }
        if let Some(d) = piece.page.out.countdown {
            let r = d.at.offset(at.0, at.1);
            p.arc(r.cx(), r.cy(), (r.w - d.line) / 2.0, d.line, 1.0 - d.left(now), 1.0, d.colour);
        }
        if let Some((r, text, style)) = &piece.page.out.marquee {
            // It rests a moment, and then goes by with a second one behind it.
            const GAP: f32 = 44.0;
            let (r, w) = (r.offset(at.0, at.1), p.measure(text, style.size, style.weight));
            let one = 2.5 + (w + GAP) / 28.0;
            let t = (now - *BEGAN.get_or_init(Instant::now)).as_secs_f32() % one;
            let gone = if self.motion.reduced { 0.0 } else { (t - 2.5).max(0.0) * 28.0 };
            p.clipped(r, 0.0, |p| {
                p.text(text, rect(r.x - gone, r.y, w + 2.0, r.h), *style);
                p.text(text, rect(r.x - gone + w + GAP, r.y, w + 2.0, r.h), *style);
            });
        }
        if let Some((r, c)) = piece.page.out.wave {
            let r = r.offset(at.0, at.1);
            let step = r.w / 5.0;
            let w = (step * 0.62).max(2.0);
            for (i, a) in l.levels.iter().enumerate() {
                let h = (r.h * a.value(now)).clamp(w, r.h);
                p.fill(rect(r.x + i as f32 * step + (step - w) / 2.0, r.cy() - h / 2.0, w, h), w / 2.0, c);
            }
        }
    }
    pub fn calm(&mut self, now: Instant) {
        let time = self.motion.hop();
        self.life.pics.values_mut().for_each(|p| drop(p.hop.take_if(|t| now.saturating_duration_since(*t) >= time)));
    }

    // Music.

    /// Listen to what plays while its bars can be seen.
    fn hear_music(&mut self) {
        let seen = self.pieces.iter().any(|p| p.page.out.wave.is_some() && p.slide.target() == 0.0) && self.life.side != Side::Gone;
        let who = self.st.track.as_ref().filter(|t| seen && t.playing).map(|t| t.app.clone());
        if self.life.playing == who {
            return;
        }
        self.life.playing = who.clone();
        match who {
            Some(app) => {
                let post = self.post.clone();
                os::audio::listen(app, std::sync::Arc::new(move |v| post(Msg::Levels(v))));
            }
            None => {
                os::audio::stop_listening();
                self.levels([0.0; 5], Instant::now());
            }
        }
    }
    pub fn levels(&mut self, v: [f32; 5], now: Instant) {
        let on = self.motion.follow();
        self.life.levels.iter_mut().zip(v).for_each(|(a, v)| drop(a.go(now, v, on)));
    }

    // The button of the mouse.

    pub fn hold(&mut self, n: usize, spot: Spot, from: Rect, at: (f32, f32), right: bool, now: Instant) {
        self.squeeze(spot.pic.as_ref(), true, now);
        self.life.grab = Grab::Press { piece: self.pieces[n].what.clone(), spot: Box::new(spot), from, at, right };
    }
    /// `true`: what is held follows the pointer, and nothing else does anything.
    pub fn drags(&mut self, (x, y): (f32, f32), now: Instant) -> bool {
        self.lens((!self.near.soft && self.on_apps(x, y)).then_some(x), now);
        match &self.life.grab {
            Grab::None => return false,
            Grab::Press { piece, spot, at, right: false, .. } => {
                let far = (x - at.0).hypot(y - at.1);
                let (piece, spot) = (piece.clone(), spot.clone());
                let pin = match &spot.act {
                    Act::StartTile(t) => Some((t.clone(), false)),
                    Act::AllTile(t) => Some((t.clone(), true)),
                    _ => None,
                };
                match (piece, pin) {
                    (_, Some((pin, all))) if far > APP_DRAG => {
                        self.st.pin_drag = Drag::new(&self.st.tiles_of(all), all, self.st.start_folder, &pin);
                        self.life.grab = Grab::Pin;
                    }
                    (What::Island(Island::Apps), _) if spot.drag.is_some() && far > APP_DRAG => self.life.grab = Grab::App(spot.drag.clone().unwrap_or_default()),
                    (What::Island(i), _) if spot.drag.is_none() && i != Island::Pill && self.open.is_none() && far > ISLAND_DRAG => self.life.grab = Grab::Island(i),
                    // A window is pulled out of its preview.
                    (w, _) if !matches!(w, What::Island(_)) && matches!(spot.act, Act::Window(_)) && far > ISLAND_DRAG => {
                        let Act::Window(h) = spot.act else { return false };
                        self.life.grab = Grab::None;
                        self.show(None, rect(0.0, 0.0, 0.0, 0.0), now);
                        self.orders.push(Order::Move(h));
                        return true;
                    }
                    (_, _) if spot.take.is_some() && far > ISLAND_DRAG => {
                        self.life.grab = Grab::None;
                        self.orders.extend(spot.take.map(Order::Take));
                        return true;
                    }
                    _ => return false,
                }
                self.squeeze(spot.pic.as_ref(), false, now);
                self.near.tip = None;
            }
            Grab::Press { .. } => return false,
            _ => {}
        }
        match &self.life.grab {
            Grab::App(id) => self.drag_app(id.clone(), x, now),
            Grab::Island(i) => self.drag_island(*i, x),
            Grab::Pin => self.drag_pin(x, y, now),
            _ => {}
        }
        true
    }
    fn on_apps(&self, x: f32, y: f32) -> bool {
        self.pieces.iter().any(|p| p.what == What::Island(Island::Apps) && p.rect(Instant::now()).inset(0.0, -14.0).contains(x, y))
    }
    fn drag_app(&mut self, id: String, x: f32, now: Instant) {
        let Some(p) = self.pieces.iter().find(|p| p.what == What::Island(Island::Apps)) else { return };
        let left = p.rect(now).cx() - p.page.size.0 / 2.0;
        let half = p.page.out.sprites.iter().find(|s| s.key == id).map_or(13.0, |s| s.r.w / 2.0);
        let centres: Vec<(String, f32)> = p.page.out.spots.iter().filter_map(|s| Some((s.drag.clone()?, s.r.cx() + left))).collect();
        if let Some(pic) = self.life.pics.get_mut(&id) {
            pic.x.set(x - left - half);
        }
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |k: &str| self.st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&id), place(&centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.refresh();
            }
        }
        self.arrange(now);
    }
    fn drag_island(&mut self, i: Island, x: f32) {
        let now = Instant::now();
        let islands: Vec<(Island, f32)> = self.pieces.iter().filter_map(|p| Some((p.island()?, p.rect(now).cx()))).collect();
        let next = islands.iter().filter(|b| b.0 != i && b.1 > x).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0);
        let mut bar = self.st.cfg.bar.clone();
        bar.order.retain(|o| *o != i);
        let at = next.and_then(|k| bar.order.iter().position(|o| *o == k)).unwrap_or(bar.order.len());
        bar.order.insert(at, i);
        bar.gather();
        if bar.order != self.st.cfg.bar.order {
            self.set(|c| c.bar.order = bar.order);
        }
    }
    fn drag_pin(&mut self, x: f32, y: f32, now: Instant) {
        let Some(p) = self.pieces.iter().find(|p| p.what == What::Start) else { return };
        let r = p.rect(now);
        let (lx, ly) = (x - (r.cx() - p.page.size.0 / 2.0), y - (r.bottom() - p.page.size.1));
        let cell = p.page.out.pin_cells.iter().enumerate().find(|(_, c)| c.contains(lx, ly)).map(|(i, c)| Zone::at(i, (lx - c.x) / c.w, (ly - c.y) / c.h));
        let outside = cell.is_none() && r.contains(x, y);
        let all = p.page.out.pins_of_all;
        let Some(d) = self.st.pin_drag.as_mut().filter(|d| d.all == all) else { return };
        let old = (d.gap, d.target);
        d.aim(cell, outside);
        if old != (d.gap, d.target) {
            self.life.group_at = matches!(d.target, Target::Wait(_)).then(|| now + Duration::from_millis(350));
            self.touch(topic::SEARCH);
            self.arrange(now);
        }
    }
    /// The button is up: what was pressed is done, or what was dragged stays there.
    pub fn let_go(&mut self, middle: bool, now: Instant) {
        match std::mem::take(&mut self.life.grab) {
            Grab::Press { piece, spot, from, right, .. } => {
                self.squeeze(spot.pic.as_ref(), false, now);
                // Not if the pointer has left it, or something else is there now.
                if !self.at_spot(&piece, &spot) {
                    return;
                }
                let island = matches!(piece, What::Island(_));
                let act = match (right, middle, &spot.act) {
                    (_, true, Act::App(id)) if self.st.cfg.bar.middle_click_closes => Act::CloseApp(id.clone()),
                    (_, true, Act::App(id)) => Act::NewWindow(id.clone()),
                    (_, true, Act::Window(w)) => Act::CloseWindow(*w),
                    (_, true, Act::Web) => Act::WebWindow,
                    (_, true, _) => return,
                    (true, ..) if matches!(spot.alt, Act::None) && island => Act::Open(What::Menu(Menu::Bar)),
                    (true, ..) => spot.alt.clone(),
                    _ => spot.act.clone(),
                };
                self.act(act, from, now);
            }
            Grab::App(_) => {
                let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
                if pins != self.st.pins() {
                    self.set(|c| c.bar.pins = Some(pins));
                }
                self.arrange(now);
            }
            Grab::Pin => {
                self.life.group_at = None;
                if let Some(d) = self.st.pin_drag.take() {
                    let (all, mut pins) = (d.all, self.st.tiles_of(d.all));
                    if d.finish(&mut pins, tr("New folder")) {
                        self.set(|c| if all { c.bar.all_folders = pins.only_folders() } else { c.bar.start_pins = Some(pins) });
                    }
                }
                self.touch(topic::SEARCH);
                self.arrange(now);
            }
            Grab::Island(_) => self.arrange(now),
            Grab::None => {}
        }
        self.sides(now);
    }
    /// Whether the pointer is still on what was pressed.
    fn at_spot(&self, piece: &What, spot: &Spot) -> bool {
        self.pointer.and_then(|p| self.hit(p)).is_some_and(|(n, s)| self.pieces[n].what == *piece && s.is_some_and(|s| s.label == spot.label))
    }
    /// Something hangs on the pointer, and may be anywhere.
    pub fn holds(&self) -> bool {
        matches!(self.life.grab, Grab::Pin)
    }
    /// The app that is dragged through Start goes with the pointer.
    pub fn held(&self, p: &Painter, up: f32) {
        let Some(d) = self.st.pin_drag.as_ref().filter(|_| matches!(self.life.grab, Grab::Pin)) else { return };
        let Tile::App(id) = &d.tiles[d.from] else { return };
        let (x, y) = self.at();
        if let Some(b) = self.st.icon(id) {
            p.image_fit(&b, rect(x - 20.0, y - up - 20.0, 40.0, 40.0), 0.9);
        }
    }

    // Files from other programs.

    /// Something is held over the bar, or has left it.
    pub fn over(&mut self, at: Option<(f32, f32)>, now: Instant) {
        self.pointer = at;
        self.edge(now);
        let app = at.and_then(|p| self.hit(p)).and_then(|(_, s)| match s?.act {
            Act::App(id) => Some(id),
            _ => None,
        });
        if self.life.over.as_ref().map(|o| &o.0) != app.as_ref() {
            self.life.over = app.map(|a| (a, now + Duration::from_millis(600)));
        }
        if at.and_then(|p| self.hit(p)).is_some_and(|(n, _)| self.pieces[n].what == What::Island(Island::Pill)) && self.open.is_none() {
            let from = self.pieces.iter().find(|p| p.island() == Some(Island::Pill)).map_or(self.from, |p| p.rect(now));
            self.show(Some(What::Clips), from, now);
        }
    }
    /// Files, or a text, were let go over the bar: over an app it opens them, elsewhere they are kept.
    pub fn dropped(&mut self, what: Vec<String>, at: (f32, f32), now: Instant) {
        self.life.over = None;
        let app = self.hit(at).and_then(|(_, s)| match s?.act {
            Act::App(id) => Some(id),
            _ => None,
        });
        let files: Vec<String> = what.iter().filter(|w| w.starts_with('/')).cloned().collect();
        match app {
            Some(id) if !files.is_empty() => {
                self.starts(&id);
                os::apps::open_with(&id, files);
            }
            _ => {
                let k = if files.is_empty() { smooth_core::stash::StashKind::Text(what.join("\n")) } else { smooth_core::stash::StashKind::Files(files) };
                let gone = self.st.stash.push(k, os::util::now(), None);
                self.stash_changed(gone);
                self.say(tr("Copied"), "");
            }
        }
        self.arrange(now);
    }

    /// What is held down is forgotten.
    pub fn drop_hold(&mut self) {
        self.life.grab = Grab::None;
        self.st.pin_drag = None;
    }

    // Staying awake.

    /// The screen stays on and the computer does not go to sleep by itself, until that is switched off again.
    pub fn keep_awake(&mut self, on: bool) {
        self.awake = if on { os::power::Awake::new(tr("Stay awake")) } else { None };
        self.st.awake = self.awake.is_some();
        if on && !self.st.awake {
            self.say(tr("That did not work"), "");
        }
        // A new version, or a bar that had to start again, goes on with it. Signing out ends it.
        if let Some(f) = awake_file().filter(|_| !self.trial) {
            let _ = if self.st.awake { std::fs::write(f, "") } else { std::fs::remove_file(f) };
        }
    }
    pub fn still_awake(&mut self) {
        if awake_file().is_some_and(|f| f.exists()) {
            self.keep_awake(true);
        }
    }
}
fn awake_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("glassisle-awake"))
}

/// A thin line over all of a screen's width; a little higher beside the dock, below which the window goes on.
fn edge_line((w, h): (f32, f32), split: bool, low: bool) -> Rect {
    let high = if split && low { 6.0 } else { 2.0 };
    rect(0.0, if low { h - high } else { 0.0 }, w, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_can_be_read_on_every_strip() {
        for dark in [true, false] {
            let of = |d: bool| Palette::new(d, rgb(0x7a8b2f), 0.62).pure();
            for strip in [0x181818, 0x000000, 0xffffff, 0xeff0f1, 0x2b5797, 0x808080, 0xc0392b] {
                for k in [0.35, 0.6, 1.0] {
                    let p = inked(rgb(strip), k, of(dark), Some(of(!dark)));
                    assert!(p.text.contrast(p.tint.0) >= 4.4, "{dark} {strip:06x} {k}: {}", p.text.contrast(p.tint.0));
                }
            }
        }
        let p = inked(rgb(0x181818), 1.0, Palette::new(false, rgb(0x7a8b2f), 0.62).pure(), Some(Palette::new(true, rgb(0x7a8b2f), 0.62).pure()));
        assert!(p.dark, "a dark app beside a light bar");
    }

    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        assert_eq!(Side::of(false, false, false, true), Side::Here);
        assert_eq!(Side::of(true, true, false, false), Side::Here, "the edge has called it");
        assert_eq!(Side::of(true, false, true, false), Side::Here, "something is open");
        assert_eq!(Side::of(true, false, false, true), Side::Pill);
        assert_eq!(Side::of(true, false, false, false), Side::Gone);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
    #[test]
    fn a_called_row_takes_no_clicks_between_its_islands() {
        for (split, low) in [(true, false), (true, true), (false, false), (false, true)] {
            let r = edge_line((1920.0, 1080.0), split, low);
            assert!(r.h <= 6.0, "the gaps belong to the window below: {split} {low}");
            assert_eq!(if low { r.bottom() } else { r.y }, if low { 1080.0 } else { 0.0 });
        }
    }
    #[test]
    fn a_hop_goes_up_and_comes_back_to_the_ground() {
        assert_eq!(hop(0.0).0, 0.0);
        assert!((hop(0.36).0 - 1.0).abs() < 0.01);
        assert!(hop(0.64).0.abs() < 0.01 && hop(1.0) == (0.0, 1.0, 1.0));
    }
}
