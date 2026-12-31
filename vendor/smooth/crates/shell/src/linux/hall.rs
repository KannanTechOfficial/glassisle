//! The window switchers with a depth, while they are open: which windows are on the stage, what the keys and the mouse do there, and
//! how everything gets back to where it was. The rules are those of `hall.rs`; where things stand is in `views::switch3d`.
use crate::app::App;
use crate::state::*;
use crate::views::switch3d::{self as look, Home, Plan, Room};
use smooth_compose::painter::{Painter, Pixmap, Shared};
use smooth_compose::space::{Cross, Deck};
use smooth_compose::stage::{self, Face, Leaf};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::config::SwitchStyle;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The corners of the windows of Plasma.
const ROUND: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Close,
    Window(isize),
    Nothing,
}
/// What it shows, to know what has changed.
#[derive(PartialEq, Default)]
struct Seen {
    list: Vec<isize>,
    chosen: usize,
    title: String,
    icon: bool,
    typed: String,
    pointed: bool,
}
/// Something in front of the windows: where, and since when.
struct Tag {
    px: Pixmap,
    at: (i32, i32),
}

pub struct Hall {
    plan: Plan,
    deck: Deck<isize>,
    /// The picture of each window, and what it was made of.
    faces: HashMap<isize, (Option<Rc<Bitmap>>, Face)>,
    behind: Pixmap,
    px: Pixmap,
    shadow: f32,
    order: Vec<isize>,
    seen: Seen,
    tags: Vec<Tag>,
    pointed: bool,
    pressed: Option<Hit>,
    pointer: Option<(f32, f32)>,
    began: Instant,
    /// Everything is on its way back since then, and will be there then.
    ends: Option<(Instant, Instant)>,
    dirty: bool,
}

/// How much of the way from `after` on, that takes `time`, is done.
fn share(since: Duration, after: Duration, time: Duration) -> f32 {
    if time.is_zero() {
        return if since >= after { 1.0 } else { 0.0 };
    }
    (since.saturating_sub(after).as_secs_f32() / time.as_secs_f32()).clamp(0.0, 1.0)
}
fn sheet(shared: &Shared, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) -> Option<Tag> {
    let px = RefCell::new(Pixmap::new(r.w.ceil().max(1.0) as u32, r.h.ceil().max(1.0) as u32)?);
    draw(&mut Painter::new(&px, shared, k));
    Some(Tag { px: px.into_inner(), at: (r.x.round() as i32, r.y.round() as i32) })
}

impl Hall {
    fn open(gfx: &Gfx, st: &State, motion: Motion, (w, h): (f32, f32), k: f32, places: &[crate::life::Place], now: Instant) -> Option<Hall> {
        let style = st.cfg.switcher.style;
        let room = Room::new(w, h, k);
        let homes = st.switch.iter().map(|s| {
            let away = |r: Rect| Home::new(&room, r, 0.0, true);
            let home = match places.iter().find(|p| p.hwnd == *s) {
                Some(p) if p.r.w > 1.0 && p.r.h > 1.0 => Home::new(&room, p.r.scale(k), if p.max || p.full { 0.0 } else { ROUND * k }, !p.seen),
                _ => away(rect(w / 4.0, h / 4.0, w / 2.0, h / 2.0)),
            };
            (*s, home)
        });
        let plan = Plan::new(style, room, st.cfg.switcher.reflections, homes.collect());
        let behind = RefCell::new(Pixmap::new(w as u32, h as u32)?);
        look::backdrop(&mut Painter::new(&behind, &gfx.shared, 1.0), st.wallpaper.as_deref());
        let mut h = Hall {
            // In the row the floor shines instead.
            shadow: if st.cfg.look.shadow && style != SwitchStyle::Cover { st.cfg.look.shadow_strength.clamp(0.0, 1.5) } else { 0.0 },
            plan,
            deck: Deck::default(),
            faces: HashMap::new(),
            px: Pixmap::new(w as u32, h as u32)?,
            behind: behind.into_inner(),
            order: st.switch.clone(),
            seen: Seen::default(),
            tags: vec![],
            pointed: false,
            pressed: None,
            pointer: None,
            began: now,
            ends: None,
            dirty: true,
        };
        // First everything where it is anyway, then off from there.
        let on = motion.assemble();
        let go = h.plan.turn(&st.switch, st.selected, st.heading, on);
        if on.is_some() {
            let there = h.plan.visible();
            let order: Vec<isize> = h.order.iter().filter(|s| there.contains(s)).copied().collect();
            h.put(&h.plan.start(&order), &[], None, Cross::Dissolve, now);
        }
        h.put(&go.wants, &go.exits, on, go.cross, now);
        Some(h)
    }
    fn put(&mut self, wants: &[smooth_compose::space::Want], exits: &[(isize, smooth_compose::space::Pose)], on: Option<smooth_motion::Spring>, cross: Cross, now: Instant) {
        let _ = self.deck.arrange::<()>(wants, exits, on, cross, |w| Ok(w.source), || now);
        self.dirty = true;
    }
    fn leaving(&self) -> bool {
        self.ends.is_some()
    }
    /// The pictures of all windows that are shown. One that has none is a card with its icon.
    fn look(&mut self, gfx: &Gfx, st: &State, shots: &HashMap<isize, Rc<Bitmap>>) {
        for (h, home) in &self.plan.homes {
            let new = shots.get(h);
            let same = |f: &(Option<Rc<Bitmap>>, Face)| match (&f.0, new) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => !self.dirty,
                _ => false,
            };
            if self.faces.get(h).is_some_and(same) {
                continue;
            }
            let face = match new {
                Some(b) => Some(Face::new(b)),
                None => sheet(&gfx.shared, rect(0.0, 0.0, home.size.0 / 2.0, home.size.1 / 2.0), 0.5, |p| look::blank(p, st, *h)).map(|t| Face::painted(&t.px)),
            };
            if let Some(f) = face {
                self.faces.insert(*h, (new.cloned(), f));
                self.dirty = true;
            }
        }
    }
    /// What is written, and the cross on the chosen window.
    fn labels(&mut self, gfx: &Gfx, st: &State) {
        let chosen = st.switch.get(st.selected);
        let now = Seen {
            list: st.switch.clone(),
            chosen: st.selected,
            title: look::title_text(st),
            icon: chosen.and_then(|h| st.owner.get(h)).is_some_and(|id| st.icon(id).is_some()),
            typed: st.draft(Field::Filter).to_string(),
            pointed: self.pointed,
        };
        if self.seen == now {
            return;
        }
        let (room, k, sh) = (self.plan.room, self.plan.room.k, &gfx.shared);
        let mut tags = vec![sheet(sh, room.title(self.plan.style, look::title_width(sh, &now.title)), k, |p| look::title(p, st))];
        if let Some((_, pose, size)) = self.plan.front() {
            tags.push(sheet(sh, room.cross(&pose, size), k, |p| look::cross(p, now.pointed)));
        }
        if !now.typed.is_empty() {
            tags.push(sheet(sh, room.typed(sh.measure(&now.typed, 15.0, 400, None).0), k, |p| look::typed(p, &now.typed)));
        }
        if self.plan.style == SwitchStyle::Cover && now.list.len() > 1 {
            let (all, own) = room.bar(now.chosen, now.list.len());
            tags.push(sheet(sh, all, k, look::track));
            tags.push(sheet(sh, own, k, look::thumb));
        }
        (self.tags, self.seen, self.dirty) = (tags.into_iter().flatten().collect(), now, true);
    }
    fn moves(&self, now: Instant) -> bool {
        self.ends.is_some() || self.deck.next().is_some() || !self.deck.left(now).is_zero() || now - self.began < Duration::from_millis(500)
    }
    /// Everything goes back to where it really is, `to` in front of the rest.
    fn land(&mut self, motion: Motion, to: Option<isize>, now: Instant) {
        let on = motion.land();
        if on.is_none() {
            self.ends = Some((now, now));
            return;
        }
        let wants = self.plan.home(&self.order, to);
        self.put(&wants, &[], on, Cross::Dissolve, now);
        // What was put away needs a moment to be there.
        let away = to.and_then(|t| self.plan.homes.get(&t)).is_some_and(|h| h.away);
        let time = self.deck.left(now).max(motion.closing()).max(if away { motion.opening() } else { Duration::ZERO });
        self.ends = Some((now, now + time));
        self.tags.clear();
    }
    fn paint(&mut self, motion: Motion, now: Instant) -> &Pixmap {
        self.deck.tidy(now);
        self.dirty = false;
        let back = match self.ends {
            Some((since, _)) => 1.0 - share(now - since, motion.closing().mul_f32(0.25), motion.closing().mul_f32(0.75)),
            None => share(now - self.began, Duration::ZERO, motion.popover()),
        };
        let leaves: Vec<Leaf> = self
            .deck
            .cards
            .iter()
            .rev()
            .filter_map(|c| Some(Leaf { pose: c.way.pose(now), size: c.size, round: self.plan.homes.get(&c.source)?.round, face: &self.faces.get(&c.source)?.1 }))
            .collect();
        let floor = self.plan.shines.then(|| self.plan.room.floor());
        stage::cards(&mut self.px, &self.behind, back, &self.plan.room.camera(), &leaves, self.shadow, floor);
        let strong = share(now - self.began, motion.content_in(), motion.popover());
        for t in self.tags.iter().filter(|_| strong > 0.0) {
            stage::lay_on(&mut self.px, &t.px, t.at, strong);
        }
        &self.px
    }
    fn hit(&self, (x, y): (f32, f32)) -> Hit {
        let near = 4.0 * self.plan.room.k;
        match self.plan.front() {
            Some((_, pose, size)) if self.plan.room.cross(&pose, size).inset(-near, -near).contains(x, y) => Hit::Close,
            _ => self.plan.at(x, y).map_or(Hit::Nothing, Hit::Window),
        }
    }
}

impl App {
    /// Do the settings ask for it?
    pub fn deep(&self) -> bool {
        self.st.cfg.switcher.style != SwitchStyle::Grid
    }
    /// `false` if the flat one is to stand in.
    pub fn hall_open(&mut self, now: Instant) -> bool {
        let k = self.scale;
        let size = ((self.screen.0 * k).round(), (self.screen.1 * k).round());
        self.hall = Hall::open(&self.gfx, &self.st, self.motion, size, k, &self.life.places, now);
        self.hall.is_some()
    }
    /// Bring it in line with what has changed. `None`: there is nothing to show. Otherwise whether to paint it.
    pub fn hall_wants(&mut self, now: Instant) -> Option<bool> {
        let there = |h: &isize| self.st.wins.iter().any(|w| w.hwnd == *h);
        let hall = self.hall.as_mut()?;
        if hall.ends.is_some_and(|e| e.1 <= now) {
            self.hall = None;
            return None;
        }
        if !hall.leaving() {
            if !self.st.switch.iter().all(there) {
                // The chosen one stays chosen, if it is still there.
                let chosen = self.st.switch.get(self.st.selected).copied();
                let left: Vec<isize> = self.st.switch.iter().filter(|h| there(h)).copied().collect();
                self.st.selected = left.iter().position(|h| Some(*h) == chosen).unwrap_or(self.st.selected.min(left.len().saturating_sub(1)));
                self.st.switch = left;
            }
            if hall.seen.list != self.st.switch || hall.seen.chosen != self.st.selected {
                let on = self.motion.shift();
                if !hall.seen.list.is_empty() || hall.plan.list != self.st.switch || hall.plan.chosen != self.st.selected {
                    let go = hall.plan.turn(&self.st.switch, self.st.selected, self.st.heading, on);
                    hall.put(&go.wants, &go.exits, on, go.cross, now);
                }
            }
            hall.labels(&self.gfx, &self.st);
            hall.look(&self.gfx, &self.st, &self.near.shots);
        }
        Some(hall.dirty || hall.moves(now))
    }
    pub fn hall_paint(&mut self, now: Instant) -> Option<&Pixmap> {
        let motion = self.motion;
        self.hall.as_mut().map(|h| h.paint(motion, now))
    }
    pub fn hall_moves(&self, now: Instant) -> bool {
        self.hall.as_ref().is_some_and(|h| h.moves(now))
    }
    /// On its way back it is only a picture: clicks are for the windows under it.
    pub fn hall_leaves(&self) -> bool {
        self.hall.as_ref().is_some_and(Hall::leaving)
    }
    pub fn hall_home(&mut self, to: Option<isize>, now: Instant) {
        let motion = self.motion;
        if let Some(h) = self.hall.as_mut().filter(|h| !h.leaving()) {
            h.land(motion, to, now);
        }
    }
    pub fn hall_moved(&mut self, at: Option<(f32, f32)>) {
        if let Some(h) = &mut self.hall {
            h.pointer = at;
            h.pointed = at.is_some_and(|p| h.hit(p) == Hit::Close);
        }
    }
    pub fn hall_hand(&self) -> bool {
        self.hall.as_ref().is_some_and(|h| h.pointer.is_some_and(|p| h.hit(p) != Hit::Nothing))
    }
    pub fn hall_pressed(&mut self) {
        if let Some(h) = &mut self.hall {
            h.pressed = h.pointer.map(|p| h.hit(p));
        }
    }
    pub fn hall_released(&mut self, now: Instant) {
        let Some(h) = self.hall.as_mut().filter(|h| !h.leaving()) else { return };
        let Some(hit) = h.pointer.map(|p| h.hit(p)).filter(|_| h.pressed.is_some()) else { return };
        if h.pressed.take() != Some(hit) {
            return;
        }
        match hit {
            Hit::Close => self.switch_key("Delete", None, now),
            Hit::Window(w) => {
                if let Some(i) = self.st.switch.iter().position(|x| *x == w) {
                    self.st.selected = i;
                    self.switch_done(now);
                }
            }
            Hit::Nothing => self.switch_over(now),
        }
    }
}
