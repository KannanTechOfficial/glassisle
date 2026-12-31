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
    /// Where its menu is, and whether a click only opens that.
    menu: String,
    only_menu: bool,
    /// Its program, if another icon has the same name.
    twin: String,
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
        let sign =
            if text("OverlayIconName").is_empty() && state["OverlayIconPixmap"]["data"].as_array().is_none_or(|a| a.is_empty()) { None } else { picture("OverlayIconName", "OverlayIconPixmap") };
        let image = image.map(|i| if let Some(s) = &sign { with_sign(i, s) } else { i });
        let tip = state["ToolTip"]["data"][2].as_str().filter(|t| !t.is_empty()).map(str::to_string).unwrap_or(if title.is_empty() { id.clone() } else { title });
        let menu = Some(text("Menu")).filter(|m| m != "/" && m != "/NO_DBUSMENU").unwrap_or_default();
        Some(Icon { menu, only_menu: state["ItemIsMenu"]["data"] == true, pin_key: id, tip, image: image.map(Arc::new), hidden: text("Status") == "Passive", bus: to, path, ..Default::default() })
    };
    let mut out: Vec<Icon> = names.into_iter().filter_map(one).collect();
    // Many programs made with the same tools have the same name here. Then that of the program says which is which.
    for n in 0..out.len() {
        let same = |i: &Icon| i.pin_key == out[n].pin_key;
        if out.iter().filter(|i| same(i)).count() > 1 {
            let who = bus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", &["s", &out[n].bus]).and_then(|v| v[0].as_u64());
            let name = who.and_then(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).ok()).unwrap_or_default();
            out[n].twin = name.trim().to_string();
        }
    }
    for i in out.iter_mut().filter(|i| !i.twin.is_empty()) {
        i.pin_key = format!("{}:{}", i.pin_key, i.twin);
    }
    out
}
/// The small sign a program puts on its picture, at the lower right.
fn with_sign(mut on: Pixels, sign: &Pixels) -> Pixels {
    let (w, h) = (on.w * 9 / 16, on.h * 9 / 16);
    for y in 0..h {
        for x in 0..w {
            let from = ((y * sign.h / h) * sign.w + x * sign.w / w) as usize * 4;
            let to = ((on.h - h + y) * on.w + on.w - w + x) as usize * 4;
            let a = 255 - sign.bgra[from + 3] as u32;
            for i in 0..4 {
                on.bgra[to + i] = (sign.bgra[from + i] as u32 + on.bgra[to + i] as u32 * a / 255).min(255) as u8;
            }
        }
    }
    on
}

/// Tells of every change.
pub fn start(post: Post<Event>) {
    super::serve::tray();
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

/// A line of the menu of a program.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i32,
    /// Empty: a line between two groups.
    pub label: String,
    pub on: bool,
    /// For those that can be ticked.
    pub ticked: Option<bool>,
    /// More of them behind it.
    pub more: bool,
}
const MENU: &str = "com.canonical.dbusmenu";
impl Icon {
    pub fn has_menu(&self, c: Click) -> bool {
        !self.menu.is_empty() && (c == Click::Right || self.only_menu && !self.is_utility())
    }
    /// That of the window with the tools, which comes from the same source.
    pub fn is_utility(&self) -> bool {
        self.pin_key == "tray-icon tray app main" && self.program().starts_with("glassisle-utility")
    }
    /// The file name of the program behind it.
    fn program(&self) -> String {
        let pid = super::run::ask("busctl", &["--user", "--json=short", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", "s", &self.bus]);
        let pid = pid.and_then(|t| serde_json::from_str::<Value>(&t).ok()?["data"][0].as_u64());
        pid.and_then(|p| std::fs::read_link(format!("/proc/{p}/exe")).ok()).and_then(|e| Some(e.file_name()?.to_string_lossy().into_owned())).unwrap_or_default()
    }
}
/// The menu of the program, or what is behind one of its lines. Waits for it.
pub fn menu(i: &Icon, behind: i32) -> Vec<Row> {
    let id = behind.to_string();
    // Many fill it only now.
    bus(&i.bus, &i.menu, MENU, "AboutToShow", &["i", &id]);
    bus(&i.bus, &i.menu, MENU, "GetLayout", &["iias", &id, "1", "0"]).map(|v| rows(&v)).unwrap_or_default()
}
fn rows(v: &Value) -> Vec<Row> {
    let one = |r: &Value| {
        let r = if r["data"].is_null() { r } else { &r["data"] };
        let of = |k: &str| &r[1][k]["data"];
        if of("visible") == false {
            return None;
        }
        let line = of("type") == "separator";
        let ticked = of("toggle-type").as_str().filter(|t| !t.is_empty()).map(|_| of("toggle-state") == 1);
        Some(Row { id: r[0].as_i64()? as i32, label: if line { String::new() } else { plain(of("label").as_str()?) }, on: of("enabled") != false, ticked, more: of("children-display") == "submenu" })
    };
    let mut out: Vec<Row> = v[1][2].as_array().into_iter().flatten().filter_map(one).collect();
    // Neither first nor last, and never two in a row.
    out.dedup_by(|a, b| a.label.is_empty() && b.label.is_empty());
    while out.first().is_some_and(|r| r.label.is_empty()) {
        out.remove(0);
    }
    while out.last().is_some_and(|r| r.label.is_empty()) {
        out.pop();
    }
    out
}
/// One line under it marks the key of a letter, two are one.
fn plain(label: &str) -> String {
    let mut out = String::new();
    let mut all = label.chars().peekable();
    while let Some(c) = all.next() {
        if c != '_' || all.next_if_eq(&'_').is_some() {
            out.push(c);
        }
    }
    out
}
/// That line was clicked.
pub fn pick(i: &Icon, row: i32) {
    let (to, path) = (i.bus.clone(), i.menu.clone());
    std::thread::spawn(move || bus(&to, &path, MENU, "Event", &["isvu", &row.to_string(), "clicked", "i", "0", "0"]));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_menu_of_a_program() {
        let row = |id: i32, more: Value| serde_json::json!({"type": "(ia{sv}av)", "data": [id, more, []]});
        let v = serde_json::json!([
            3,
            [
                0,
                {},
                [
                    row(1, serde_json::json!({"type": {"data": "separator"}})),
                    row(2, serde_json::json!({"label": {"data": "_Open a__b"}})),
                    row(3, serde_json::json!({"type": {"data": "separator"}})),
                    row(4, serde_json::json!({"type": {"data": "separator"}})),
                    row(5, serde_json::json!({"label": {"data": "Mute"}, "toggle-type": {"data": "checkmark"}, "toggle-state": {"data": 1}, "enabled": {"data": false}})),
                    row(6, serde_json::json!({"label": {"data": "gone"}, "visible": {"data": false}})),
                    row(7, serde_json::json!({"label": {"data": "More"}, "children-display": {"data": "submenu"}}))
                ]
            ]
        ]);
        let r = rows(&v);
        assert_eq!(r.iter().map(|r| (r.id, r.label.as_str())).collect::<Vec<_>>(), [(2, "Open a_b"), (3, ""), (5, "Mute"), (7, "More")]);
        assert_eq!((r[2].on, r[2].ticked, r[3].more), (false, Some(true), true));
    }
}

/// The wheel was turned on it: louder, the next song, whatever the program makes of it.
pub fn scroll(i: &Icon, steps: f32) {
    let (to, path) = (i.bus.clone(), i.path.clone());
    let by = ((steps * 120.0) as i32).to_string();
    std::thread::spawn(move || bus(&to, &path, ITEM, "Scroll", &["is", "--", &by, "vertical"]));
}
/// `x`, `y`: where on the screen.
pub fn click(i: &Icon, c: Click, x: i32, y: i32) {
    // The library behind its icon only knows a menu. Started again, it shows its window.
    if matches!(c, Click::Left | Click::Double) && i.is_utility() {
        super::apps::launch("glassisle-utility");
        return;
    }
    let (to, path, member) = (
        i.bus.clone(),
        i.path.clone(),
        match c {
            Click::Left | Click::Double => "Activate",
            Click::Middle => "SecondaryActivate",
            Click::Right => "ContextMenu",
        },
    );
    std::thread::spawn(move || bus(&to, &path, ITEM, member, &["ii", "--", &x.to_string(), &y.to_string()]));
}
