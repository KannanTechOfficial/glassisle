//! Dragging things from other programs onto the bar, and out of the stash into them.
use crate::app::Msg;
use crate::window::Bar;
use sctk::shell::WaylandSurface;
use sctk::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use sctk::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use sctk::data_device_manager::data_source::{DataSourceHandler, DragSource};
use sctk::data_device_manager::{DataDeviceManagerState, WritePipe};
use sctk::reexports::client::globals::GlobalList;
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_data_source::WlDataSource;
use sctk::reexports::client::protocol::{wl_seat, wl_surface};
use sctk::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit as sctk;
use smooth_core::stash::StashKind;
use std::io::{Read, Write};
use std::time::Instant;

const LIST: &str = "text/uri-list";
const TEXT: &str = "text/plain;charset=utf-8";

#[derive(Default)]
pub struct Carry {
    manager: Option<DataDeviceManagerState>,
    device: Option<DataDevice>,
    /// The last press of a button, which a drag has to begin with.
    pub pressed: Option<(u32, wl_surface::WlSurface)>,
    /// What we let go: its kind and its bytes.
    out: Option<(DragSource, Vec<(&'static str, Vec<u8>)>)>,
    /// Where something is held over the bar, or over the cards on the desktop.
    at: (f32, f32),
    desk: bool,
    /// Over the island, which keeps it like the bar does.
    top: bool,
}
impl Carry {
    pub fn new(globals: &GlobalList, qh: &QueueHandle<Bar>) -> Carry {
        Carry { manager: DataDeviceManagerState::bind(globals, qh).ok(), ..Default::default() }
    }
    pub fn seat(&mut self, qh: &QueueHandle<Bar>, seat: &wl_seat::WlSeat) {
        if self.device.is_none() {
            self.device = self.manager.as_ref().map(|m| m.get_data_device(qh, seat));
        }
    }
}

/// The addresses of files, as programs give them to each other.
pub fn list(files: &[String]) -> String {
    let one = |f: &String| format!("file://{}\r\n", f.split('/').map(smooth_core::search::encode).collect::<Vec<_>>().join("/"));
    files.iter().map(one).collect()
}
/// The paths in such a list. Whatever is not a file stays as it is.
pub fn files(text: &str) -> Vec<String> {
    let path = |l: &str| l.strip_prefix("file://").map_or(l.to_string(), |p| plain(&p[p.find('/').unwrap_or(0)..]));
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(path).collect()
}
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let code = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Bar {
    /// Something of the stash goes with the pointer into another program.
    pub fn take(&mut self, id: u64, qh: &QueueHandle<Self>) {
        let Some(kind) = self.app.st.stash.get(id).map(|i| i.kind.clone()) else { return };
        let data: Vec<(&'static str, Vec<u8>)> = match kind {
            StashKind::Text(t) | StashKind::Code { code: t, .. } => vec![(TEXT, t.clone().into_bytes()), ("text/plain", t.into_bytes())],
            StashKind::Files(f) => vec![(LIST, list(&f).into_bytes())],
            StashKind::Image(p) => {
                let mut v = vec![(LIST, list(std::slice::from_ref(&p)).into_bytes())];
                v.extend(std::fs::read(&p).ok().map(|b| ("image/png", b)));
                v
            }
        };
        let (Some(m), Some(d), Some((serial, from))) = (&self.drop.manager, &self.drop.device, &self.drop.pressed) else { return };
        let source = m.create_drag_and_drop_source(qh, data.iter().map(|d| d.0), DndAction::Copy);
        source.start_drag(d, from, None, *serial);
        self.drop.out = Some((source, data));
    }
    fn offer(&self) -> Option<DragOffer> {
        self.drop.device.as_ref()?.data().drag_offer()
    }
    fn held_over(&mut self, qh: &QueueHandle<Self>, at: Option<(f64, f64)>) {
        if self.drop.top {
            self.drop.at = (-1.0, -1.0);
            return;
        }
        if self.drop.desk {
            let at = at.map(|a| (a.0 as f32 * self.app.dense, a.1 as f32 * self.app.dense));
            self.drop.at = at.unwrap_or(self.drop.at);
            self.app.cards_over(at);
            return self.wants(qh);
        }
        let at = at.map(|a| self.inward(a));
        self.drop.at = at.unwrap_or(self.drop.at);
        self.app.over(at, Instant::now());
        self.wants(qh);
    }
}
impl DataDeviceHandler for Bar {
    fn enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64, s: &wl_surface::WlSurface) {
        self.drop.desk = self.is_desk(s);
        self.drop.top = self.is_top(s);
        if s != self.layer.wl_surface() && !self.drop.desk && !self.drop.top {
            return;
        }
        if let Some(o) = self.offer() {
            let kind = o.with_mime_types(|m| [LIST, TEXT, "text/plain"].into_iter().find(|k| m.iter().any(|x| x == k)));
            o.accept_mime_type(o.serial, kind.map(String::from));
            o.set_actions(DndAction::Copy, DndAction::Copy);
        }
        self.held_over(qh, Some((x, y)));
    }
    fn leave(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &WlDataDevice) {
        self.held_over(qh, None);
    }
    fn motion(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        self.held_over(qh, Some((x, y)));
    }
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        let Some(o) = self.offer() else { return };
        let Some(kind) = o.with_mime_types(|m| [LIST, TEXT, "text/plain"].into_iter().find(|k| m.iter().any(|x| x == k))) else { return };
        let Ok(mut from) = o.receive(kind.into()) else { return };
        let (post, at, desk) = (self.app.post.clone(), self.drop.at, self.drop.desk);
        std::thread::spawn(move || {
            let mut b = vec![];
            // Nobody drops more than that on purpose.
            let read = Read::by_ref(&mut from).take(4 << 20).read_to_end(&mut b);
            o.finish();
            o.destroy();
            let text = String::from_utf8_lossy(&b).into_owned();
            let what = if kind == LIST { files(&text) } else { vec![text] };
            if read.is_ok() && what.iter().any(|w| !w.trim().is_empty()) {
                post(if desk { Msg::Laid(what, at) } else { Msg::Dropped(what, at) });
            }
        });
    }
}
impl DataOfferHandler for Bar {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, o: &mut DragOffer, _: DndAction) {
        o.set_actions(DndAction::Copy, DndAction::Copy);
    }
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}
impl DataSourceHandler for Bar {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}
    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, mime: String, fd: WritePipe) {
        let Some(b) = self.drop.out.as_ref().and_then(|o| o.1.iter().find(|d| d.0 == mime)).map(|d| d.1.clone()) else { return };
        let mut to = std::fs::File::from(std::os::fd::OwnedFd::from(fd));
        std::thread::spawn(move || to.write_all(&b));
    }
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.drop.out = None;
    }
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {
        self.drop.out = None;
    }
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

#[cfg(test)]
#[test]
fn paths_survive_the_way_through_a_list() {
    let all = vec!["/home/a b/ä%1.txt".to_string(), "/tmp/x".into()];
    assert_eq!(files(&list(&all)), all);
    assert_eq!(files("# made by\r\nfile://host/etc/hosts\r\n"), ["/etc/hosts"]);
}
