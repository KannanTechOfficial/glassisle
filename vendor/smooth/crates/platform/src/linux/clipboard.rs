//! What is copied, by the protocol Wayland has for clipboard lists (`ext_data_control_v1`), on a connection of its own.
use super::files::decoded;
use crate::Post;
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Mutex};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_device_v1::{self as device, ExtDataControlDeviceV1};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_manager_v1::ExtDataControlManagerV1;
use wayland_protocols::ext::data_control::v1::client::ext_data_control_offer_v1::{self as offer, ExtDataControlOfferV1};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_source_v1::{self as source, ExtDataControlSourceV1};

#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Text(String),
    Files(Vec<String>),
    /// A picture as a PNG file has it.
    Png(Vec<u8>),
}

/// Among the kinds of what we have copied ourselves. Another one that runs is somebody else.
fn ours() -> &'static str {
    static OURS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    OURS.get_or_init(|| format!("application/x-glassisle-{}", std::process::id()))
}
/// Programs that keep passwords say it like this.
const SECRET: &str = "x-kde-passwordManagerHint";
const FILES: &str = "text/uri-list";
const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];
const PNG: &str = "image/png";
/// More than that is not kept.
const MOST: u64 = 100_000_000;

/// The kind to ask for, of those there are.
fn best(kinds: &[String]) -> Option<&'static str> {
    if kinds.iter().any(|k| k == ours() || k == SECRET) {
        return None;
    }
    [FILES].into_iter().chain(TEXTS).chain([PNG]).find(|b| kinds.iter().any(|k| k == b))
}
fn read(kind: &str, bytes: Vec<u8>) -> Option<Clip> {
    if kind == PNG {
        return bytes.starts_with(b"\x89PNG").then_some(Clip::Png(bytes));
    }
    let text = String::from_utf8(bytes).ok()?.trim_end_matches('\0').to_string();
    if kind == FILES {
        let all: Vec<String> = text.lines().filter_map(|l| l.trim().strip_prefix("file://")).map(decoded).collect();
        return if all.is_empty() { None } else { Some(Clip::Files(all)) };
    }
    (!text.trim().is_empty()).then_some(Clip::Text(text))
}
/// The address of a file.
fn address(path: &str) -> String {
    let own = |b: u8| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") };
    format!("file://{}", path.bytes().map(own).collect::<String>())
}
fn kinds(c: &Clip) -> Vec<&'static str> {
    let mut all = match c {
        Clip::Text(_) => TEXTS.to_vec(),
        Clip::Files(_) => vec![FILES, "x-special/gnome-copied-files", TEXTS[0], TEXTS[2]],
        Clip::Png(_) => vec![PNG],
    };
    all.push(ours());
    all
}
fn bytes(c: &Clip, kind: &str) -> Vec<u8> {
    match c {
        _ if kind == ours() => vec![],
        Clip::Text(t) => t.clone().into_bytes(),
        Clip::Png(b) => b.clone(),
        Clip::Files(f) => {
            let all: Vec<String> = f.iter().map(|p| address(p)).collect();
            match kind {
                FILES => all.iter().map(|a| format!("{a}\r\n")).collect(),
                "x-special/gnome-copied-files" => format!("copy\n{}", all.join("\n")),
                _ => f.join("\n"),
            }
            .into_bytes()
        }
    }
}

struct Watch {
    conn: Connection,
    board: Board,
    post: Arc<Post<Clip>>,
    /// Counts what was copied, so that something slow does not come after something newer.
    turn: Arc<Mutex<u64>>,
}
/// Where something is put to be pasted elsewhere.
#[derive(Clone)]
pub struct Board {
    conn: Connection,
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    qh: QueueHandle<Watch>,
    /// What there was last. It stays when the program it is from ends.
    last: Arc<Mutex<Option<Clip>>>,
}
impl Board {
    /// What would be pasted, if it is text.
    pub fn text(&self) -> Option<String> {
        match self.last.lock().ok()?.as_ref()? {
            Clip::Text(t) => Some(t.clone()),
            _ => None,
        }
    }
    pub fn put(&self, c: Clip) -> bool {
        let s = self.manager.create_data_source(&self.qh, c.clone());
        kinds(&c).into_iter().for_each(|k| s.offer(k.into()));
        self.device.set_selection(Some(&s));
        if let Ok(mut l) = self.last.lock() {
            *l = Some(c);
        }
        self.conn.flush().is_ok()
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Watch {
    fn event(w: &mut Self, _: &ExtDataControlDeviceV1, e: device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let device::Event::Selection { id } = e else { return };
        let Some(o) = id else {
            // Whoever had it is gone.
            if let Some(c) = w.board.last.lock().ok().and_then(|l| l.clone()) {
                w.board.put(c);
            }
            return;
        };
        let all = o.data::<Mutex<Vec<String>>>().and_then(|k| k.lock().ok()).map(|k| k.clone()).unwrap_or_default();
        let ours = all.iter().any(|k| k == ours());
        let turn = w.turn.lock().map_or(0, |mut t| {
            *t += 1;
            *t
        });
        let pipe = best(&all).and_then(|k| Some((k, std::io::pipe().ok()?)));
        let Some((kind, (from, to))) = pipe else {
            if !ours {
                // Not to be brought back.
                w.board.last.lock().iter_mut().for_each(|l| **l = None);
            }
            return o.destroy();
        };
        o.receive(kind.into(), to.as_fd());
        let _ = w.conn.flush();
        drop(to);
        o.destroy();
        let (post, now, last) = (w.post.clone(), w.turn.clone(), w.board.last.clone());
        std::thread::spawn(move || {
            let mut b = vec![];
            let done = from.take(MOST + 1).read_to_end(&mut b).is_ok_and(|n| n as u64 <= MOST);
            let c = if done { read(kind, b) } else { None };
            let Ok(now) = now.lock() else { return };
            if *now == turn {
                last.lock().iter_mut().for_each(|l| (**l).clone_from(&c));
                if let Some(c) = c {
                    post(c);
                }
            }
        });
    }
    event_created_child!(Watch, ExtDataControlDeviceV1, [device::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, Mutex::default())]);
}
impl Dispatch<ExtDataControlOfferV1, Mutex<Vec<String>>> for Watch {
    fn event(_: &mut Self, _: &ExtDataControlOfferV1, e: offer::Event, all: &Mutex<Vec<String>>, _: &Connection, _: &QueueHandle<Self>) {
        if let (offer::Event::Offer { mime_type }, Ok(mut all)) = (e, all.lock()) {
            all.push(mime_type);
        }
    }
}
impl Dispatch<ExtDataControlSourceV1, Clip> for Watch {
    fn event(_: &mut Self, s: &ExtDataControlSourceV1, e: source::Event, c: &Clip, _: &Connection, _: &QueueHandle<Self>) {
        match e {
            source::Event::Send { mime_type, fd } => give(fd, bytes(c, &mime_type)),
            source::Event::Cancelled => s.destroy(),
            _ => {}
        }
    }
}
/// It takes as long as the other side needs.
fn give(to: OwnedFd, b: Vec<u8>) {
    std::thread::spawn(move || std::fs::File::from(to).write_all(&b));
}
impl Dispatch<WlRegistry, GlobalListContents> for Watch {
    fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(Watch: ignore WlSeat);
delegate_noop!(Watch: ExtDataControlManagerV1);

/// Tells of everything that is copied from now on. `None` where the desktop lets nobody know.
pub fn start(post: Post<Clip>) -> Option<Board> {
    let conn = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<Watch>(&conn).ok()?;
    let qh = queue.handle();
    let manager: ExtDataControlManagerV1 = globals.bind(&qh, 1..=1, ()).ok()?;
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).ok()?;
    let device = manager.get_data_device(&seat, &qh, ());
    let board = Board { conn: conn.clone(), manager, device, qh, last: Default::default() };
    let mut w = Watch { conn, board: board.clone(), post: Arc::new(post), turn: Default::default() };
    std::thread::spawn(move || while queue.blocking_dispatch(&mut w).is_ok() {});
    Some(board)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(k: &[&str]) -> Vec<String> {
        k.iter().map(|k| k.to_string()).collect()
    }
    #[test]
    fn the_best_of_what_there_is() {
        assert_eq!(best(&all(&["text/html", "text/plain", "text/plain;charset=utf-8"])), Some("text/plain;charset=utf-8"));
        assert_eq!(best(&all(&["text/html", PNG])), Some(PNG));
        assert_eq!(best(&all(&["text/plain", FILES])), Some(FILES));
        assert_eq!(best(&all(&["text/plain", SECRET])), None, "passwords are nobody's business");
        assert_eq!(best(&all(&["text/plain", ours()])), None);
    }
    #[test]
    fn files_there_and_back() {
        let c = Clip::Files(vec!["/home/me/ä b%.txt".into(), "/x".into()]);
        assert_eq!(read(FILES, bytes(&c, FILES)), Some(c));
        assert_eq!(read(FILES, b"https://example.org".to_vec()), None);
        assert_eq!(read(PNG, b"GIF".to_vec()), None);
        assert_eq!(read(TEXTS[0], b" \n".to_vec()), None);
    }
}
