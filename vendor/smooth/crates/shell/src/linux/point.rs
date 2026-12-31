//! What comes by itself while the pointer rests: the names of things, and pictures of the windows of an app. And the switcher, which
//! has the same pictures. The rules are those of `input.rs`.
use crate::app::{App, Msg};
use crate::state::*;
use crate::ui::Spot;
use crate::views::topic;
use crate::windows::Order;
use smooth_compose::Bitmap;
use smooth_core::edit::Move;
use smooth_core::i18n::tr;
use smooth_core::{rect, search, Rect};
use smooth_platform as os;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

const REST: Duration = Duration::from_millis(450);
const NEXT: Duration = Duration::from_millis(60);
const LEAVE: Duration = Duration::from_millis(260);
/// A quick press switches at once, without showing anything.
const QUICK: Duration = Duration::from_millis(90);
/// How soon after the last picture of a window the next one is taken, while somebody looks at it: a preview is alive. Each costs
/// KWin a picture as large as the window, so there are more of them only where something plays.
const PLAYS: Duration = Duration::from_millis(200);
const AGAIN: Duration = Duration::from_millis(500);
/// None is taken before the pointer has rested that long: KWin has the dock to move then.
const STILL: Duration = Duration::from_millis(150);
/// How long a window is in front before it is remembered, and how large.
pub const KEEP: Duration = Duration::from_millis(1200);
const KEPT: u32 = 360;
/// The switcher shows many of them.
const SELDOM: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Point {
    /// What the pointer is on.
    on: Option<(usize, String)>,
    tip_at: Option<Instant>,
    leave_at: Option<Instant>,
    /// A panel is open that came by itself. It goes with the pointer, and never gets the keyboard.
    pub soft: bool,
    pub tip: Option<(String, Rect, bool)>,
    /// The app that was clicked. Its windows are only shown by themselves once the pointer has been somewhere else.
    quiet: Option<String>,
    pub shots: HashMap<isize, Rc<Bitmap>>,
    shoot_at: Option<Instant>,
    /// When the window in front is remembered, for the time when it is put away and has no picture.
    pub keep_at: Option<Instant>,
    /// When the pointer moved last.
    stirred: Option<Instant>,
    /// Pictures are being taken since then.
    busy: Option<Instant>,
    /// All that can be switched to, and when the switcher shows itself.
    all: Vec<isize>,
    pub open_at: Option<Instant>,
    /// Whether Alt was seen to be held since then.
    held: bool,
}

impl Point {
    /// Something is clicked: whoever does that does not wait for what comes by itself.
    pub fn hush(&mut self, act: Option<&Act>) {
        self.tip_at = None;
        self.quiet = match act {
            Some(Act::App(id)) => Some(id.clone()),
            _ => None,
        };
    }
}
impl App {
    pub fn point_next(&self) -> Option<Instant> {
        let p = &self.near;
        [p.tip_at, p.leave_at, p.shoot_at, p.keep_at, p.open_at].into_iter().flatten().min()
    }
    /// The pointer has moved. `hit`: the piece it is on, whether that is open, and what of it.
    pub fn pointed(&mut self, hit: Option<(usize, bool, Option<(Act, String)>)>, now: Instant) -> bool {
        self.near.stirred = Some(now);
        let on = hit.as_ref().map(|h| (h.0, h.2.as_ref().map_or(String::new(), |s| s.1.clone())));
        if on == self.near.on {
            return false;
        }
        self.near.on = on;
        let gone = self.near.tip.take().is_some();
        self.near.tip_at = None;
        let app = match &hit {
            Some((_, false, Some((Act::App(id), _)))) => self.st.tasks.iter().find(|t| t.id == *id && !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        let something = hit.as_ref().is_some_and(|h| h.2.is_some());
        if self.near.quiet.is_some() {
            if matches!(&hit, Some((_, _, Some((Act::App(id), _)))) if self.near.quiet.as_ref() == Some(id)) {
                return gone;
            }
            self.near.quiet = None;
        }
        if self.near.soft {
            self.near.leave_at = None;
            match (&app, &self.open) {
                (Some(a), Some(What::Windows(b))) if a == b => {}
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => self.near.tip_at = Some(now + NEXT),
                _ if hit.as_ref().is_some_and(|h| h.1) => {}
                // Who pulls a slider may leave it.
                _ if self.grab.is_some() => self.near.on = None,
                _ => self.near.leave_at = Some(now + LEAVE),
            }
            if app.is_none() && something {
                self.near.tip_at = Some(now + REST);
            }
        } else if something && (self.open.is_none() || app.is_none()) {
            self.near.tip_at = Some(now + REST);
        }
        if let (Some(What::Switcher), Some((_, _, Some((Act::Window(w), _))))) = (&self.open, &hit) {
            if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                self.st.selected = i;
                self.touch(topic::VIEW);
                self.arrange(now);
                return true;
            }
        }
        if gone {
            self.arrange(now);
        }
        gone
    }
    pub fn point_tick(&mut self, now: Instant) {
        if self.near.tip_at.take_if(|t| *t <= now).is_some() {
            if let Some((act, tip, r, bar)) = self.under() {
                let app = match act {
                    Act::App(id) if bar && self.st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty()) => Some(id),
                    _ => None,
                };
                match app {
                    Some(id) if self.near.soft || self.open.is_none() => {
                        self.show(Some(What::Windows(id)), r, now);
                        self.near.soft = true;
                    }
                    Some(_) => {}
                    None => {
                        if let Some(t) = tip.filter(|t| !t.is_empty() && (!bar || self.st.cfg.bar.labels)) {
                            self.near.tip = Some((t, r, bar));
                            self.arrange(now);
                        }
                    }
                }
            }
        }
        if self.near.leave_at.take_if(|t| *t <= now).is_some() && self.near.soft {
            self.show(None, self.from, now);
        }
        if self.near.open_at.take_if(|t| *t <= now).is_some() && !self.st.switch.is_empty() {
            let (switch, selected) = (std::mem::take(&mut self.st.switch), self.st.selected);
            let all = std::mem::take(&mut self.near.all);
            let deep = self.deep();
            self.show((!deep).then_some(What::Switcher), self.from, now);
            (self.st.switch, self.st.selected, self.near.all) = (switch, selected, all);
            if deep && !self.hall_open(now) {
                self.open = Some(What::Switcher);
            }
            self.st.field = Some(Field::Filter);
            self.touch(topic::VIEW);
            self.arrange(now);
        }
        if self.near.shoot_at.take_if(|t| *t <= now).is_some() {
            self.shoot();
        }
        if self.near.keep_at.take_if(|t| *t <= now).is_some() && self.near.busy.is_none() {
            let front = self.st.wins.iter().find(|w| w.hwnd == self.st.active && !w.minimized).map(|w| w.hwnd);
            if let Some((h, uuid)) = front.and_then(|h| Some((h, self.uuids.get(&h)?.clone()))) {
                let post = self.post.clone();
                std::thread::spawn(move || {
                    if let Some(p) = os::shots::bus().and_then(|c| os::shots::window(&c, &uuid, KEPT)) {
                        post(Msg::Shot(h, p));
                    }
                });
            }
        }
    }
    /// Take the pictures that are shown now.
    pub fn shoot(&mut self) {
        let which: Vec<isize> = match &self.open {
            Some(What::Windows(id)) => self.st.owner.iter().filter(|o| o.1 == id).map(|o| *o.0).collect(),
            Some(What::Switcher) => self.st.switch.clone(),
            _ if self.deep() => self.st.switch.clone(),
            _ => return,
        };
        let most = if self.deep() && self.switches() { os::shots::LARGE } else { os::shots::MOST };
        let there = |h: &isize| self.st.wins.iter().any(|w| w.hwnd == *h && !w.minimized);
        let which: Vec<(isize, String)> = which.into_iter().filter(there).filter_map(|h| Some((h, self.uuids.get(&h)?.clone()))).collect();
        let now = Instant::now();
        let have = which.iter().all(|w| self.near.shots.contains_key(&w.0));
        if !self.switches() && have && self.near.stirred.is_some_and(|t| now - t < STILL) {
            self.near.shoot_at = Some(now + STILL);
            return;
        }
        let plays = self.st.players.iter().any(|p| p.playing);
        self.near.shoot_at = Some(now + if self.switches() || which.is_empty() { SELDOM } else if plays { PLAYS } else { AGAIN });
        // One after the other, however long that takes.
        if which.is_empty() || self.near.busy.is_some_and(|t| now - t < Duration::from_secs(2)) {
            return;
        }
        self.near.busy = Some(now);
        let post = self.post.clone();
        std::thread::spawn(move || {
            if let Some(c) = os::shots::bus() {
                which.into_iter().for_each(|(h, uuid)| {
                    if let Some(p) = os::shots::window(&c, &uuid, most) {
                        post(Msg::Shot(h, p));
                    }
                });
            }
            post(Msg::ShotsDone);
        });
    }
    pub fn shots_done(&mut self) {
        self.near.busy = None;
    }
    pub fn shot(&mut self, h: isize, p: os::image::Pixels) {
        // Not of windows that have gone meanwhile.
        let there: Vec<isize> = self.st.wins.iter().map(|w| w.hwnd).collect();
        self.near.shots.retain(|h, _| there.contains(h));
        if there.contains(&h) && self.near.shots.get(&h).is_none_or(|o| o.bgra != p.bgra) {
            self.near.shots.insert(h, Bitmap::new(p.w, p.h, p.bgra));
            if matches!(self.open, Some(What::Windows(_) | What::Switcher)) {
                self.touch(topic::VIEW | topic::APPS);
            }
        }
    }

    // The switcher.

    /// The next window, or the one before. The first time it begins.
    pub fn switch(&mut self, back: bool, now: Instant) {
        if self.st.switch.is_empty() {
            self.near.all = self.st.wins.iter().map(|w| w.hwnd).collect();
            self.st.switch = self.near.all.clone();
            (self.st.selected, self.near.held) = (0, false);
            self.st.drafts.remove(&Field::Filter);
            if self.st.switch.is_empty() {
                return;
            }
            self.near.open_at = Some(now + QUICK);
            self.hall = None;
            if self.deep() {
                // They take a moment.
                self.shoot();
            }
        }
        self.choose(if back { -1 } else { 1 }, now);
    }
    pub fn switches(&self) -> bool {
        !self.st.switch.is_empty()
    }
    fn choose(&mut self, by: isize, now: Instant) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.heading = by.signum();
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.touch(topic::VIEW);
            self.arrange(now);
        }
    }
    /// Alt is held, or it is not. When it is let go, the chosen window comes.
    pub fn alt(&mut self, held: bool, now: Instant) {
        if !self.switches() {
            return;
        }
        // Opened by a click or a command nobody holds anything.
        if !held && (self.near.held || self.near.open_at.is_some()) {
            return self.switch_done(now);
        }
        self.near.held |= held;
    }
    pub fn switch_done(&mut self, now: Instant) {
        let to = self.st.switch.get(self.st.selected).copied();
        self.hall_home(to, now);
        self.switch_over(now);
        if let Some(h) = to {
            self.orders.push(Order::Activate(h));
        }
    }
    pub fn switch_over(&mut self, now: Instant) {
        self.hall_home(None, now);
        self.st.switch.clear();
        self.near.all.clear();
        self.near.open_at = None;
        self.st.field.take_if(|f| *f == Field::Filter);
        if self.open == Some(What::Switcher) {
            self.show(None, self.from, now);
        }
    }
    pub fn switch_key(&mut self, name: &str, text: Option<&str>, now: Instant) {
        let blank = self.st.draft(Field::Filter).is_empty();
        match name {
            "Escape" => return self.switch_over(now),
            "Return" | "KP_Enter" => return self.switch_done(now),
            "Left" | "ISO_Left_Tab" => return self.choose(-1, now),
            "Right" => return self.choose(1, now),
            "Tab" => return self.choose(if self.shift { -1 } else { 1 }, now),
            "Up" | "Down" if self.hall.is_some() => return self.choose(if name == "Up" { -1 } else { 1 }, now),
            "Up" | "Down" => return self.switch_row(if name == "Up" { -1.0 } else { 1.0 }, now),
            "Delete" => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    self.orders.push(Order::Close(h));
                    self.st.switch.retain(|x| *x != h);
                    self.near.all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.touch(topic::ALL);
                    self.arrange(now);
                }
                return;
            }
            "BackSpace" => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let Some(c) = text.or(Some(name)).filter(|t| t.chars().count() == 1).and_then(|t| t.chars().next()) else { return };
                if let Some(n) = c.to_digit(10).filter(|n| blank && *n > 0) {
                    if (n as usize) <= self.st.switch.len() {
                        self.st.selected = n as usize - 1;
                        self.switch_done(now);
                    }
                    return;
                }
                if !(c.is_alphanumeric() || c == ' ') {
                    return;
                }
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || search::score(&q, &app).max(search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.near.all.iter().filter(|h| fits(h)).copied().collect();
        (self.st.switch, self.st.selected, self.st.heading) = (v, 0, 1);
        self.touch(topic::VIEW | topic::EDIT);
        self.arrange(now);
    }
    /// One row up or down.
    fn switch_row(&mut self, dy: f32, now: Instant) {
        let Some(all) = self.pieces.iter().find(|p| p.what == What::Switcher).map(|p| p.page.out.spots.iter().map(|s| s.r).collect::<Vec<_>>()) else { return };
        let Some(here) = all.get(self.st.selected).copied() else { return };
        let far = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
        if let Some((n, _)) = all.iter().enumerate().filter(|(_, r)| (r.y - here.y) * dy > 1.0).min_by(|a, b| far(a.1).total_cmp(&far(b.1))) {
            self.choose(n as isize - self.st.selected as isize, now);
        }
    }

    /// Something was asked for with the keyboard, wherever that is.
    pub fn hotkey(&mut self, id: &str, now: Instant) {
        let at = |a: &App| a.pieces.first().map_or(rect(0.0, 0.0, 0.0, 0.0), |p| p.rect(now));
        let toggle = |a: &mut App, w: What| a.hear(Msg::Show(w), now);
        if let Some(n) = id.strip_prefix("app-").or(id.strip_prefix("new-")).and_then(|n| n.parse::<usize>().ok()) {
            if let Some(app) = self.st.tasks.get(n.wrapping_sub(1)).map(|t| t.id.clone()) {
                let from = at(self);
                self.act(if id.starts_with("new-") { Act::Launch(app) } else { Act::App(app) }, from, now);
            }
            return;
        }
        match id {
            "switch" => self.switch(false, now),
            // By a command: nobody holds Alt, so letting go of it does not choose. It is there at once.
            "switch-stays" => {
                self.switch(false, now);
                if let Some(t) = &mut self.near.open_at {
                    *t = now;
                    self.point_tick(now);
                }
            }
            "switch-back" => self.switch(true, now),
            "quick" => toggle(self, What::Quick(Quick::Main)),
            // The key alone, and only if it is to be ours.
            "start" if !self.st.cfg.general.win_key => {}
            "search" | "start" => toggle(self, What::Start),
            "day" => toggle(self, What::Day),
            "background" => toggle(self, What::Quick(Quick::Tray)),
            "sound" => toggle(self, What::Quick(Quick::Sound)),
            "clips" => toggle(self, What::Clips),
            "home" => toggle(self, What::Home),
            "island" => self.top_toggle(),
            "awake" => self.act(Act::Awake, at(self), now),
            _ => {}
        }
    }
}
/// The same, and whether the settings want it.
pub fn wanted(g: &smooth_core::config::General) -> Vec<(os::keys::Hotkey, bool)> {
    let on = |id: &str| match id {
        "switch" | "switch-back" => g.alt_tab,
        "clips" => g.clips_key,
        // These have no key until somebody chooses one.
        "home" | "island" | "awake" => true,
        _ => g.win_key,
    };
    hotkeys()
        .into_iter()
        .map(|h| {
            let is = on(&h.id);
            (h, is)
        })
        .collect()
}
/// What can have a key of its own: its name for the system, that for people, and the key it asks for.
pub fn hotkeys() -> Vec<os::keys::Hotkey> {
    use os::keys::{Hotkey, ALT, CTRL, META, SHIFT, TAB};
    let mut all = vec![];
    for n in 1..=9 {
        let digit = 0x30 + n;
        all.push(Hotkey { id: format!("app-{n}"), name: format!("{} {n}", tr("Open or switch to an app on the bar")), key: META | digit });
        all.push(Hotkey { id: format!("new-{n}"), name: format!("{} {n}", tr("New window of that app")), key: META | SHIFT | digit });
    }
    let mut add = |id: &str, name: &str, key: i32| all.push(Hotkey { id: id.into(), name: name.into(), key });
    add("switch", tr("Switch windows"), ALT | TAB);
    // With Shift that key has another name.
    add("switch-back", &format!("{} (Shift)", tr("Switch windows")), ALT | SHIFT | (TAB + 1));
    add("search", tr("Start and search"), META | 'S' as i32);
    add("quick", tr("Quick settings"), META | 'A' as i32);
    add("day", tr("Notifications"), META | 'N' as i32);
    add("background", tr("Apps in the background"), META | 'B' as i32);
    add("clips", tr("What you copied"), META | 'V' as i32);
    add("sound", tr("Sound"), META | CTRL | 'V' as i32);
    add("home", "GlassIsle", 0);
    add("island", tr("Motion island"), 0);
    add("awake", tr("Stay awake"), 0);
    all
}

// The keyboard, the caret, and the bar of a list. The rules of where the keys lead are those of `input.rs`.

impl App {
    /// The page the keyboard is for: a menu, or else what is open.
    fn front(&self) -> Option<usize> {
        let w = self.over.as_ref().map(|o| &o.0).or(self.open.as_ref())?;
        self.pieces.iter().position(|p| p.what == *w)
    }
    fn stops(&self, n: usize) -> Vec<&Spot> {
        let mut all: Vec<&Spot> = self.pieces[n].page.out.spots.iter().filter(|s| !matches!(s.act, Act::None) && !s.label.is_empty() && s.r.w > 1.0 && s.r.h > 1.0).collect();
        // Large parts lie below smaller ones that do something else; both can be reached. In reading order.
        all.sort_by(|a, b| if (a.r.cy() - b.r.cy()).abs() < 8.0 { a.r.x.total_cmp(&b.r.x) } else { a.r.cy().total_cmp(&b.r.cy()) });
        all
    }
    /// What the keyboard is on now. The page may have been painted again since.
    pub fn focused(&self) -> Option<(usize, Spot)> {
        let (what, label, r) = self.focus.as_ref()?;
        let n = self.front().filter(|n| self.pieces[*n].what == *what)?;
        let far = |s: &&Spot| (s.r.cx() - r.cx()).hypot(s.r.cy() - r.cy());
        let same = self.pieces[n].page.out.spots.iter().filter(|s| s.label == *label && !matches!(s.act, Act::None)).min_by(|a, b| far(a).total_cmp(&far(b)));
        // What it says may have changed by what was done to it.
        let near = || self.pieces[n].page.out.spots.iter().filter(|s| !matches!(s.act, Act::None) && far(s) < 3.0).min_by(|a, b| far(a).total_cmp(&far(b)));
        same.or_else(near).map(|s| (n, s.clone()))
    }
    pub fn focus_on(&mut self, n: usize, s: &Spot, now: Instant) {
        self.focus = Some((self.pieces[n].what.clone(), s.label.clone(), s.r));
        self.fresh = true;
        if let Act::Field(f) = s.act {
            if self.st.field != Some(f) {
                self.act(Act::Field(f), s.r, now);
            }
        }
    }
    /// The list goes on, and what the keyboard is on goes with it. `false`: it is at its end.
    fn turn(&mut self, n: usize, down: bool, now: Instant) -> bool {
        let Some((r, all)) = self.pieces[n].page.out.body else { return false };
        let to = (self.scroll + if down { r.h } else { -r.h } * 0.6).clamp(0.0, (all - r.h).max(0.0));
        let by = to - self.scroll;
        if by.abs() < 1.0 {
            return false;
        }
        self.glide.set(to);
        self.glides(now);
        if let Some(f) = self.focus.as_mut().filter(|f| r.contains(f.2.cx(), f.2.cy())) {
            f.2 = f.2.offset(0.0, -by);
        }
        self.fresh = true;
        true
    }
    fn step(&mut self, back: bool, now: Instant) {
        let Some(n) = self.front() else { return };
        for _ in 0..2 {
            let stops: Vec<Spot> = self.stops(n).into_iter().cloned().collect();
            if stops.is_empty() {
                return;
            }
            let on = self.focus.as_ref().filter(|f| f.0 == self.pieces[n].what).and_then(|f| {
                let far = |s: &Spot| (s.r.cx() - f.2.cx()).hypot(s.r.cy() - f.2.cy());
                (0..stops.len()).filter(|i| stops[*i].label == f.1).min_by(|a, b| far(&stops[*a]).total_cmp(&far(&stops[*b])))
            });
            let on = on.or_else(|| stops.iter().position(|s| matches!(s.act, Act::Field(f) if self.st.field == Some(f))));
            let next = match on {
                Some(i) if back => i.checked_sub(1),
                Some(i) => Some(i + 1).filter(|i| *i < stops.len()),
                None if back => Some(stops.len() - 1),
                None => Some(0),
            };
            // Before it leaves a list, the rest of that comes into sight.
            let inside = |s: &Spot| self.pieces[n].page.out.body.is_some_and(|b| b.0.contains(s.r.cx(), s.r.cy()));
            let leaves = on.is_some_and(|i| inside(&stops[i])) && !next.is_some_and(|i| inside(&stops[i]));
            if leaves && self.turn(n, !back, now) {
                continue;
            }
            let i = next.unwrap_or(if back { stops.len() - 1 } else { 0 });
            return self.focus_on(n, &stops[i], now);
        }
    }
    fn go(&mut self, dx: f32, dy: f32, now: Instant) {
        let Some(n) = self.front() else { return };
        let Some((_, here)) = self.focused() else { return self.step(dx + dy < 0.0, now) };
        for _ in 0..2 {
            let here = self.focus.as_ref().map_or(here.r, |f| f.2);
            let best = self
                .stops(n)
                .into_iter()
                .filter_map(|s| {
                    let (r, ox, oy) = (s.r, s.r.cx() - here.cx(), s.r.cy() - here.cy());
                    let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                    let edge = along - if dx != 0.0 { (r.w + here.w) / 2.0 } else { (r.h + here.h) / 2.0 };
                    (edge > -4.0 && along > 1.0).then(|| (s.clone(), edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let body = self.pieces[n].page.out.body.map(|b| b.0);
            let inside = |r: Rect| body.is_some_and(|b| b.contains(r.cx(), r.cy()));
            if dy != 0.0 && inside(here) && !best.as_ref().is_some_and(|b| inside(b.0.r)) && self.turn(n, dy > 0.0, now) {
                continue;
            }
            if let Some((s, _)) = best {
                self.focus_on(n, &s, now);
            }
            return;
        }
    }
    /// Do what a click there would do, or with `menu` a click with the other button.
    fn press_focus(&mut self, menu: bool, now: Instant) -> bool {
        let Some((n, s)) = self.focused() else { return false };
        let at = self.pieces[n].on(now, self.pieces[n].page.size);
        let r = s.r.offset(at.0, at.1);
        let act = if menu { s.alt } else { s.act };
        if matches!(act, Act::None) || matches!(act, Act::Slide(_)) {
            return true;
        }
        // A menu opens where the pointer is; here that is what the keyboard is on.
        let spot = (r.x + 12.0, r.bottom() - self.up());
        let was = self.pointer.replace(spot);
        self.act(act, r, now);
        self.pointer = was;
        self.fresh = true;
        true
    }
    pub fn nudge(&mut self, by: f32) -> bool {
        let Some((_, Spot { act: Act::Slide(slide), value, .. })) = self.focused() else { return false };
        self.slide(&slide, (value + by).clamp(0.0, 1.0));
        if slide == Slide::Seek {
            self.seek();
        }
        self.fresh = true;
        true
    }
    /// Keys that lead somewhere. `false`: it is for the text.
    pub fn reach(&mut self, name: &str, text: Option<&str>, now: Instant) -> bool {
        if !self.is_open() && self.over.is_none() {
            return false;
        }
        let on = self.focused().filter(|f| !matches!(f.1.act, Act::Field(_))).is_some();
        let writes = self.st.field.is_some() && !on && self.over.is_none();
        match name {
            "Tab" => self.step(false, now),
            "ISO_Left_Tab" => self.step(true, now),
            "Return" | "KP_Enter" | "space" if on => return self.press_focus(false, now),
            "Menu" if on => return self.press_focus(true, now),
            "F10" if on && self.shift => return self.press_focus(true, now),
            "Left" if on && self.nudge(-0.05) => {}
            "Right" if on && self.nudge(0.05) => {}
            "Left" if !writes => self.go(-1.0, 0.0, now),
            "Right" if !writes => self.go(1.0, 0.0, now),
            "Up" if !writes => self.go(0.0, -1.0, now),
            "Down" if !writes || self.st.results.is_empty() => self.go(0.0, 1.0, now),
            "Next" | "Prior" => {
                if let Some(n) = self.front() {
                    self.turn(n, name == "Next", now);
                }
            }
            _ => {
                // Whoever goes on writing is back in the field.
                if on && self.st.field.is_some() && text.is_some_and(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    self.focus = None;
                    self.fresh = true;
                }
                return false;
            }
        }
        true
    }

    /// Where a field is on the screen, and the size of its letters.
    fn edit(&self, f: Field, now: Instant) -> Option<(Rect, f32)> {
        self.pieces.iter().rev().find_map(|p| {
            let at = p.on(now, p.page.size);
            p.page.out.edits.iter().find(|e| e.0 == f).map(|e| (e.1.offset(at.0, at.1), e.2))
        })
    }
    pub fn caret_to(&mut self, f: Field, x: f32, select: bool) {
        let now = Instant::now();
        let Some((r, size)) = self.edit(f, now) else { return };
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        t.end_preedit();
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(self.gfx.shared.char_at(&shown, size, 400, x - r.x), select);
        self.touch(topic::EDIT | topic::VIEW | topic::SEARCH);
        self.arrange(now);
    }
    /// Where something is written, for the list of an input method: in units of the window.
    pub fn caret(&self) -> Option<Rect> {
        let now = Instant::now();
        self.st.field?;
        self.pieces.iter().rev().find_map(|p| {
            let at = p.on(now, p.page.size);
            p.page.out.caret.map(|r| r.offset(at.0, at.1 - self.up()))
        })
    }
    /// What an input method has to say: how many letters go before and after the caret, what is written, and what is not done yet.
    pub fn composed(&mut self, gone: (usize, usize), done: Option<String>, pre: Option<(String, usize)>, now: Instant) {
        let Some(f) = self.st.field else { return };
        let t = self.st.drafts.entry(f).or_default();
        t.end_preedit();
        // They are counted in bytes.
        let many = |text: String, bytes: usize, back: bool| {
            let mut left = bytes;
            let take = |c: &char| {
                let more = left > 0;
                left = left.saturating_sub(c.len_utf8());
                more
            };
            if back {
                text.chars().rev().take_while(take).count()
            } else {
                text.chars().take_while(take).count()
            }
        };
        let at = t.caret;
        let (before, after) = (many(t.before(at), gone.0, true), many(t.text.chars().skip(at).collect(), gone.1, false));
        if before + after > 0 {
            t.place(at.saturating_sub(before), false);
            t.place(at + after, true);
            t.delete(Move::Left);
        }
        if let Some(s) = done {
            t.commit_preedit(&s);
        }
        if let Some((s, cursor)) = pre {
            let chars = s.get(..cursor).map_or(s.chars().count(), |b| b.chars().count());
            t.set_preedit(&s, chars);
        }
        self.edited(f, now);
    }
    /// The bar at the right of a list, by its handle or beside it. `true`: it is held.
    pub fn pull_bar(&mut self, now: Instant) -> bool {
        let at = self.at();
        let Some(n) = self.pieces.iter().rposition(|p| p.rect(now).contains(at.0, at.1) || self.pulls.is_some() && self.open.as_ref() == Some(&p.what)) else { return false };
        let p = &self.pieces[n];
        let Some((r, all)) = p.page.out.body.filter(|_| p.page.out.bar && self.open.as_ref() == Some(&p.what)) else { return false };
        let Some(bar) = crate::ui::ScrollBar::new(r.h, all) else { return false };
        let on = p.on(now, p.page.size);
        let (x, y) = (at.0 - on.0 - r.x, at.1 - on.1 - r.y);
        let thumb = bar.thumb(r.w, self.scroll);
        let held = match self.pulls {
            Some(h) => h,
            None if x < thumb.x - 6.0 || x > thumb.right() + 6.0 || !(0.0..=r.h).contains(&y) => return false,
            None if y >= thumb.y && y <= thumb.bottom() => y - thumb.y,
            None => thumb.h / 2.0,
        };
        self.pulls = Some(held);
        let (first, last) = (bar.thumb(r.w, 0.0).y, bar.thumb(r.w, all - r.h).y);
        let to = ((y - held - first) / (last - first).max(1.0)).clamp(0.0, 1.0) * (all - r.h);
        self.glide.set(to);
        self.turning_now(now);
        true
    }
}
