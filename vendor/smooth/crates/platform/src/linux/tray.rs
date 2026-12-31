use super::run::{bus, follow};
use crate::image::Pixels;
use crate::makers::Maker;
use crate::Post;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    pub hwnd: isize,
    pub uid: u32,
    guid: u128,
    /// Window handles, list positions and tooltips can all change during a session.
    pub pin_key: String,
    pub tip: String,
    pub image: Option<std::sync::Arc<Pixels>>,
    pub hidden: bool,
    /// Utility: this is not the icon of the program but one of ours, see `makers`.
    pub maker: Option<Maker>,
    callback: u32,
    version: u32,
    /// Who it is, and by which name.
    bus: String,
    path: String,
}

impl Icon {
    pub(crate) fn of_maker(m: Maker, image: std::sync::Arc<Pixels>) -> Icon {
        Icon { pin_key: format!("maker:{}", if m == Maker::Nvidia { "nvidia" } else { "amd" }), tip: m.name().into(), image: Some(image), maker: Some(m), ..Default::default() }
    }
    pub fn available(&self) -> bool {
        !self.hidden && !self.of_windows() && self.image.is_some()
    }

    /// Volume, network, battery and notifications, which Windows itself puts there.
    pub fn of_windows(&self) -> bool {
        (0x7820_AE73..=0x7820_AE76).contains(&(self.guid as u32))
    }

    fn matches(&self, guid: u128, hwnd: isize, uid: u32) -> bool {
        if guid != 0 {
            self.guid == guid
        } else {
            self.guid == 0 && self.hwnd == hwnd && self.uid == uid
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Icons(Vec<Icon>),
    /// The small pictures programs put on their taskbar buttons, most often a number.
    Badges(Badges),
    /// How far they are with something, by window.
    Progress(HashMap<isize, Progress>),
    /// An old-style balloon: icon owner, title, text.
    Balloon {
        hwnd: isize,
        title: String,
        body: String,
        /// Unknown when it was there before us.
        icon: Option<Icon>,
    },
}

/// By window.
pub type Badges = HashMap<isize, Arc<Pixels>>;

/// How far a program is, such as with copying files, as it tells its taskbar button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub percent: u8,
    pub pace: Pace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Going,
    Paused,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Left,
    /// The second click; the first was already sent.
    Double,
    Right,
    Middle,
}

const WATCHER: [&str; 3] = ["org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.freedesktop.DBus.Properties"];
const ITEM: &str = "org.kde.StatusNotifierItem";

/// The largest of the pictures an item brings along: `(width, height, bytes)`, each point as alpha, red, green and blue.
fn drawn(all: &Value) -> Option<Pixels> {
    let size = |p: &Value, i: usize| p[i].as_u64().filter(|v| (1..=1024).contains(v));
    let best = all.as_array()?.iter().filter(|p| size(p, 0).is_some() && size(p, 1).is_some()).max_by_key(|p| size(p, 0))?;
    let (w, h) = (size(best, 0)? as u32, size(best, 1)? as u32);
    let bytes: Vec<u8> = best[2].as_array()?.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect();
    if bytes.len() != (w * h * 4) as usize {
        return None;
    }
    let part = |v: u8, a: u8| (v as u32 * a as u32 / 255) as u8;
    Some(Pixels { w, h, bgra: bytes.as_chunks::<4>().0.iter().flat_map(|p| [part(p[3], p[0]), part(p[2], p[0]), part(p[1], p[0]), p[0]]).collect() })
}

/// What programs have put into the tray of Plasma.
fn icons() -> Vec<Icon> {
    let all = bus(WATCHER[0], WATCHER[1], WATCHER[2], "Get", &["ss", WATCHER[0], "RegisteredStatusNotifierItems"]);
    let names: Vec<String> = all.and_then(|a| serde_json::from_value(a[0]["data"].clone()).ok()).unwrap_or_default();
    let one = |name: String| {
        let (to, path) = name.split_once('/').map_or((name.clone(), "/StatusNotifierItem".to_string()), |(b, p)| (b.to_string(), format!("/{p}")));
        let state = bus(&to, &path, WATCHER[2], "GetAll", &["s", ITEM])?.get(0)?.clone();
        let text = |k: &str| state[k]["data"].as_str().unwrap_or_default().to_string();
        let (id, title) = (text("Id"), text("Title"));
        let picture = |name: &str, pixels: &str| {
            let name = text(name);
            let own = || {
                // Some keep their pictures to themselves.
                let dir = text("IconThemePath");
                ["svg", "png"].iter().filter(|_| !dir.is_empty() && !name.is_empty()).map(|e| format!("{dir}/{name}.{e}")).find(|f| std::path::Path::new(f).is_file())
            };
            let named = own().and_then(|f| crate::apps::icon(&f, 32)).or_else(|| if name.is_empty() { None } else { crate::apps::icon(&name, 32) });
            named.or_else(|| drawn(&state[pixels]["data"]))
        };
        let wants = text("Status") == "NeedsAttention";
        let image = if wants { picture("AttentionIconName", "AttentionIconPixmap") } else { None }.or_else(|| picture("IconName", "IconPixmap"));
        let tip = state["ToolTip"]["data"][2].as_str().filter(|t| !t.is_empty()).map(str::to_string).unwrap_or(if title.is_empty() { id.clone() } else { title });
        Some(Icon { pin_key: id, tip, image: image.map(Arc::new), hidden: text("Status") == "Passive", bus: to, path, ..Default::default() })
    };
    names.into_iter().filter_map(one).collect()
}

/// Tells of every change.
pub fn start(post: Post<Event>) {
    let (send, get) = std::sync::mpsc::channel::<()>();
    let _ = send.send(());
    let args = &["--user", "--json=short", "monitor", "--match", "type='signal',interface='org.kde.StatusNotifierWatcher'", "--match", "type='signal',interface='org.kde.StatusNotifierItem'"];
    follow("busctl", args, move |_| {
        let _ = send.send(());
    });
    std::thread::spawn(move || {
        let mut said = None;
        while get.recv().is_ok() {
            // Some change their picture many times in a second.
            std::thread::sleep(std::time::Duration::from_millis(300));
            get.try_iter().for_each(drop);
            let now = icons();
            if said.as_ref() != Some(&now) {
                said = Some(now.clone());
                post(Event::Icons(now));
            }
        }
    });
}

/// `x`, `y`: where on the screen.
pub fn click(i: &Icon, c: Click, x: i32, y: i32) {
    let (to, path, member) = (i.bus.clone(), i.path.clone(), if c == Click::Left { "Activate" } else { "ContextMenu" });
    std::thread::spawn(move || bus(&to, &path, ITEM, member, &["ii", "--", &x.to_string(), &y.to_string()]));
}
