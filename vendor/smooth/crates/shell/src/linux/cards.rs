//! The cards on the wallpaper: what `desk.rs` does on Windows with a window for each of them is one surface here, below all windows
//! and as large as the screen, of which only the cards take clicks. What they look like is in `views/desk.rs`, where they go in
//! `core/desk.rs`.
use crate::app::{App, Msg};
use crate::desk::{self as own, DeskState, Do};
use crate::state::*;
use crate::ui::{Out, Role, Spot};
use crate::views::desk::{self as view, Card};
use crate::views::topic;
use smooth_compose::painter::{Pixmap, CLEAR};
use smooth_core::config::Edge;
use smooth_core::desk::{self, CardSize, CardStyle, Item, Kind};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::lattice::Lattice;
use smooth_core::{rect, Rect};
use smooth_motion::Animated;
use smooth_platform as os;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long a second click counts as "yes", and how long after the last letter a note is written to the disk.
const SURE: Duration = Duration::from_secs(4);
const KEEP: Duration = Duration::from_millis(1500);
/// How far the pointer goes before a folder that looks like an icon comes along.
const CARRY: f32 = 6.0;

struct Pane {
    card: Card,
    r: Rect,
    unit: f32,
    out: Out,
    /// What is painted for it, premultiplied RGBA, and where.
    px: Vec<u8>,
    at: Rect,
    stamp: u64,
}
impl Pane {
    fn units(&self) -> (f32, f32) {
        (self.r.w / self.unit, self.r.h / self.unit)
    }
    fn point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x - self.r.x) / self.unit, (y - self.r.y) / self.unit)
    }
}
struct Tools {
    r: Rect,
    unit: f32,
    out: Out,
    px: Vec<u8>,
    stamp: u64,
}
#[derive(Clone, Default, PartialEq)]
enum Grab {
    #[default]
    None,
    /// A click on something with this name, and where it began.
    Press(String, (f32, f32)),
    Move(usize, f32, f32),
    Corner(usize),
    Remove(usize),
    Text(usize),
}
#[derive(Default)]
pub struct Cards {
    panes: Vec<Pane>,
    tools: Option<Tools>,
    grab: Grab,
    pointer: Option<(f32, f32)>,
    /// All of it as it is on the screen, and what it was put together from.
    px: Option<Pixmap>,
    items: Vec<Item>,
    size: (f32, f32, f32, bool),
    /// 0: they are away, 1: they are there.
    show: Option<Animated>,
    idle: bool,
    /// What Plasma was told about its icons last.
    bare: Option<bool>,
    asked_until: Option<Instant>,
    keep_at: Option<Instant>,
    /// Something looks different from what is on the screen.
    pub dirty: bool,
}

/// The parts of the state a card shows.
fn topics(k: Kind) -> u32 {
    use topic::*;
    match k {
        Kind::Title | Kind::Clock => CLOCK,
        Kind::Calendar => CLOCK | AGENDA,
        Kind::Todo => LISTS,
        Kind::Note => EDIT,
        Kind::Weather => WEATHER,
        Kind::Music => MEDIA,
        Kind::System => STATS,
        Kind::Batteries => POWER,
        Kind::Power => VIEW,
        Kind::Picture => ICONS,
        Kind::Folder => ICONS | APPS | VIEW,
        Kind::Lyrics => MEDIA | WORDS | VIEW,
    }
}
/// Takes in what something says about itself, without writing it down first.
#[derive(Default)]
struct Sum(std::hash::DefaultHasher);
impl std::fmt::Write for Sum {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}
impl Sum {
    fn add(&mut self, what: impl std::fmt::Debug) -> &mut Sum {
        use std::fmt::Write;
        let _ = write!(self, "{what:?};");
        self
    }
}

/// Changes when all cards would look different: colours, glass, words.
fn world(st: &State, walls: u64) -> u64 {
    let (look, general) = (&st.cfg.look, &st.cfg.general);
    let mut s = Sum::default();
    s.add(st.pal).add(st.accent).add((st.look.transparency, st.look.accent, st.h24(), general.week_starts_monday));
    s.add((&look.accent, look.tint, &look.font, look.album_colour)).add(smooth_core::i18n::language_code()).add((walls, st.desk.arranging));
    s.0.finish()
}
/// Changes when this card would look different. `world`: see there. It does not count the seconds of a clock.
fn stamp(st: &State, card: &Card, world: u64, r: Rect, unit: f32) -> u64 {
    let i = &card.item;
    let mut s = Sum::default();
    s.add((world, r, unit, card.n)).add(i).add(st.desk.arranging && st.desk.chosen == Some(card.n));
    let h = &mut s.0;
    match i.kind {
        Kind::Title => st.today().days().hash(h),
        Kind::Clock => (st.now.div_euclid(60)).hash(h),
        Kind::Todo => drop(s.add(&st.todos)),
        Kind::Weather => drop(s.add(&st.weather).add(&st.cfg.weather)),
        Kind::System => drop(s.add(&st.stats).add(&st.cpu)),
        Kind::Batteries => drop(s.add(st.battery).add(&st.devices).add(&st.cfg.bar.device_names)),
        Kind::Power => drop(s.add(st.desk.asked.filter(|a| a.0 == card.n))),
        Kind::Picture => st.icons.borrow().get(&format!("{}{}", view::PICTURE, i.file)).map(|b| b.as_ref().map(Rc::as_ptr)).hash(h),
        Kind::Lyrics => {
            let on = crate::views::player::to_show(st);
            s.add(on);
            if on {
                s.add((crate::views::player::step(st), st.track.as_ref().map(|t| &t.title), st.lyrics.as_ref().map(|l| l.lines.len())));
            }
        }
        Kind::Folder => {
            s.add(st.desk.over == Some(card.n)).add(st.desk.open == Some(card.n)).add(st.desk.play.iter().find(|p| p.n == card.n)).add(st.desk.icon);
            let icons = st.icons.borrow();
            for id in &i.apps {
                let own = st.cfg.bar.icons.get(id);
                s.add((own, st.app(id).map(|a| &a.name), icons.get(own.unwrap_or(id)).map(|b| b.as_ref().map(Rc::as_ptr))));
            }
        }
        Kind::Calendar => {
            let today = st.today();
            today.days().hash(h);
            (0..today.month_len() as i64).for_each(|n| st.agenda(smooth_core::date::Date::new(today.y, today.m, 1).add(n)).is_empty().hash(h));
        }
        Kind::Music => {
            st.track.as_ref().map(|t| (&t.title, &t.artist, t.playing, t.can_next, t.can_prev)).hash(h);
            st.cover.as_ref().map(|c| Rc::as_ptr(&c.1)).hash(h);
        }
        Kind::Note => {
            st.today().days().hash(h);
            if let Some(t) = st.drafts.get(&Field::Desk).filter(|_| st.desk.writing == Some(card.n)) {
                (t.display_text(), t.display_caret(), t.selection()).hash(h);
            }
        }
    }
    s.0.finish()
}

fn whole(r: Rect) -> Rect {
    rect(r.x.round(), r.y.round(), r.w.round().max(1.0), r.h.round().max(1.0))
}
/// One picture onto another, as much of it as `share` says.
fn lay(to: &mut Pixmap, px: &[u8], at: Rect, share: f32) {
    let (tw, th) = (to.width() as i32, to.height() as i32);
    let (x, y, w, h) = (at.x as i32, at.y as i32, at.w as i32, at.h as i32);
    let share = (share.clamp(0.0, 1.0) * 255.0) as u32;
    let data = to.data_mut();
    for row in 0..h {
        if !(0..th).contains(&(y + row)) {
            continue;
        }
        for col in 0..w {
            if !(0..tw).contains(&(x + col)) {
                continue;
            }
            let from = &px[((row * w + col) * 4) as usize..][..4];
            if from[3] == 0 {
                continue;
            }
            let into = &mut data[(((y + row) * tw + x + col) * 4) as usize..][..4];
            let left = 255 - from[3] as u32 * share / 255;
            for i in 0..4 {
                into[i] = (from[i] as u32 * share / 255 + into[i] as u32 * left / 255).min(255) as u8;
            }
        }
    }
}

impl App {
    /// The free part of the screen, in pixels.
    fn desk_area(&self) -> Rect {
        let k = self.scale;
        let strip = crate::layout::strip(&self.st);
        if crate::layout::split(&self.st) {
            let head = crate::layout::HEAD_STRIP;
            return rect(0.0, head * k, self.screen.0 * k, (self.screen.1 - head - strip) * k);
        }
        let above = self.st.cfg.bar.edge == Edge::Top;
        rect(0.0, if above { strip * k } else { 0.0 }, self.screen.0 * k, (self.screen.1 - strip) * k)
    }
    /// Are there any?
    pub fn cards_on(&self) -> bool {
        self.st.cfg.desktop.on && !self.guest
    }
    fn cards_here(&self) -> bool {
        self.st.cfg.desktop.shown == desk::Shown::Always || self.st.desk.arranging || self.st.desk.writing.is_some() || self.cards.idle
    }
    /// After so many seconds without a key or the mouse somebody has to say so. `None`: nobody wants to know.
    pub fn cards_wait(&self) -> Option<u32> {
        let d = &self.st.cfg.desktop;
        (d.on && d.shown == desk::Shown::Idle || d.blur || d.icons == desk::Icons::Idle).then_some(d.icons_after)
    }
    /// Nobody uses the computer, and all but the cards and the bar is to be blurred.
    pub fn cards_veil(&self) -> bool {
        self.cards.idle && self.st.cfg.desktop.blur && self.blurs && !self.st.desk.arranging && !self.covered()
    }
    /// Whether the desktop of Plasma shows its icons.
    pub fn icons_wish(&mut self) {
        let hide = match self.st.cfg.desktop.icons {
            desk::Icons::Show => false,
            desk::Icons::Idle => self.cards.idle,
            desk::Icons::Hide => true,
        };
        if !self.trial && self.cards.bare.replace(hide) != Some(hide) {
            // One after the other: the last wish counts.
            static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
            std::thread::spawn(move || {
                let _turn = TURN.lock();
                crate::kde::icons(hide)
            });
        }
    }
    pub fn cards_idle(&mut self, on: bool) {
        // Somebody looks at a film.
        let film = on && !self.st.awake && os::power::kept_awake();
        self.cards.idle = on && !film && self.idles();
        self.cards.dirty = true;
        self.icons_wish();
    }
    fn lattice(&self) -> Lattice {
        let k = self.dense;
        Lattice::new((desk::ICON_CELL.0 * k, desk::ICON_CELL.1 * k), 48.0 * k, &[], self.desk_area())
    }
    fn card_px(&self, card: &Card, unit: f32) -> (f32, f32) {
        let (w, h) = if card.small_folder() { desk::ICON_CELL } else { view::size(&self.st, &self.gfx.shared, card) };
        let k = if card.small_folder() { self.dense } else { unit };
        (w * k, h * k)
    }

    /// After every change of the state: have the right cards in the right places, and paint those that look different.
    pub fn cards_refresh(&mut self, now: Instant) {
        if !self.cards_on() {
            if !self.cards.panes.is_empty() {
                let (idle, bare) = (self.cards.idle, self.cards.bare);
                (self.cards, self.st.desk) = (Cards { idle, bare, dirty: true, ..Cards::default() }, DeskState::default());
            }
            return;
        }
        if self.cards.asked_until.take_if(|t| *t <= now).is_some() {
            self.st.desk.asked = None;
        }
        if self.cards.keep_at.is_some_and(|t| t <= now) {
            self.keep_note(false);
        }
        self.st.desk.open = match self.open {
            Some(What::Folder(n)) => Some(n),
            _ => None,
        };
        let goal = if self.cards_here() { 1.0 } else { 0.0 };
        let (spring, still) = (self.motion.panel(), self.motion.reduced);
        let show = self.cards.show.get_or_insert_with(|| Animated::new(if still { goal } else { 0.0 }));
        if show.target() != goal {
            show.go(now, goal, spring);
            self.cards.dirty = true;
        }
        let area = self.desk_area();
        let unit = own::unit_of(area, self.dense);
        let size = (area.w, area.h, self.dense, area.y > 0.0);
        let moving = matches!(self.cards.grab, Grab::Move(..) | Grab::Corner(_));
        let grown = |a: &App| a.cards.panes.iter().any(|p| p.card.item.kind == Kind::Title && (a.card_px(&p.card, unit).0.round() - p.r.w).abs() > 1.0);
        if self.cards.size != size || self.cards.items != self.st.cfg.desktop.items || !moving && grown(self) {
            let mut old = std::mem::take(&mut self.cards.panes);
            let all: Vec<(usize, Item)> = self.st.cfg.desktop.on(false).map(|(n, i)| (n, i.clone())).collect();
            for (n, item) in all {
                let card = Card { item, n, light_ink: true };
                let r = desk::place(&card.item, self.card_px(&card, unit), area);
                let r = whole(if card.small_folder() { self.lattice().near(r) } else { r });
                // Those that stay as they are keep what is painted.
                let pane = match old.iter().position(|p| p.card.n == n && p.r == r && p.unit == unit) {
                    Some(i) => Pane { card, ..old.remove(i) },
                    None => Pane { at: r, card, r, unit, out: Out::default(), px: vec![], stamp: 0 },
                };
                self.cards.panes.push(pane);
            }
            (self.cards.items, self.cards.size, self.cards.dirty) = (self.st.cfg.desktop.items.clone(), size, true);
        }
        if goal == 0.0 && self.cards.show.as_ref().is_none_or(|s| s.settled(now)) {
            return;
        }
        let world = world(&self.st, self.wall.as_ref().map_or(0, |w| Rc::as_ptr(w) as usize as u64));
        for n in 0..self.cards.panes.len() {
            let p = &self.cards.panes[n];
            let mut s = stamp(&self.st, &p.card, world, p.r, p.unit);
            if p.card.item.kind == Kind::Clock && p.card.item.seconds {
                s ^= self.st.now as u64;
            }
            if s != p.stamp || p.px.is_empty() {
                self.paint_card(n, s);
            }
        }
        if self.st.desk.arranging {
            if self.cards.tools.as_ref().is_none_or(|t| t.stamp != world) {
                let (r, unit) = own::strip_place(area, self.dense);
                if let Ok((px, out)) = own::strip(&self.gfx, &self.st, r, unit) {
                    self.cards.tools = Some(Tools { r, unit, out, px: turned(px), stamp: world });
                    self.cards.dirty = true;
                }
            }
        } else if self.cards.tools.take().is_some() {
            self.cards.dirty = true;
        }
        self.fetch();
    }
    fn paint_card(&mut self, n: usize, stamp: u64) {
        let k = self.scale;
        let all = rect(0.0, 0.0, self.screen.0 * k, self.screen.1 * k);
        let wall = self.wall.clone();
        let p = &mut self.cards.panes[n];
        if let Some(b) = &wall {
            let share = rect(p.r.x / all.w, p.r.y / all.h, p.r.w / all.w, p.r.h / all.h);
            p.card.light_ink = view::light_behind(b, share) < view::LIGHT;
        }
        let glass = wall.as_deref().filter(|_| self.st.look.transparency).map(|b| (b, all));
        let at = whole(p.card.frame(p.r));
        // Not again at once, whatever comes of it.
        p.stamp = stamp;
        if let Ok((px, out)) = own::paint(&self.gfx, &self.st, &p.card, at, p.unit, glass, self.st.desk.arranging) {
            (p.px, p.out, p.at) = (turned(px), out, at);
            self.cards.dirty = true;
        }
    }
    pub fn cards_moves(&self, now: Instant) -> bool {
        self.cards.show.as_ref().is_some_and(|s| !s.settled(now))
    }
    /// What takes clicks, in pixels.
    pub fn cards_region(&self) -> Vec<Rect> {
        if !self.cards_here() {
            return vec![];
        }
        self.cards.panes.iter().map(|p| p.r).chain(self.cards.tools.as_ref().map(|t| t.r)).collect()
    }
    pub fn cards_paint(&mut self, now: Instant) -> Option<&mut Pixmap> {
        let (w, h) = ((self.screen.0 * self.scale).round() as u32, (self.screen.1 * self.scale).round() as u32);
        let mut px = self.cards.px.take().filter(|p| (p.width(), p.height()) == (w, h)).or_else(|| Pixmap::new(w, h))?;
        px.fill(CLEAR);
        let share = self.cards.show.as_ref().map_or(1.0, |s| s.value(now));
        for p in self.cards.panes.iter().filter(|p| !p.px.is_empty() && share > 0.0) {
            lay(&mut px, &p.px, p.at, share);
        }
        if let Some(t) = &self.cards.tools {
            lay(&mut px, &t.px, t.r, 1.0);
        }
        self.cards.dirty = false;
        self.cards.px = Some(px);
        self.cards.px.as_mut()
    }
    /// When there is something to do for them.
    pub fn cards_next(&self) -> Option<Instant> {
        [self.cards.asked_until, self.cards.keep_at].into_iter().flatten().min()
    }

    // The pointer and the keyboard.

    /// The topmost one there, and what of it.
    /// All of the cards that does something, and where on the screen, for screen readers.
    pub fn cards_spots(&self) -> Vec<(String, Spot, Rect)> {
        let k = self.scale;
        let one = |p: &Pane, s: &Spot| (format!("card {}", p.card.n), s.clone(), rect((p.at.x + s.r.x * p.unit) / k, (p.at.y + s.r.y * p.unit) / k, s.r.w * p.unit / k, s.r.h * p.unit / k));
        self.cards.panes.iter().flat_map(|p| p.out.spots.iter().map(move |s| one(p, s))).collect()
    }
    fn card_at(&self, at: (f32, f32)) -> Option<(usize, Option<(Spot, Rect)>)> {
        let n = self.cards.panes.iter().rposition(|p| p.r.contains(at.0, at.1))?;
        let p = &self.cards.panes[n];
        Some((n, spot(&p.out, p.at, p.unit, at)))
    }
    /// Would a click there begin with writing? Then the keyboard has to come along.
    pub fn cards_keys(&self) -> bool {
        let writes = || matches!(self.cards.pointer.and_then(|p| self.card_at(p)), Some((_, Some((Spot { act: Act::Desk(Do::Write(_)), .. }, _)))));
        self.st.desk.arranging || self.st.desk.writing.is_some() || writes()
    }
    /// A card may go while it is held: the settings were read again, or another one was removed.
    fn still_held(&mut self) {
        let n = match self.cards.grab {
            Grab::Move(n, ..) | Grab::Corner(n) | Grab::Remove(n) | Grab::Text(n) => n,
            Grab::None | Grab::Press(..) => return,
        };
        if n >= self.cards.panes.len() {
            self.cards.grab = Grab::None;
        }
    }
    pub fn cards_moved(&mut self, to: Option<(f32, f32)>) {
        self.cards.pointer = to;
        let Some((x, y)) = to else { return };
        self.still_held();
        match self.cards.grab.clone() {
            Grab::Move(n, dx, dy) => self.drag_card(n, x - dx, y - dy),
            Grab::Corner(n) => self.pull_corner(n, (x, y)),
            Grab::Text(n) => self.point_caret(n, (x, y), true),
            Grab::Press(_, from) if (x - from.0).abs().max((y - from.1).abs()) > CARRY * self.dense => {
                if let Some((n, _)) = self.card_at(from).filter(|c| self.cards.panes[c.0].card.small_folder()) {
                    let r = self.cards.panes[n].r;
                    self.cards.grab = Grab::Move(n, from.0 - r.x, from.1 - r.y);
                    self.cards_moved(to);
                }
            }
            _ => {}
        }
    }
    /// Files are held over the cards. Folders take them.
    pub fn cards_over(&mut self, at: Option<(f32, f32)>) {
        let on = at.and_then(|p| self.card_at(p)).map(|c| self.cards.panes[c.0].card.n).filter(|n| self.st.desk_folder(*n).is_some());
        if std::mem::replace(&mut self.st.desk.over, on) != on {
            self.cards.dirty = true;
        }
    }
    pub fn laid(&mut self, what: Vec<String>, at: (f32, f32), now: Instant) {
        self.cards_over(Some(at));
        self.cards.dirty = true;
        match self.st.desk.over.take() {
            Some(n) => {
                // The file of an application stands for that.
                let app = |f: &String| std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|id| f.ends_with(".desktop") && self.st.app(id).is_some());
                let ids: Vec<String> = what.iter().filter(|w| w.starts_with('/')).map(|f| app(f).unwrap_or_else(|| f.clone())).collect();
                if !ids.is_empty() {
                    self.desk_do(Do::Put(n, ids), now);
                }
            }
            // Any other card is part of the desktop, where files cannot be put by us; the list keeps them.
            None => self.dropped(what, (-1.0, -1.0), now),
        }
    }
    /// 0: an arrow, 1: a hand, 2: for text.
    pub fn cards_shape(&self) -> u8 {
        let Some(at) = self.cards.pointer else { return 0 };
        if self.st.desk.arranging {
            return 0;
        }
        match self.card_at(at) {
            Some((_, Some((s, _)))) if s.role == Role::Field => 2,
            Some((_, Some((s, _)))) if !matches!(s.act, Act::None) => 1,
            _ => 0,
        }
    }
    pub fn cards_pressed(&mut self, right: bool, now: Instant) {
        let Some(at) = self.cards.pointer else { return };
        if self.open.is_some() {
            self.show(None, self.from, now);
        }
        if let Some((s, _)) = self.cards.tools.as_ref().and_then(|t| spot(&t.out, t.r, t.unit, at)) {
            self.cards.grab = Grab::Press(s.label, at);
            return;
        }
        let Some((n, spot)) = self.card_at(at) else { return };
        let (item, small) = (self.cards.panes[n].card.n, self.cards.panes[n].units());
        if self.st.desk.arranging && !right {
            let p = &self.cards.panes[n];
            let (px, py) = p.point(at);
            let (gone, corner) = view::handles(small);
            self.cards.grab = if gone.contains(px, py) {
                Grab::Remove(n)
            } else if corner.contains(px, py) {
                Grab::Corner(n)
            } else {
                Grab::Move(n, at.0 - p.r.x, at.1 - p.r.y)
            };
            self.st.desk.chosen = Some(item);
            return;
        }
        let writes = match &spot {
            Some((Spot { act: Act::Desk(Do::Write(n)), .. }, _)) if !right => Some(*n),
            _ => None,
        };
        if self.st.desk.writing.is_some() && self.st.desk.writing != writes {
            self.keep_note(true);
        }
        match writes {
            Some(item) => {
                if self.st.desk.writing != Some(item) {
                    self.write_note(item);
                }
                self.point_caret(n, at, self.shift);
                self.cards.grab = Grab::Text(n);
            }
            None => self.cards.grab = Grab::Press(spot.map_or(String::new(), |s| s.0.label), at),
        }
    }
    pub fn cards_released(&mut self, right: bool, now: Instant) {
        let Some(at) = self.cards.pointer else { return };
        let k = self.scale;
        let unit = |r: Rect| rect(r.x / k, r.y / k, r.w / k, r.h / k);
        self.still_held();
        match std::mem::take(&mut self.cards.grab) {
            Grab::Move(n, ..) => self.drop_card(n),
            Grab::Remove(n) => {
                let p = &self.cards.panes[n];
                let (px, py) = p.point(at);
                if view::handles(p.units()).0.contains(px, py) {
                    self.desk_do(Do::Remove(p.card.n), now);
                }
            }
            Grab::Press(label, _) => {
                let tool = self.cards.tools.as_ref().and_then(|t| spot(&t.out, t.r, t.unit, at));
                let card = self.card_at(at);
                let hit = tool.or_else(|| card.as_ref().and_then(|c| c.1.clone())).filter(|s| s.0.label == label);
                if right {
                    let own = hit.and_then(|(s, _)| if let Act::Open(w @ What::Menu(_)) = s.alt { Some(w) } else { None });
                    let Some((n, _)) = card else { return };
                    let menu = own.unwrap_or(What::Menu(Menu::Card(self.cards.panes[n].card.n)));
                    return self.show(Some(menu), unit(rect(at.0, at.1, 0.0, 0.0)), now);
                }
                if let Some((s, r)) = hit {
                    self.act(s.act, unit(r), now);
                }
            }
            _ => {}
        }
    }
    /// The keyboard is elsewhere now.
    pub fn cards_left(&mut self) {
        self.keep_note(true);
        if self.st.desk.arranging && self.open.is_none() {
            self.desk_do(Do::Done, Instant::now());
        }
    }
    pub fn cards_key(&mut self, name: &str, text: Option<&str>, now: Instant) {
        let shift = self.shift;
        if self.st.desk.arranging {
            let step = if shift { 1.0 } else { desk::GAP };
            match name {
                "Escape" | "Return" | "KP_Enter" => self.desk_do(Do::Done, now),
                "Left" => self.nudge_card(-step, 0.0),
                "Right" => self.nudge_card(step, 0.0),
                "Up" => self.nudge_card(0.0, -step),
                "Down" => self.nudge_card(0.0, step),
                "Delete" => self.st.desk.chosen.into_iter().for_each(|n| self.desk_do(Do::Remove(n), now)),
                _ => {}
            }
            return;
        }
        let Some(p) = self.cards.panes.iter().find(|p| Some(p.card.n) == self.st.desk.writing) else { return };
        let area = view::note_area(p.units());
        if name == "Escape" {
            return self.keep_note(true);
        }
        let pasted = (self.ctrl && name == "v").then(|| self.board.as_ref().and_then(|b| b.text())).flatten();
        let ctrl = self.ctrl;
        let sh = &self.gfx.shared;
        let t = self.st.drafts.entry(Field::Desk).or_default();
        // Where a line up, a line down, or the ends of this line are.
        let to = |t: &TextBox, dx: Option<f32>, lines: f32| {
            let c = sh.caret_in(&t.text, view::NOTE_TEXT, 400, area.w, t.caret);
            let y = c.cy() + lines * c.h;
            if y < 0.0 {
                0
            } else {
                sh.char_in(&t.text, view::NOTE_TEXT, 400, area.w, dx.unwrap_or(c.x), y)
            }
        };
        match name {
            "Return" | "KP_Enter" => t.insert_lines("\n"),
            "Up" | "Down" => t.place(to(t, None, if name == "Up" { -1.0 } else { 1.0 }), shift),
            "Home" if ctrl => t.go(Move::Start, shift),
            "End" if ctrl => t.go(Move::End, shift),
            "Home" => t.place(to(t, Some(-1.0), 0.0), shift),
            "End" => t.place(to(t, Some(1e5), 0.0), shift),
            "Left" => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            "Right" => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            "BackSpace" => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            "Delete" => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            "a" if ctrl => t.select_all(),
            "c" | "x" if ctrl => {
                let s = t.selected();
                if name == "x" {
                    t.delete(Move::Left);
                }
                if !s.is_empty() {
                    self.act(Act::Copy(s), self.from, now);
                }
            }
            _ if ctrl => {
                let Some(s) = pasted else { return };
                t.insert_lines(&s);
            }
            _ => match text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                Some(s) => t.insert(s),
                None => return,
            },
        }
        self.cards.keep_at = Some(now + KEEP);
    }

    // Notes.

    fn write_note(&mut self, n: usize) {
        let Some(i) = self.st.cfg.desktop.items.get(n) else { return };
        self.st.drafts.insert(Field::Desk, TextBox::new(&i.text));
        (self.st.field, self.st.desk.writing) = (Some(Field::Desk), Some(n));
    }
    fn point_caret(&mut self, n: usize, at: (f32, f32), select: bool) {
        let Some(p) = self.cards.panes.get(n) else { return };
        let area = view::note_area(p.units());
        let (px, py) = p.point(at);
        let sh = &self.gfx.shared;
        let Some(t) = self.st.drafts.get_mut(&Field::Desk) else { return };
        let up = view::note_shift(sh, area, t);
        let at = if py < area.y - up { 0 } else { sh.char_in(&t.text, view::NOTE_TEXT, 400, area.w, px - area.x, py - area.y + up) };
        t.place(at, select);
    }
    /// Keep what was typed. `end`: the keyboard goes elsewhere.
    pub fn keep_note(&mut self, end: bool) {
        self.cards.keep_at = None;
        let Some(n) = self.st.desk.writing else { return };
        let text = desk::clean(self.st.draft(Field::Desk));
        if end {
            self.st.desk.writing = None;
            self.st.field.take_if(|f| *f == Field::Desk);
        }
        if self.st.cfg.desktop.items.get(n).is_some_and(|i| i.text != text) {
            let now = os::util::local_now();
            self.items(|all| (all[n].text, all[n].edited) = (text, now));
        }
        if end {
            self.st.drafts.remove(&Field::Desk);
        }
    }

    // Arranging.

    fn items(&mut self, f: impl FnOnce(&mut Vec<Item>)) {
        self.set(|c| f(&mut c.desktop.items));
    }
    fn others(&self, but: usize) -> Vec<Rect> {
        self.cards.panes.iter().enumerate().filter(|(n, _)| *n != but).map(|x| x.1.r).collect()
    }
    fn move_card(&mut self, n: usize, r: Rect) {
        let p = &mut self.cards.panes[n];
        p.r = whole(r);
        p.at = whole(p.card.frame(p.r));
        self.cards.dirty = true;
    }
    fn drag_card(&mut self, n: usize, x: f32, y: f32) {
        let (area, others) = (self.desk_area(), self.others(n));
        let Some(p) = self.cards.panes.get(n) else { return };
        let to = rect(x, y, p.r.w, p.r.h);
        // One like an icon goes into the grid when it is let go.
        let to = if p.card.small_folder() { desk::inside(to, area) } else { desk::snap(to, &others, area, p.unit) };
        self.move_card(n, to);
    }
    fn drop_card(&mut self, n: usize) {
        let Some(p) = self.cards.panes.get(n) else { return };
        let mut r = p.r;
        if p.card.small_folder() {
            r = whole(self.lattice().free(&self.others(n), Some(r)).unwrap_or(r));
            self.move_card(n, r);
        }
        let (item, area) = (self.cards.panes[n].card.n, self.desk_area());
        self.items(|all| {
            if let Some(i) = all.get_mut(item) {
                desk::put(i, r, area);
                i.screen.clear();
            }
        });
    }
    fn nudge_card(&mut self, dx: f32, dy: f32) {
        let Some(n) = self.cards.panes.iter().position(|p| Some(p.card.n) == self.st.desk.chosen) else { return };
        let (p, area) = (&self.cards.panes[n], self.desk_area());
        let to = desk::inside(p.r.offset(dx * p.unit, dy * p.unit), area);
        self.move_card(n, to);
        self.drop_card(n);
    }
    fn pull_corner(&mut self, n: usize, at: (f32, f32)) {
        let Some(p) = self.cards.panes.get(n) else { return };
        let (px, py) = p.point(at);
        let as_large = |s: CardSize| view::size(&self.st, &self.gfx.shared, &Card { item: Item { size: s, ..p.card.item.clone() }, ..p.card });
        let far = |s: CardSize| (as_large(s).0 - px).hypot(as_large(s).1 - py);
        let near = CardSize::ALL.iter().copied().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or_default();
        if near == p.card.item.size {
            return;
        }
        // It grows from the corner that stays.
        let ((w, h), item, corner, area, unit) = (as_large(near), p.card.n, (p.r.x, p.r.y), self.desk_area(), p.unit);
        self.items(|all| {
            if let Some(i) = all.get_mut(item) {
                i.size = near;
                desk::put(i, desk::inside(rect(corner.0, corner.1, w * unit, h * unit), area), area);
            }
        });
    }

    pub fn desk_do(&mut self, d: Do, now: Instant) {
        match d {
            Do::Arrange => {
                self.show(None, self.from, now);
                self.keep_note(true);
                self.st.desk.arranging = true;
                self.set(|c| c.desktop.on = true);
            }
            Do::Done => {
                (self.st.desk.arranging, self.st.desk.chosen) = (false, None);
                self.cards.grab = Grab::None;
            }
            Do::Add(kind) => {
                if self.st.cfg.desktop.items.len() >= desk::MOST {
                    return;
                }
                let style = match kind {
                    Kind::Title | Kind::Power | Kind::Lyrics => CardStyle::Plain,
                    Kind::Folder => CardStyle::Glass,
                    _ => CardStyle::Dark,
                };
                let mut item = Item { kind, style, seconds: kind == Kind::Clock, ..Default::default() };
                if kind == Kind::Folder {
                    // As on a phone: one more icon among the others.
                    item.size = CardSize::Small;
                }
                let area = self.desk_area();
                let unit = own::unit_of(area, self.dense);
                let card = Card { item: item.clone(), n: 0, light_ink: true };
                let size = self.card_px(&card, unit);
                let others = self.others(usize::MAX);
                let place = if card.small_folder() { self.lattice().free(&others, None) } else { None };
                desk::put(&mut item, place.unwrap_or_else(|| desk::free(size, &others, area)), area);
                self.st.desk.chosen = Some(self.st.cfg.desktop.items.len());
                self.items(|all| all.push(item));
            }
            Do::Remove(n) => {
                self.keep_note(true);
                self.st.desk.chosen = None;
                self.items(|all| {
                    if n < all.len() {
                        all.remove(n);
                    }
                });
            }
            Do::Size(n, s) => self.items(|all| all.get_mut(n).into_iter().for_each(|i| i.size = s)),
            Do::Style(n, s) => self.items(|all| all.get_mut(n).into_iter().for_each(|i| i.style = s)),
            Do::Seconds(n) => self.items(|all| all.get_mut(n).into_iter().for_each(|i| i.seconds ^= true)),
            Do::Write(_) => {}
            Do::Choose(n) => {
                let post = self.post.clone();
                std::thread::spawn(move || {
                    if let Some(p) = os::util::pick_file(tr("Choose a picture"), "image/png image/jpeg image/webp image/bmp image/gif") {
                        post(Msg::CardPicture(n, p));
                    }
                });
            }
            Do::NewFolder(name, apps) => {
                let d = &self.st.cfg.desktop;
                if !d.on {
                    // Whoever wants a folder there does not ask for all the other cards.
                    let own = d.items != desk::Desktop::default().items;
                    self.set(|c| {
                        c.desktop.on = true;
                        if !own {
                            c.desktop.items.clear();
                        }
                    });
                }
                let n = self.st.cfg.desktop.items.len();
                self.desk_do(Do::Add(Kind::Folder), now);
                self.name_card(n, &name);
                if self.st.desk_folder(n).is_some() {
                    self.desk_do(Do::Put(n, apps), now);
                }
            }
            Do::Put(n, what) => {
                let ids: Vec<String> = what.into_iter().filter(|id| desk::kept(id)).collect();
                self.items(|all| {
                    let Some(i) = all.get_mut(n).filter(|i| i.kind == Kind::Folder) else { return };
                    for id in ids {
                        if i.apps.len() < desk::APPS_MOST && !i.apps.contains(&id) {
                            i.apps.push(id);
                        }
                    }
                });
            }
            Do::Take(n, id) => {
                let last = self.st.desk_folder(n).is_some_and(|i| i.apps == [id.clone()]);
                if last && self.open == Some(What::Folder(n)) {
                    self.show(None, self.from, now);
                }
                self.items(|all| {
                    if last {
                        // A folder with nothing in it goes, as on a phone.
                        all.remove(n);
                    } else if let Some(i) = all.get_mut(n) {
                        i.apps.retain(|a| *a != id);
                    }
                });
            }
            Do::First(n, id) => self.items(|all| {
                if let Some(i) = all.get_mut(n).filter(|i| i.apps.contains(&id)) {
                    i.apps.retain(|a| *a != id);
                    i.apps.insert(0, id);
                }
            }),
            Do::Rename(n) => {
                let Some(name) = self.st.desk_folder(n).map(|i| crate::views::start::desk_name(i).to_string()) else { return };
                if self.open != Some(What::Folder(n)) {
                    self.show(Some(What::Folder(n)), self.from, now);
                }
                self.st.naming_folder = Some(Naming::Desk(n));
                let mut t = TextBox::new(&name);
                t.select_all();
                self.st.drafts.insert(Field::FolderName, t);
                self.st.field = Some(Field::FolderName);
            }
            Do::Session(n, s) => {
                if s != Session::Sleep && self.st.desk.asked != Some((n, s)) {
                    self.st.desk.asked = Some((n, s));
                    self.cards.asked_until = Some(now + SURE);
                    return;
                }
                (self.st.desk.asked, self.cards.asked_until) = (None, None);
                self.act(Act::Session(s), self.from, now);
            }
        }
        self.touch(topic::VIEW | topic::EDIT);
        self.arrange(now);
    }
    /// A folder on the desktop gets another name.
    pub fn name_card(&mut self, n: usize, name: &str) {
        if !name.trim().is_empty() && self.st.desk_folder(n).is_some() {
            let name = desk::clean(name.trim());
            self.items(|all| all[n].text = name);
        }
    }
    /// Another picture was chosen in the dialog.
    pub fn card_picture(&mut self, n: usize, file: String) {
        if !desk::photo(&file) {
            return self.say(tr("That did not work"), tr("Choose a photo from a drive of this computer"));
        }
        self.items(|all| {
            if let Some(i) = all.get_mut(n).filter(|i| i.kind == Kind::Picture) {
                i.file = file;
            }
        });
    }
    /// What the cards want to know of the numbers of the computer.
    pub fn cards_count(&self) -> bool {
        self.cards_on() && self.cards_here() && self.st.cfg.desktop.items.iter().any(|i| topics(i.kind) & topic::STATS != 0)
    }
}
/// What is there, and where on the screen. `at` and `unit`: of what it is painted in.
fn spot(out: &Out, at: Rect, unit: f32, (x, y): (f32, f32)) -> Option<(Spot, Rect)> {
    let s = out.spots.iter().rfind(|s| s.r.contains((x - at.x) / unit, (y - at.y) / unit))?;
    Some((s.clone(), rect(at.x + s.r.x * unit, at.y + s.r.y * unit, s.r.w * unit, s.r.h * unit)))
}
/// BGRA as RGBA.
fn turned(mut px: Vec<u8>) -> Vec<u8> {
    px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    px
}
