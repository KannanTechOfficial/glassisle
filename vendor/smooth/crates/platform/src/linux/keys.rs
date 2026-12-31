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
const ACCEL: &str = "org.kde.kglobalaccel";

/// Ask the one that keeps the shortcuts of Plasma for something.
fn ask(c: &zbus::blocking::Connection, what: &str, body: &dyn Fn(&zbus::blocking::Proxy) -> zbus::Result<()>) {
    let p = zbus::blocking::Proxy::new(c, ACCEL, "/kglobalaccel", "org.kde.KGlobalAccel");
    if let Err(e) = p.and_then(|p| body(&p)) {
        eprintln!("shortcut {what}: {e}");
    }
}
/// The keys after Alt+Tab was taken from those KWin has, or given back to them.
fn shared(has: &[i32], key: i32, give: bool) -> Vec<i32> {
    let mut all: Vec<i32> = has.iter().copied().filter(|k| *k != key && *k != 0).collect();
    if give {
        all.insert(0, key);
    }
    all
}
/// Alt+Tab belongs to the switcher of KWin, or to nobody but us.
fn of_kwin(c: &zbus::blocking::Connection, give: bool) {
    for (name, key) in [("Walk Through Windows", ALT | TAB), ("Walk Through Windows (Reverse)", ALT | SHIFT | (TAB + 1))] {
        let id = ["kwin", name, "KWin", name];
        ask(c, name, &|p| {
            let has: Vec<i32> = p.call("shortcut", &(&id[..],))?;
            let to = shared(&has, key, give);
            if to != has {
                p.call_method("setForeignShortcut", &(&id[..], &to)).map(drop)
            } else {
                Ok(())
            }
        });
    }
}
/// The switcher of KWin has Alt+Tab again.
pub fn give_back() {
    if let Ok(c) = zbus::blocking::Connection::session() {
        of_kwin(&c, true);
    }
}
/// Only these keep their keys; the others are free for other programs meanwhile.
pub fn allow(all: Vec<(Hotkey, bool)>) {
    // One after the other: the last wish counts.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    std::thread::spawn(move || {
        let _turn = TURN.lock();
        let Ok(c) = zbus::blocking::Connection::session() else { return };
        let switches = all.iter().find(|h| h.0.id == "switch").map(|h| h.1);
        if switches == Some(true) {
            of_kwin(&c, false);
        }
        for (h, on) in &all {
            let id = [OURS, &h.id, "GlassIsle", &h.name];
            ask(&c, &h.id, &|p| {
                if *on {
                    // The keys it had, which may be others than we asked for at first.
                    let keys: Vec<i32> = if h.key == 0 { vec![] } else { vec![h.key] };
                    p.call_method("setShortcut", &(&id[..], &keys, 2u32)).map(drop)
                } else {
                    p.call_method("setInactive", &(&id[..],)).map(drop)
                }
            });
        }
        if switches == Some(false) {
            of_kwin(&c, true);
        }
    });
}

/// Ask Plasma for these keys. One that something else has stays with that, and whatever is set in the settings of the system goes
/// before what is asked for here.
pub fn register(all: Vec<(Hotkey, bool)>, post: Post<String>) {
    std::thread::spawn(move || {
        /// "This is what it has by itself", and "somebody is there who hears it".
        const DEFAULT: u32 = 8;
        const PRESENT: u32 = 2;
        let Ok(c) = zbus::blocking::Connection::session() else { return };
        if all.iter().any(|h| h.1 && h.0.id == "switch") {
            of_kwin(&c, false);
        }
        for (h, _) in all.iter().filter(|h| h.1) {
            let id = [OURS, &h.id, "GlassIsle", &h.name];
            let keys: Vec<i32> = if h.key == 0 { vec![] } else { vec![h.key] };
            ask(&c, &h.id, &|p| p.call_method("doRegister", &(&id[..],)).map(drop));
            for flags in [DEFAULT, PRESENT] {
                ask(&c, &h.id, &|p| p.call_method("setShortcut", &(&id[..], &keys, flags)).map(drop));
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

#[cfg(test)]
#[test]
fn alt_tab_is_taken_and_given_back() {
    let (tab, meta) = (ALT | TAB, META | TAB);
    assert_eq!((shared(&[tab, meta], tab, false), shared(&[meta], tab, true), shared(&[0], tab, true)), (vec![meta], vec![tab, meta], vec![tab]));
}
