//! The windows of other programs, as KWin tells its own task manager about them. It only tells programs whose `.desktop` file asks
//! for it, see `install`.
use crate::window::Bar;
use sctk::reexports::client::globals::GlobalList;
use sctk::reexports::client::{Connection, Dispatch, Proxy, QueueHandle};
use smithay_client_toolkit as sctk;
use smooth_platform::wins::Win;
use std::path::PathBuf;
use std::time::Instant;
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window::{self as window, OrgKdePlasmaWindow};
use wayland_protocols_plasma::plasma_window_management::client::org_kde_plasma_window_management::{self as management, OrgKdePlasmaWindowManagement, State};

/// What is to happen to a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Activate(isize),
    Minimize(isize),
    Close(isize),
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
}

pub struct Windows {
    manager: Option<OrgKdePlasmaWindowManagement>,
    all: Vec<Known>,
    /// By when they were in use, the last one first.
    recent: Vec<isize>,
    next: isize,
}

impl Windows {
    pub fn new(globals: &GlobalList, qh: &QueueHandle<Bar>) -> Windows {
        Windows { manager: globals.bind(qh, 13..=16, ()).ok(), all: vec![], recent: vec![], next: 1 }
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
        let list = sorted.iter().filter_map(|h| Some(shown().find(|w| w.win.hwnd == *h)?.win.clone())).collect();
        let active = shown().find(|w| w.active).map_or(0, |w| w.win.hwnd);
        (list, active, shown().filter(|w| w.attention).map(|w| w.win.hwnd).collect())
    }
    pub fn order(&self, o: Order) {
        let (Order::Activate(h) | Order::Minimize(h) | Order::Close(h)) = o;
        let Some(w) = self.all.iter().find(|w| w.win.hwnd == h) else { return };
        let (active, minimized) = (State::Active as u32, State::Minimized as u32);
        match o {
            Order::Activate(_) => w.proxy.set_state(active | minimized, active),
            Order::Minimize(_) => w.proxy.set_state(minimized, minimized),
            Order::Close(_) => w.proxy.close(),
        }
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for Bar {
    fn event(b: &mut Self, m: &OrgKdePlasmaWindowManagement, e: management::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let management::Event::WindowWithUuid { uuid, .. } = e {
            let w = &mut b.windows;
            let hwnd = w.next;
            w.next += 1;
            let win = Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 0, minimized: false, monitor: 0 };
            w.all.push(Known { proxy: m.get_window_by_uuid(uuid, qh, hwnd), win, ready: false, aside: false, active: false, attention: false });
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
            // Where it is, its icon and its desktops do not matter for the bar.
            _ => return,
        }
        if all.all.get(n).is_none_or(|w| w.ready) {
            let (list, active, attention) = all.list();
            b.app.windows(list, active, attention, Instant::now());
            b.wants(qh);
        }
    }
}

fn file() -> PathBuf {
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    own.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")).join("applications/glassisle.desktop")
}
/// Put GlassIsle among the applications. That file is also how KWin knows that it may see the list of windows.
pub fn install(program: &std::path::Path) -> Result<PathBuf, String> {
    let f = file();
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=GlassIsle\nComment=A floating bar of glass islands\nExec={}\nIcon=preferences-desktop-theme\nCategories=Utility;\nX-KDE-Wayland-Interfaces=org_kde_plasma_window_management\n",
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
