//! The key that opens Start. Plasma has it already and tells everybody when it is pressed, so nothing has to be set for it.
use crate::Post;

pub fn start(post: Post<()>) {
    let args = &[
        "--user",
        "--json=short",
        "monitor",
        "--match",
        "type='signal',interface='org.kde.kglobalaccel.Component',member='globalShortcutPressed',arg0='plasmashell',arg1='activate application launcher'",
    ];
    super::run::follow("busctl", args, move |l| {
        if l.contains("globalShortcutPressed") {
            post(());
        }
    });
}

/// Keys as Qt numbers them.
pub const META: i32 = 0x1000_0000;
pub const ALT: i32 = 0x0800_0000;
pub const CTRL: i32 = 0x0400_0000;
pub const SHIFT: i32 = 0x0200_0000;
pub const TAB: i32 = 0x0100_0001;

pub struct Hotkey {
    pub id: String,
    pub name: String,
    /// 0: none, until somebody chooses one in the settings of the system.
    pub key: i32,
}
const OURS: &str = "glassisle";

/// Ask Plasma for these keys. One that something else has stays with that, and whatever is set in the settings of the system goes
/// before what is asked for here.
pub fn register(all: Vec<Hotkey>, post: Post<String>) {
    std::thread::spawn(move || {
        const ACCEL: &str = "org.kde.kglobalaccel";
        /// "This is what it has by itself", and "somebody is there who hears it".
        const DEFAULT: u32 = 8;
        const PRESENT: u32 = 2;
        let Ok(c) = zbus::blocking::Connection::session() else { return };
        let ask = |what: &str, body: &dyn Fn(&zbus::blocking::Proxy) -> zbus::Result<()>| {
            let p = zbus::blocking::Proxy::new(&c, ACCEL, "/kglobalaccel", "org.kde.KGlobalAccel");
            if let Err(e) = p.and_then(|p| body(&p)) {
                eprintln!("shortcut {what}: {e}");
            }
        };
        for h in &all {
            let id = [OURS, &h.id, "GlassIsle", &h.name];
            let keys: Vec<i32> = if h.key == 0 { vec![] } else { vec![h.key] };
            ask(&h.id, &|p| p.call_method("doRegister", &(&id[..],)).map(drop));
            for flags in [DEFAULT, PRESENT] {
                ask(&h.id, &|p| p.call_method("setShortcut", &(&id[..], &keys, flags)).map(drop));
            }
        }
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.kde.kglobalaccel.Component").and_then(|r| r.path("/component/glassisle")).map(|r| r.build());
        let Ok(news) = rule.and_then(|r| zbus::blocking::MessageIterator::for_match_rule(r, &c, Some(32))) else { return };
        for m in news.flatten() {
            let pressed = m.header().member().is_some_and(|n| matches!(n.as_str(), "globalShortcutPressed" | "globalShortcutRepeated"));
            if let (true, Ok((_, id, _))) = (pressed, m.body().deserialize::<(String, String, i64)>()) {
                post(id);
            }
        }
    });
}
