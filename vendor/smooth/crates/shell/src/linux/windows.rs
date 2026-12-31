//! The windows of other programs, as KWin tells its own task manager about them. It only tells programs whose `.desktop` file asks
//! for it, see `install`.
use crate::life::Place;
use crate::window::Bar;
use sctk::reexports::client::globals::GlobalList;
use sctk::reexports::client::{Connection, Dispatch, Proxy, QueueHandle};
use smithay_client_toolkit as sctk;
use smooth_core::{rect, Rect};
use smooth_platform::wins::Win;
use std::path::PathBuf;
use std::time::Instant;
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_plasma::plasma_virtual_desktop::client::org_kde_plasma_virtual_desktop::{self as desktop, OrgKdePlasmaVirtualDesktop};
use wayland_protocols_plasma::plasma_virtual_desktop::client::org_kde_plasma_virtual_desktop_management::{self as desktops, OrgKdePlasmaVirtualDesktopManagement};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::{self as window, OrgKdePlasmaWindow};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::{self as management, OrgKdePlasmaWindowManagement, State};

/// What is to happen to a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Activate(isize),
    Minimize(isize),
    Close(isize),
    /// Press what pastes, in the window with the keyboard.
    Paste,
    /// Put everything aside, or bring it back.
    Desktop,
    /// Let it hang on the pointer, until it is put down somewhere.
    Move(isize),
    /// Let something that was copied be dragged into another program.
    Take(u64),
}

struct Known {
    proxy: OrgKdePlasmaWindow,
    win: Win,
    /// All has been said about it.
    ready: bool,
    /// It wants no place on the bar, as a panel or a splash screen.
    aside: bool,
    active: bool,
    attention: bool,
    uuid: String,
    full: bool,
    max: bool,
    everywhere: bool,
    r: Rect,
    /// The virtual desktops it is on; none means all.
    desktops: Vec<String>,
}

pub struct Windows {
    /// The screen of this bar, if there are others.
    pub screen: smooth_core::Rect,
    /// Presses keys for us.
    keys: Option<OrgKdeKwinFakeInput>,
    /// Only the desktop is shown.
    bare: bool,
    manager: Option<OrgKdePlasmaWindowManagement>,
    all: Vec<Known>,
    /// By when they were in use, the last one first.
    recent: Vec<isize>,
    next: isize,
    _desktops: Option<OrgKdePlasmaVirtualDesktopManagement>,
    /// The virtual desktop that is shown.
    shown: String,
}

impl Windows {
    pub fn new(globals: &GlobalList, qh: &QueueHandle<Bar>) -> Windows {
        let keys: Option<OrgKdeKwinFakeInput> = globals.bind(qh, 4..=5, ()).ok();
        if let Some(k) = &keys {
            k.authenticate("GlassIsle".into(), "to paste from the clipboard list".into());
        }
        Windows {
            screen: rect(0.0, 0.0, 0.0, 0.0),
            keys,
            bare: false,
            manager: globals.bind(qh, 13..=16, ()).ok(),
            all: vec![],
            recent: vec![],
            next: 1,
            _desktops: globals.bind(qh, 1..=2, ()).ok(),
            shown: String::new(),
        }
    }
    /// Where the windows are.
    /// With where its own screen begins, and how large that is. What is on another one does not lie behind this bar.
    pub fn places(&self) -> Vec<Place> {
        let (s, many) = (self.screen, self.screen.w > 0.0);
        let here = |w: &Known| !many || self.on(w);
        let seen = |w: &Known| !self.bare && !w.win.minimized && (w.everywhere || w.desktops.is_empty() || self.shown.is_empty() || w.desktops.contains(&self.shown));
        self.all
            .iter()
            .filter(|w| w.ready && !w.aside)
            .map(|w| Place { hwnd: w.win.hwnd, full: w.full, max: w.max, seen: seen(w) && here(w), r: if many { w.r.offset(-s.x, -s.y) } else { w.r } })
            .collect()
    }
    /// Most of it is on the screen of this bar.
    fn on(&self, w: &Known) -> bool {
        self.screen.w <= 0.0 || self.screen.contains(w.r.cx(), w.r.cy())
    }
    /// Whether KWin tells us.
    pub fn told(&self) -> bool {
        self.manager.is_some()
    }
    /// Those with a place on the bar, the last used first, the one in use, and those that want to be looked at.
    pub fn list(&self) -> (Vec<Win>, isize, Vec<isize>) {
        let shown = || self.all.iter().filter(|w| w.ready && !w.aside);
        let ids: Vec<isize> = shown().map(|w| w.win.hwnd).collect();
        let sorted = smooth_core::tasks::by_use(&ids, &self.recent);
        let list = sorted
            .iter()
            .filter_map(|h| {
                let w = shown().find(|w| w.win.hwnd == *h)?;
                Some(Win { monitor: isize::from(!self.on(w)), ..w.win.clone() })
            })
            .collect();
        let active = shown().find(|w| w.active).map_or(0, |w| w.win.hwnd);
        (list, active, shown().filter(|w| w.attention).map(|w| w.win.hwnd).collect())
    }
    pub fn order(&self, o: Order) {
        if o == Order::Desktop {
            self.manager.iter().for_each(|m| m.show_desktop(u32::from(!self.bare)));
        }
        let (Order::Activate(h) | Order::Minimize(h) | Order::Close(h) | Order::Move(h)) = o else { return };
        let Some(w) = self.all.iter().find(|w| w.win.hwnd == h) else { return };
        let (active, minimized) = (State::Active as u32, State::Minimized as u32);
        match o {
            Order::Activate(_) => w.proxy.set_state(active | minimized, active),
            Order::Minimize(_) => w.proxy.set_state(minimized, minimized),
            Order::Close(_) => w.proxy.close(),
            Order::Move(_) => {
                w.proxy.set_state(active | minimized, active);
                w.proxy.request_move();
            }
            Order::Paste | Order::Desktop | Order::Take(_) => {}
        }
    }
    /// The keyboard goes back to the window that had it before something of ours was open.
    pub fn back(&self) {
        let there = |h: &isize| self.all.iter().find(|w| w.win.hwnd == *h && w.ready && !w.win.minimized && !w.aside);
        if self.bare || self.all.iter().any(|w| w.active) {
            return;
        }
        if let Some(w) = self.recent.iter().find_map(there) {
            w.proxy.set_state(State::Active as u32, State::Active as u32);
        }
    }
    /// Ctrl+V, or what it is in a terminal.
    pub fn paste(&self) {
        const CTRL: u32 = 29;
        const SHIFT: u32 = 42;
        const V: u32 = 47;
        let Some(k) = &self.keys else { return };
        let of = self.all.iter().find(|w| w.active).map(|w| w.win.aumid.to_lowercase()).unwrap_or_default();
        let terminal = ["konsole", "yakuake", "terminal", "ptyxis", "kitty", "alacritty", "foot", "wezterm", "ghostty", "xterm", "tilix"].iter().any(|t| of.contains(t));
        let all: &[u32] = if terminal { &[CTRL, SHIFT, V] } else { &[CTRL, V] };
        all.iter().for_each(|c| k.keyboard_key(*c, 1));
        all.iter().rev().for_each(|c| k.keyboard_key(*c, 0));
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for Bar {
    fn event(b: &mut Self, m: &OrgKdePlasmaWindowManagement, e: management::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let management::Event::ShowDesktopChanged { state } = e {
            b.windows.bare = state != 0;
            let places = b.windows.places();
            b.app.placed(places, Instant::now());
            return b.wants(qh);
        }
        if let management::Event::WindowWithUuid { uuid, .. } = e {
            let w = &mut b.windows;
            let hwnd = w.next;
            w.next += 1;
            let win = Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 0, minimized: false, monitor: 0 };
            w.all.push(Known {
                proxy: m.get_window_by_uuid(uuid.clone(), qh, hwnd),
                uuid,
                win,
                ready: false,
                aside: false,
                active: false,
                attention: false,
                full: false,
                max: false,
                everywhere: false,
                r: rect(0.0, 0.0, 0.0, 0.0),
                desktops: vec![],
            });
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, isize> for Bar {
    fn event(b: &mut Self, p: &OrgKdePlasmaWindow, e: window::Event, hwnd: &isize, _: &Connection, qh: &QueueHandle<Self>) {
        use window::Event as E;
        let all = &mut b.windows;
        let Some(n) = all.all.iter().position(|w| w.win.hwnd == *hwnd) else { return };
        let w = &mut all.all[n];
        match e {
            E::TitleChanged { title } => w.win.title = title,
            E::AppIdChanged { app_id } => w.win.aumid = app_id,
            E::PidChanged { pid } => w.win.pid = pid,
            E::StateChanged { flags } => {
                let is = |s: State| flags & s as u32 != 0;
                (w.win.minimized, w.active, w.aside, w.attention) = (is(State::Minimized), is(State::Active), is(State::Skiptaskbar), is(State::DemandsAttention));
                (w.full, w.max, w.everywhere) = (is(State::Fullscreen), is(State::Maximized), is(State::OnAllDesktops));
                if w.active {
                    smooth_core::tasks::used(&mut all.recent, *hwnd);
                }
            }
            E::InitialState => w.ready = true,
            E::Unmapped => {
                all.all.remove(n);
                all.recent.retain(|h| h != hwnd);
                if p.is_alive() {
                    p.destroy();
                }
            }
            E::Geometry { x, y, width, height } => w.r = rect(x as f32, y as f32, width as f32, height as f32),
            E::VirtualDesktopEntered { id } if !w.desktops.contains(&id) => w.desktops.push(id),
            E::VirtualDesktopLeft { is } => w.desktops.retain(|d| *d != is),
            // Its icon does not matter for the bar.
            _ => return,
        }
        if all.all.get(n).is_none_or(|w| w.ready) {
            let (list, active, attention) = all.list();
            b.app.uuids = all.all.iter().map(|w| (w.win.hwnd, w.uuid.clone())).collect();
            b.app.windows(list, active, attention, Instant::now());
            let places = b.windows.places();
            b.app.placed(places, Instant::now());
            b.wants(qh);
        }
    }
}

impl Dispatch<OrgKdePlasmaVirtualDesktopManagement, ()> for Bar {
    fn event(_: &mut Self, m: &OrgKdePlasmaVirtualDesktopManagement, e: desktops::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let desktops::Event::DesktopCreated { desktop_id, .. } = e {
            m.get_virtual_desktop(desktop_id.clone(), qh, desktop_id);
        }
    }
}
impl Dispatch<OrgKdePlasmaVirtualDesktop, String> for Bar {
    fn event(b: &mut Self, _: &OrgKdePlasmaVirtualDesktop, e: desktop::Event, id: &String, _: &Connection, qh: &QueueHandle<Self>) {
        if matches!(e, desktop::Event::Activated) {
            b.windows.shown = id.clone();
            let places = b.windows.places();
            b.app.placed(places, Instant::now());
            b.wants(qh);
        }
    }
}

sctk::reexports::client::delegate_noop!(Bar: OrgKdeKwinFakeInput);

fn file() -> PathBuf {
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    own.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")).join("applications/glassisle.desktop")
}
/// Put GlassIsle among the applications. That file is also how KWin knows that it may see the list of windows.
pub fn install(program: &std::path::Path) -> Result<PathBuf, String> {
    let f = file();
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=GlassIsle\nComment=A floating bar of glass islands\nExec={}\nIcon=preferences-desktop-theme\nCategories=Utility;\nX-KDE-Wayland-Interfaces=org_kde_plasma_window_management,org_kde_plasma_virtual_desktop_management,org_kde_kwin_fake_input\nX-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2\n",
        program.display()
    );
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, text).map_err(|e| e.to_string())?;
    // Plasma notices by itself, but only after a while.
    let _ = std::process::Command::new("kbuildsycoca6").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    Ok(f)
}
pub fn remove() -> Result<PathBuf, String> {
    std::fs::remove_file(file()).map(|()| file()).map_err(|e| e.to_string())
}
