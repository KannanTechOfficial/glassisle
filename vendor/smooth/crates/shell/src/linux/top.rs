//! The island at the top of the screen: when it is there, and what the pointer does with it. What it shows is decided in
//! `core/notch.rs`, what that looks like in `views/notch.rs`. It has a window of its own, as large as its largest form.
use crate::app::{App, Fade, Page};
use crate::parts::notch::{Call, Do, Face, Say, Tab};
use crate::state::*;
use crate::ui::{Ctx, Spot};
use crate::views::{notch as view, topic};
use crate::{layout, render};
use smooth_compose::glass::{self, Backdrop, Layer};
use smooth_compose::painter::{Painter, Pixmap, CLEAR};
use smooth_core::config::Edge;
use smooth_core::notch::{self as core, arrange, Activity, Berth, Look, Places, Scene, Side, View};
use smooth_core::{rect, Rect};
use smooth_motion::Animated;
use smooth_platform::batteries::Kind;
use smooth_platform::calls::Ringing;
use smooth_platform::power::Battery;
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// How long the pointer rests on it, on a message and at the edge until something happens, and how long it may be away.
const REST: Duration = Duration::from_millis(450);
const POINT: Duration = Duration::from_millis(160);
const PEEK: Duration = Duration::from_millis(330);
const LEAVE: Duration = Duration::from_millis(420);

struct Piece {
    face: Face,
    facts: String,
    /// Left, top, width, height.
    place: [Animated; 4],
    page: Page,
    was: Option<Page>,
    come: Fade,
    leaves: bool,
}
impl Piece {
    fn rect(&self, now: Instant) -> Rect {
        let [x, y, w, h] = self.place.map(|a| a.value(now));
        rect(x, y, w.max(1.0), h.max(1.0))
    }
    fn moves(&self, now: Instant) -> bool {
        self.place.iter().any(|a| !a.settled(now)) || self.come.at(now) < 1.0
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Wish {
    Open(Tab),
    Grow,
    /// Somebody is at the edge.
    Peek,
}
/// So far the pointer goes before a click becomes a drag, in units.
const DRAG: f32 = 8.0;
struct Haul {
    /// Where in its window it was taken, and how far that window has gone since, in pixels.
    from: (f32, f32),
    off: (f32, f32),
    going: bool,
    /// The window is where it was last told to be. Until then the pointer is said to be somewhere it is not.
    there: bool,
}
#[derive(Default)]
pub struct Top {
    berth: Option<Berth>,
    k: f32,
    pieces: Vec<Piece>,
    view: View,
    pointer: Option<(f32, f32)>,
    hover: Option<(usize, Rect, f32)>,
    grab: Option<(Slide, Rect)>,
    opens: Option<(Instant, Wish)>,
    closes: Option<Instant>,
    /// Clicked away at the edge: nothing opens until the pointer has left.
    shy: bool,
    /// Held with the button, and maybe dragged to another edge.
    haul: Option<Haul>,
    ignored: Option<u64>,
    played: bool,
    devices: core::Known,
    looked: bool,
    began: Option<Instant>,
    battery: Option<Option<Battery>>,
    px: Option<RefCell<Pixmap>>,
    /// Something looks different from what is on the screen.
    pub dirty: bool,
}

impl App {
    /// It has something to say in front of a window that fills the screen, where KWin hides it otherwise.
    pub fn top_over(&self) -> bool {
        self.covered() && self.top.view != View::Away
    }
    fn top_wanted(&self) -> bool {
        self.st.cfg.notch.on || self.st.notch.sample.is_some()
    }
    /// It is in the middle of the upper edge now, where the pill of a top bar is otherwise. Both are one: whichever has something to
    /// say is there.
    pub fn top_there(&self) -> bool {
        let n = &self.st.cfg.notch;
        self.top_wanted() && self.top.berth.is_some() && self.top.view != View::Away && n.side == Side::Top && (n.along - 0.5).abs() < 0.25
    }
    /// It says the message itself, so nobody else has to.
    pub fn top_tells(&self) -> bool {
        self.top.view == View::Moment && view::toast(&self.st).is_some()
    }
    /// Where its window belongs, in pixels, and how many of them are a unit. `None`: there is none.
    pub fn top_berth(&mut self) -> Option<(Berth, f32)> {
        // On the main screen, on the one in use, or on each.
        if !self.top_here() || !self.top_wanted() && self.top.pieces.is_empty() {
            self.top.pieces.clear();
            self.top.berth = None;
            return None;
        }
        let n = &self.st.cfg.notch;
        let k = self.scale * n.size;
        let (w, h) = ((self.screen.0 * self.scale).round() as i32, (self.screen.1 * self.scale).round() as i32);
        let strip = ((layout::strip(&self.st) * self.scale).round() as i32).min(h / 3);
        let above = self.st.cfg.bar.edge == Edge::Top && !layout::split(&self.st);
        let area = (0, if above { strip } else { 0 }, w, h - strip);
        let there = matches!((n.side, above), (Side::Top, true) | (Side::Bottom, false));
        let b = Berth::new(area, n.side, n.upright(), n.along, k, there);
        if self.top.berth != Some(b) || self.top.k != k {
            (self.top.berth, self.top.k, self.top.dirty) = (Some(b), k, true);
            self.top.pieces.clear();
        }
        Some((b, k))
    }
    /// With the colours of the island in the state, so that everything that paints uses them.
    fn in_black<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        let own = view::palette(&self.st);
        let was = std::mem::replace(&mut self.st.pal, own);
        let r = f(self);
        self.st.pal = was;
        r
    }
    fn top_page(&self, face: Face, r: Rect) -> Page {
        let k = self.top.k;
        let px = RefCell::new(Pixmap::new((r.w * k).ceil().max(1.0) as u32, (r.h * k).ceil().max(1.0) as u32).expect("it has a size"));
        let mut p = Painter::new(&px, &self.gfx.shared, k);
        let ctx = Ctx { apps: 0, monitor: 0, w: self.screen.0, h: self.screen.1 };
        let out = render::view_at(&mut p, &self.st, ctx, &What::Notch(face), rect(0.0, 0.0, r.w, r.h), None);
        Page::new(px.into_inner(), out, (r.w, r.h))
    }

    /// After every change of the state: what goes on now, and what that looks like.
    pub fn top_refresh(&mut self, now: Instant) {
        let Some((berth, _)) = self.top_berth() else { return };
        self.top_wakes(now);
        self.top_news(now);
        self.st.notch.places = Places::of(&view::running(&self.st, now));
        let known = view::known(&self.st, now);
        let stays = Duration::from_secs(self.st.cfg.notch.seconds.into());
        let watched = self.top.pointer.is_some() || self.st.notch.open.is_some();
        let seconds = self.st.cfg.notch.seconds;
        let n = &mut self.st.notch;
        if n.sample.is_none() {
            let new = core::news(&n.known, &known);
            if !new.is_empty() {
                n.news = Some(now + stays);
            }
            // Nothing gets another place under the pointer.
            if !watched && new.iter().any(|a| n.places.pill.contains(a)) {
                n.told = n.told.max(Some(now + Duration::from_secs(core::told_for(seconds, &new))));
            }
            n.known = known;
        }
        if watched {
            n.news = n.news.max(Some(now + Duration::from_secs(2)));
        }
        if n.open.and_then(Tab::activity).is_some_and(|a| !view::has(&self.st, a)) {
            self.st.notch.open = None;
        }
        let moment = view::moment(&self.st, now);
        if self.st.notch.grown && moment != Some(Activity::Messages) {
            self.st.notch.grown = false;
        }
        let (cfg, open) = (self.st.cfg.notch.clone(), self.st.notch.open);
        let scene = Scene {
            ringing: self.st.notch.ringing().is_some(),
            open: open.is_some(),
            moment,
            running: !self.st.notch.places.is_empty(),
            news: self.st.notch.sample.is_some() || self.st.notch.news.is_some_and(|t| t > now),
            when: cfg.when,
            games: cfg.games,
            full: !self.top_wanted() || self.covered(),
            game: !self.top_wanted() || self.in_game(),
            // Also while what the pill of a top bar has opened is right below it.
            taken: self.open.as_ref().is_some_and(|w| berth.bar || layout::split(&self.st) && cfg.side == Side::Top && *w != What::Start && crate::parts::overlay::panel_owner(w) == Some(smooth_core::config::Island::Pill)),
        };
        let v = View::of(scene);
        let face = match v {
            View::Away => None,
            View::Rest => Some(Face::Rest),
            View::Pill => Some(view::pill(&self.st, now)),
            View::Moment if moment == Some(Activity::Messages) && (self.st.notch.grown || view::long(&self.st, &self.gfx.shared)) => Some(Face::Grown),
            View::Moment => Some(Face::Moment),
            View::Open => open.map(Face::Open),
            View::Ringing => Some(Face::Ringing),
        };
        let was = (self.top_there(), self.top_tells());
        self.top.view = v;
        self.in_black(|a| a.top_arrange(face, open, &berth, now));
        if was != (self.top_there(), self.top_tells()) {
            self.sides(now);
        }
    }
    fn top_arrange(&mut self, face: Option<Face>, open: Option<Tab>, berth: &Berth, now: Instant) {
        let mut want: Vec<(Face, Rect)> = vec![];
        if let Some(f) = face {
            let beside = if self.top.view.has_bubbles() { self.st.notch.places.beside(open.and_then(Tab::activity)) } else { vec![] };
            let g = arrange(view::size(&self.st, &self.gfx.shared, &f), beside.len(), view::beside(&self.st, &f), berth);
            want.push((f, g.main));
            want.extend(beside.into_iter().map(Face::Bubble).zip(g.bubbles));
        }
        let spring = self.motion.island();
        let content = self.motion.content_in();
        let mut old = std::mem::take(&mut self.top.pieces);
        let bubble = |f: &Face| matches!(f, Face::Bubble(_));
        for (f, r) in want {
            let facts = view::facts(&self.st, &f);
            let goal = [r.x, r.y, r.w, r.h];
            let found = old.iter().position(|p| if bubble(&f) { p.face == f } else { !bubble(&p.face) });
            let p = match found.map(|n| old.remove(n)) {
                Some(mut p) => {
                    if p.facts != facts || p.page.size != (r.w, r.h) {
                        let page = self.top_page(f, r);
                        let before = std::mem::replace(&mut p.page, page);
                        if p.face != f {
                            (p.was, p.come) = (Some(before), Fade::new(now, content));
                        }
                        self.top.dirty = true;
                    }
                    (p.face, p.facts, p.leaves) = (f, facts, false);
                    for (a, g) in p.place.iter_mut().zip(goal).filter(|(a, g)| a.target() != *g) {
                        a.go(now, g, spring);
                        self.top.dirty = true;
                    }
                    p
                }
                None => {
                    // Down over the edge.
                    let from = berth.away(r);
                    let mut place = [from.x, from.y, r.w, r.h].map(Animated::new);
                    place.iter_mut().zip(goal).for_each(|(a, g)| drop(a.go(now, g, spring)));
                    self.top.dirty = true;
                    Piece { face: f, facts, place, page: self.top_page(f, r), was: None, come: Fade::new(now, Duration::ZERO), leaves: false }
                }
            };
            self.top.pieces.push(p);
        }
        for mut p in old {
            if !p.leaves {
                let to = berth.away(p.rect(now));
                p.place[0].go(now, to.x, spring);
                p.place[1].go(now, to.y, spring);
                (p.leaves, self.top.dirty) = (true, true);
            }
            if p.moves(now) {
                self.top.pieces.push(p);
            } else {
                self.top.dirty = true;
            }
        }
        self.fetch();
        self.top_point();
    }
    /// Things that have just happened, found by comparing with the last time.
    fn top_news(&mut self, now: Instant) {
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        if playing {
            self.st.notch.paused = None;
        } else if self.top.played {
            self.st.notch.paused = Some(now);
        }
        self.top.played = playing;
        if let Some(was) = self.top.battery.replace(self.st.battery) {
            let is = self.st.battery;
            let low = core::turned_low(was.map(|b| b.percent), is.map(|b| b.percent), is.is_some_and(|b| b.plugged));
            let plugged = matches!((was, is), (Some(w), Some(i)) if !w.plugged && i.plugged);
            if low {
                self.st.notch.empty = Some(now);
            }
            if low || plugged && !self.quiet() {
                self.top_say(Say::Battery, now);
            }
        }
        let kept = Duration::from_secs(self.st.cfg.notch.seconds.into());
        self.st.notch.fresh.retain(|f| now < f.1 + kept);
        self.st.notch.says.take_if(|s| s.1 <= now);
        self.st.notch.sample.take_if(|s| s.until.is_some_and(|t| t <= now));
    }
    fn top_say(&mut self, s: Say, now: Instant) {
        if self.st.cfg.notch.shows(s.activity()) {
            self.st.notch.says = Some((s, now + Duration::from_secs(self.st.cfg.notch.seconds.into())));
        }
    }
    /// The devices have been asked again. What is worth a word is up to `Known`.
    pub fn top_devices(&mut self) {
        if !self.st.cfg.notch.shows(Activity::Devices) {
            self.top.looked = false;
            return;
        }
        let now = Instant::now();
        let first = !std::mem::replace(&mut self.top.looked, true);
        let clock = now.duration_since(*self.top.began.get_or_insert(now)).as_secs();
        for d in self.st.devices.clone() {
            let heard = core::Heard { percent: d.percent, charging: d.charging, there: !d.away, sleeps: matches!(d.kind, Kind::Mouse | Kind::Keyboard) };
            match self.top.devices.hear(&d.key, heard, first, clock) {
                Some(core::News::Low) => {
                    self.st.notch.low = Some(now);
                    self.top_say(Say::Device(d.key), now);
                }
                Some(core::News::Here) if !self.quiet() => self.top_say(Say::Device(d.key), now),
                _ => {}
            }
        }
    }
    /// A message has come that is told.
    pub fn top_message(&mut self, id: u32) {
        if id != 0 && self.st.cfg.notch.shows(Activity::Messages) {
            self.st.notch.fresh.retain(|f| f.0 != id);
            self.st.notch.fresh.push((id, Instant::now()));
        }
    }
    pub fn ringing(&mut self, r: Option<Ringing>) {
        let r = r.filter(|r| self.st.cfg.notch.shows(Activity::Calls) && self.top.ignored != Some(r.id));
        self.st.notch.call = r.map(Call::new);
    }

    pub fn top_do(&mut self, d: Do) {
        match d {
            Do::Open(tab) => self.top_open(tab),
            Do::Answer(_) | Do::Decline(_) if self.st.notch.sample.is_some() => self.st.notch.sample = None,
            Do::Answer(id) | Do::Decline(id) => {
                let Some(c) = self.st.notch.call.take_if(|c| c.call.id == id) else { return };
                self.top.ignored = Some(id);
                let yes = matches!(d, Do::Answer(_));
                if !self.answer(id, yes) && yes && !c.call.source.is_empty() {
                    // It cannot be done from here, so the program itself comes.
                    self.act(Act::App(c.call.source.clone()), self.from, Instant::now());
                }
            }
        }
    }
    fn top_open(&mut self, tab: Tab) {
        let n = &mut self.st.notch;
        (n.open, n.on, n.grown) = (Some(tab), 0, false);
        self.top.opens = None;
    }
    pub fn top_close(&mut self) {
        let (was, grown) = (self.st.notch.open.take(), std::mem::take(&mut self.st.notch.grown));
        if was == Some(Tab::One(Activity::Messages)) || grown {
            // Somebody has read them.
            self.st.notch.fresh.clear();
        }
        if was == Some(Tab::One(Activity::Devices)) {
            self.st.notch.low = None;
        }
        if was == Some(Tab::One(Activity::Charging)) {
            self.st.notch.empty = None;
        }
        (self.top.opens, self.top.closes) = (None, None);
    }
    /// What opens when nobody says what.
    fn top_first(&self) -> Tab {
        let first = self.st.notch.places.all().find(|a| a.opens() && *a != Activity::Events);
        let music = || view::track(&self.st).filter(|_| self.st.cfg.notch.shows(Activity::Music)).map(|_| Tab::One(Activity::Music));
        first.map(Tab::One).or_else(music).unwrap_or(Tab::Day)
    }
    /// Asked for by its shortcut: open it, or close it.
    pub fn top_toggle(&mut self) {
        if self.st.notch.open.is_some() {
            self.top_close();
        } else {
            self.top_open(self.top_first());
            self.top.closes = Some(Instant::now() + Duration::from_secs(8));
        }
    }
    /// Show something made up for a few seconds.
    pub fn top_try(&mut self, what: crate::parts::notch::Try) {
        let mut s = view::sample(what);
        let now = Instant::now();
        s.until = Some(now + Duration::from_secs(8));
        self.st.notch.sample = Some(Box::new(s));
        self.st.notch.told = Some(now + Duration::from_secs(4));
    }

    // Time.

    /// When something of it is over, or due.
    pub fn top_next(&self) -> Option<Instant> {
        self.top.berth?;
        let n = &self.st.notch;
        let now = Instant::now();
        let after = |t: Option<Instant>, a: Activity| t.map(|t| t + Duration::from_secs(core::stays_for(a)));
        let all = [
            n.says.as_ref().map(|s| s.1),
            n.sample.as_ref().and_then(|s| s.until),
            after(n.paused, Activity::Music),
            after(n.low, Activity::Devices),
            after(n.empty, Activity::Charging),
            n.fresh.first().map(|f| f.1 + Duration::from_secs(self.st.cfg.notch.seconds.into())),
            n.news,
            n.told,
        ];
        let mine = [self.top.opens.map(|o| o.0), self.top.closes];
        all.into_iter().flatten().filter(|t| *t > now).chain(mine.into_iter().flatten()).min()
    }
    fn top_wakes(&mut self, now: Instant) {
        if let Some((_, w)) = self.top.opens.take_if(|o| o.0 <= now) {
            match w {
                Wish::Open(t) => self.top_open(t),
                Wish::Grow => (self.st.notch.grown, self.st.notch.on) = (true, 0),
                Wish::Peek if self.top.pointer.is_some() && !self.top.shy => {
                    if self.st.cfg.notch.when == core::When::News && !self.st.notch.places.is_empty() {
                        // What still goes on comes back.
                        self.st.notch.news = Some(now + Duration::from_secs(2));
                    } else {
                        self.top_open(self.top_first());
                        // It leaves again unless the pointer comes to it.
                        self.top.closes = Some(now + LEAVE * 3);
                    }
                }
                Wish::Peek => {}
            }
        }
        if self.top.closes.take_if(|t| *t <= now).is_some() && self.top.pointer.is_none() && self.top.grab.is_none() {
            self.top_close();
            if let Some(t) = self.st.toast.as_mut().filter(|t| self.st.cfg.notch.shows(view::kind_of(t))) {
                t.until = t.until.min(now + Duration::from_millis(900));
            }
        }
    }

    // The pointer.

    fn top_hit(&self, (x, y): (f32, f32)) -> Option<(usize, Option<Spot>)> {
        let now = Instant::now();
        let n = self.top.pieces.iter().position(|p| !p.leaves && p.rect(now).contains(x, y))?;
        let (p, r) = (&self.top.pieces[n], self.top.pieces[n].rect(now));
        Some((n, p.page.out.spots.iter().rev().find(|s| s.r.contains(x - r.x, y - r.y)).cloned()))
    }
    fn top_point(&mut self) {
        let hit = self.top.pointer.and_then(|p| self.top_hit(p));
        let hover = hit.and_then(|(n, s)| s.and_then(|s| Some((n, s.r, s.glow?))));
        self.top.dirty |= hover != self.top.hover;
        self.top.hover = hover;
    }
    /// `to` is in pixels of its window.
    pub fn top_moved(&mut self, to: Option<(f32, f32)>) {
        let now = Instant::now();
        let k = self.top.k.max(0.1);
        self.top.pointer = to.map(|(x, y)| (x / k, y / k));
        if let (Some((slide, r)), Some((x, _))) = (self.top.grab.clone(), self.top.pointer) {
            return self.slide(&slide, ((x - r.x) / r.w).clamp(0.0, 1.0));
        }
        if to.is_none() {
            // As long as the button is down, the pointer stays with the window: it was let go somewhere else.
            self.top_let_go();
        }
        if let (Some(h), Some(to)) = (self.top.haul.as_mut(), to) {
            let d = (to.0 - h.from.0, to.1 - h.from.1);
            h.going |= d.0.hypot(d.1) > DRAG * k;
            if h.going {
                if h.there && d != (0.0, 0.0) {
                    (h.off, h.there) = ((h.off.0 + d.0, h.off.1 + d.1), false);
                }
                (self.top.opens, self.top.closes, self.top.hover) = (None, None, None);
            }
            return;
        }
        self.top_point();
        let Some(at) = self.top.pointer else {
            (self.top.opens, self.top.shy) = (None, false);
            self.top.closes = Some(now + LEAVE);
            return;
        };
        let Some((n, _)) = self.top_hit(at) else {
            if self.top.pieces.is_empty() && self.top.opens.is_none() && self.st.cfg.notch.hover {
                self.top.opens = Some((now + PEEK, Wish::Peek));
            }
            return;
        };
        self.top.closes = None;
        if self.st.cfg.notch.shows(Activity::Messages) && self.top.view == View::Moment {
            // A message does not leave while somebody points at it.
            if let Some(t) = &mut self.st.toast {
                t.until = t.until.max(now + Duration::from_secs(60));
            }
        }
        if self.top.opens.is_none() && self.st.notch.open.is_none() && self.top.view != View::Ringing {
            let wish = match self.top.pieces[n].face {
                Face::Moment if view::moment(&self.st, now) == Some(Activity::Messages) => Some((POINT, Wish::Grow)),
                Face::Bubble(a) if a.opens() => Some((REST, Wish::Open(Tab::One(a)))),
                Face::Pill | Face::Icons | Face::Rest => Some((REST, Wish::Open(self.top_first()))),
                _ => None,
            };
            self.top.opens = wish.filter(|_| self.st.cfg.notch.hover).map(|(t, w)| (now + t, w));
        }
    }
    pub fn top_hand(&self) -> bool {
        self.top.hover.is_some()
    }
    /// How far it was dragged from its place, in pixels.
    pub fn top_off(&self) -> (i32, i32) {
        self.top.haul.as_ref().filter(|h| h.going).map_or((0, 0), |h| (h.off.0.round() as i32, h.off.1.round() as i32))
    }
    /// Nobody will say any more that the button is up, so it goes back to its place.
    pub fn top_let_go(&mut self) {
        self.top.dirty |= self.top.haul.take().is_some_and(|h| h.going);
    }
    /// Its window is where it was told to be.
    pub fn top_came(&mut self) {
        if let Some(h) = &mut self.top.haul {
            h.there = true;
        }
    }
    /// It was let go: from there to the nearest edge, where it stays from now on.
    fn top_land(&mut self, off: (f32, f32)) {
        let (Some(b), k, now) = (self.top.berth, self.top.k, Instant::now()) else { return };
        let Some(r) = self.top.pieces.iter().find(|p| !p.leaves && !matches!(p.face, Face::Bubble(_))).map(|p| p.rect(now)) else { return };
        let mid = ((b.at.0 as f32 + off.0 + r.cx() * k) as i32, (b.at.1 as f32 + off.1 + r.cy() * k) as i32);
        let (w, h) = ((self.screen.0 * self.scale).round() as i32, (self.screen.1 * self.scale).round() as i32);
        let (side, along) = core::nearest((0, 0, w, h), mid);
        self.set(|c| (c.notch.side, c.notch.along) = (side, along));
        // It comes out of the new edge.
        (self.top.berth, self.top.pointer, self.top.dirty) = (None, None, true);
        self.top.pieces.clear();
        self.sides(now);
    }
    pub fn top_pressed(&mut self, right: bool, now: Instant) {
        let Some(at) = self.top.pointer else { return };
        let slides = || matches!(self.top_hit(at), Some((_, Some(Spot { act: Act::Slide(_), .. }))));
        if !right && self.top_hit(at).is_some() && !slides() {
            let k = self.top.k;
            self.top.haul = Some(Haul { from: (at.0 * k, at.1 * k), off: (0.0, 0.0), going: false, there: true });
            return;
        }
        self.top_clicked(right, now);
    }
    fn top_clicked(&mut self, right: bool, now: Instant) {
        let Some(at) = self.top.pointer else { return };
        let Some((n, spot)) = self.top_hit(at) else {
            self.top.shy = true;
            return;
        };
        let Some(s) = spot else {
            if let Face::Pill | Face::Icons | Face::Rest = self.top.pieces[n].face {
                self.top_open(self.top_first());
            }
            return;
        };
        let p = self.top.pieces[n].rect(now);
        let r = s.r.offset(p.x, p.y);
        if let (Act::Slide(slide), false) = (&s.act, right) {
            self.top.grab = Some((slide.clone(), r));
            return self.slide(slide, ((at.0 - r.x) / r.w).clamp(0.0, 1.0));
        }
        let b = self.top.berth.map_or((0, 0, 0, 0), |b| b.at);
        let (k, big) = (self.top.k / self.scale, self.scale);
        let on_screen = rect(b.0 as f32 / big + r.x * k, b.1 as f32 / big + r.y * k, r.w * k, r.h * k);
        self.act(if right { s.alt } else { s.act }, on_screen, now);
        self.touch(topic::VIEW);
    }
    pub fn top_released(&mut self) {
        match self.top.haul.take() {
            Some(h) if h.going => return self.top_land(h.off),
            Some(_) => return self.top_clicked(false, Instant::now()),
            None => {}
        }
        if let Some((Slide::Seek, _)) = self.top.grab.take() {
            self.seek();
        }
    }

    /// All of it that does something, and where on the screen, for screen readers.
    pub fn top_spots(&self) -> Vec<(String, Spot, Rect)> {
        let (Some(b), now) = (self.top.berth, Instant::now()) else { return vec![] };
        let (k, big) = (self.top.k / self.scale, self.scale);
        let one = |p: &Piece, s: &Spot| {
            let (at, name) = (p.rect(now), format!("{:?}", p.face));
            let r = s.r.offset(at.x, at.y);
            (name, s.clone(), rect(b.at.0 as f32 / big + r.x * k, b.at.1 as f32 / big + r.y * k, r.w * k, r.h * k))
        };
        self.top.pieces.iter().filter(|p| !p.leaves).flat_map(|p| p.page.out.spots.iter().map(move |s| one(p, s))).collect()
    }

    // Pictures.

    pub fn top_moves(&self, now: Instant) -> bool {
        self.top.pieces.iter().any(|p| p.moves(now))
    }
    /// What takes clicks, in pixels of its window.
    pub fn top_region(&self, now: Instant) -> Vec<(i32, i32, i32, i32)> {
        let (Some(b), k) = (self.top.berth, self.top.k) else { return vec![] };
        let all: Vec<_> = self.top.pieces.iter().filter(|p| !p.leaves).map(|p| p.rect(now)).map(|r| ((r.x * k) as i32, (r.y * k) as i32, (r.w * k).ceil() as i32, (r.h * k).ceil() as i32)).collect();
        let calls = all.is_empty() && self.st.cfg.notch.on && self.st.cfg.notch.hover && !b.bar;
        if calls {
            let (l, t, r, b) = b.doorstep(k);
            return vec![(l, t, r - l, b - t)];
        }
        all
    }
    pub fn top_paint(&mut self, now: Instant) -> Option<&mut Pixmap> {
        let b = self.top.berth?;
        let k = self.top.k;
        let (w, h) = (b.at.2.max(1) as u32, b.at.3.max(1) as u32);
        let mut cell = self.top.px.take().filter(|p| (p.borrow().width(), p.borrow().height()) == (w, h)).unwrap_or_else(|| RefCell::new(Pixmap::new(w, h).expect("it has a size")));
        self.top.dirty = false;
        let glassy = self.st.cfg.notch.look == Look::Glass;
        self.in_black(|a| {
            let px = cell.get_mut();
            px.fill(CLEAR);
            // Where it hangs from the edge, the glass goes on above that, further than it ever swings.
            let shape = |p: &Piece| {
                let (r, q) = (p.rect(now), view::radius(&p.face));
                let up = if b.floats() { 0.0 } else { q + 24.0 };
                (rect(r.x, r.y - up, r.w, r.h + up), q)
            };
            for p in &a.top.pieces {
                a.shadow.paint(px, shape(p).0.scale(k));
            }
            for p in &a.top.pieces {
                let (r, q) = shape(p);
                let own = p.rect(now);
                let corner = |s: (f32, f32)| (((own.cx() - s.0 / 2.0) * k).round() as i32, (own.y * k).round() as i32);
                let come = p.come.at(now);
                let mut layers = vec![];
                if let Some(w) = p.was.as_ref().filter(|_| come < 0.4) {
                    layers.push(Layer { px: &w.px, at: corner(w.size), opacity: 1.0 - come / 0.4 });
                }
                let show = if p.was.is_some() { ((come - 0.3) / 0.7).max(0.0) } else { 1.0 };
                layers.push(Layer { px: &p.page.px, at: corner(p.page.size), opacity: show });
                glass::body(px, r.scale(k), q * k, &Backdrop::Solid, &a.st.pal, 0.0, &layers);
            }
            let painter = Painter::new(&cell, &a.gfx.shared, k);
            for p in a.top.pieces.iter().filter(|_| glassy) {
                let (r, q) = shape(p);
                glass::rim(&painter, r, q, &a.st.pal);
            }
            if let Some((n, r, q)) = a.top.hover.filter(|h| h.0 < a.top.pieces.len()) {
                let at = a.top.pieces[n].rect(now);
                painter.fill(r.offset(at.x, at.y), q, a.st.pal.glow);
            }
        });
        for p in self.top.pieces.iter_mut().filter(|p| p.come.at(now) >= 1.0) {
            p.was = None;
        }
        self.top.px = Some(cell);
        self.top.px.as_mut().map(RefCell::get_mut)
    }
}
