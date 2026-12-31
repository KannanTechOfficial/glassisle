use super::run::{bus, follow};
use crate::image::Pixels;
use crate::Post;
use serde_json::Value;
use smooth_core::toast::{Click, Face};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    pub click: Option<Click>,
    /// The website, when a browser passes on what one of them says.
    pub source: Option<String>,
    /// The tray icon it came with, whose program wants to know about a click.
    pub tray: Option<crate::tray::Icon>,
    /// It waits for an answer, which only the banner of Windows can take.
    pub asks: bool,
}

impl Note {
    /// The program, and the website if there is one.
    pub fn whole_sender(&self) -> String {
        self.source.as_ref().map_or_else(|| self.app.clone(), |s| format!("{} · {s}", self.app))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
    /// Somebody is calling, for as long as the notification with this number is there.
    Call(Box<crate::calls::Ringing>),
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    /// It was clicked, and its program is to do what it has in mind.
    Press(u32),
    Remove(u32),
    /// One of the buttons it came with was pressed.
    Button(u32, usize),
    /// Answer the call it tells of, or decline it.
    Call(u32, bool),
    Clear,
    /// The end of it. Without this it goes on, even when nobody can ask for anything any more.
    Stop,
}

/// The buttons the notifications have, besides a click on them: what their programs call them, and what is written on them.
pub(super) static BUTTONS: Mutex<Vec<(u32, Vec<(String, String)>)>> = Mutex::new(vec![]);
pub fn buttons(id: u32) -> Vec<String> {
    let all = BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().find(|b| b.0 == id).map(|b| b.1.iter().map(|b| b.1.clone()).collect()).unwrap_or_default()
}

const SERVER: [&str; 3] = ["org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications"];
/// So many are kept.
pub(super) const MOST: usize = 60;

/// Without the few tags that are allowed in one.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tag = &rest[i + 1..];
        let known = ["b>", "/b>", "i>", "/i>", "u>", "/u>", "a ", "/a>", "img ", "br"].iter().any(|t| tag.starts_with(t));
        match tag.find('>').filter(|_| known) {
            Some(end) => {
                if tag.starts_with("br") {
                    out.push('\n');
                }
                rest = &tag[end + 1..];
            }
            None => {
                out.push('<');
                rest = tag;
            }
        }
    }
    out.push_str(rest);
    // The last one goes last: what it makes must not be read as the start of another.
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")].iter().fold(out, |s, (a, b)| s.replace(a, b)).trim().to_string()
}

/// The picture that came with it: a file, or one that is written down as one.
fn face(hints: &Value, icon: &str, n: u64) -> Option<Face> {
    let hint = |k: [&str; 2]| k.iter().map(|k| &hints[*k]["data"]).find(|v| !v.is_null());
    let named = hint(["image-path", "image_path"]).and_then(Value::as_str).unwrap_or(icon);
    let path = named.strip_prefix("file://").map_or_else(|| named.to_string(), crate::files::decoded);
    if path.starts_with('/') && std::path::Path::new(&path).is_file() {
        return Some(Face { path, round: false });
    }
    let d = hint(["image-data", "image_data"])?;
    let size = |i: usize| d[i].as_u64().and_then(|v| usize::try_from(v).ok()).filter(|v| *v <= 4096);
    let (w, h, line, channels) = (size(0)?, size(1)?, d[2].as_u64()? as usize, size(5)?);
    let from: Vec<u8> = d[6].as_array()?.iter().map(|v| v.as_u64().unwrap_or(0) as u8).collect();
    if w == 0 || h == 0 || !(3..=4).contains(&channels) || line < w * channels || from.len() < line.checked_mul(h - 1)?.checked_add(w * channels)? {
        return None;
    }
    let mut bgra = Vec::with_capacity(w * h * 4);
    for p in (0..h).flat_map(|y| from[y * line..y * line + w * channels].chunks_exact(channels)) {
        let a = if channels == 4 { p[3] } else { 255 };
        let part = |v: u8| (v as u32 * a as u32 / 255) as u8;
        bgra.extend([part(p[2]), part(p[1]), part(p[0]), a]);
    }
    let dir = std::env::temp_dir().join(format!("glassisle-{}", rustix::process::getuid().as_raw()));
    std::fs::create_dir_all(&dir).ok()?;
    // Only for the one who got the message.
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok()?;
    let f = dir.join(format!("{}.png", n % MOST as u64));
    crate::image::save_png(&f, &Pixels { w: w as u32, h: h as u32, bgra }).ok()?;
    Some(Face { path: f.to_string_lossy().into_owned(), round: false })
}

/// What a program has asked for, before it is known by which number it goes.
pub(crate) fn note(p: &Value, n: u64) -> Option<Note> {
    let text = |i: usize| p[i].as_str().unwrap_or_default();
    let hints = &p[6];
    let entry = hints["desktop-entry"]["data"].as_str().unwrap_or_default();
    let owner = [entry, text(0)].into_iter().filter(|e| !e.is_empty()).find_map(crate::apps::owner);
    let (aumid, app) = owner.unwrap_or_else(|| (entry.to_string(), text(0).to_string()));
    let (title, body) = (plain(text(3)), plain(text(4)));
    if title.is_empty() && body.is_empty() {
        return None;
    }
    let click = p[5].as_array().is_some_and(|a| a.iter().step_by(2).any(|k| k == "default")).then(|| Click::Tell("default".into()));
    // A file it is about, such as a picture of the screen or what was downloaded. Plasma offers that by itself.
    let about = hints["x-kde-urls"]["data"][0].as_str().and_then(|u| u.strip_prefix("file://")).map(crate::files::decoded);
    let click = click.or(about.map(Click::Open));
    Some(Note { id: 0, app, aumid, title, body, at: crate::util::now(), face: face(hints, text(2), n), click, source: None, tray: None, asks: false })
}

/// Tells what programs say. With `own` it comes to us and to nobody else, unless Plasma still takes it.
pub fn start(post: Post<Event>, own: bool) -> Sender<Cmd> {
    let (send, get) = channel::<Cmd>();
    let post = Arc::new(post);
    if !own {
        listen(post, get);
        return send;
    }
    std::thread::spawn(move || match super::serve::notifications(post.clone()) {
        Some(to) => get.into_iter().take_while(|c| to.send(*c).is_ok()).for_each(drop),
        None => listen(post, get),
    });
    send
}
/// Hear what Plasma hears too, and have it close what is not wanted any more.
fn listen(post: Arc<Post<Event>>, get: Receiver<Cmd>) {
    let all: Arc<Mutex<Vec<Note>>> = Default::default();
    let (list, say) = (all.clone(), post.clone());
    let args = &[
        "--user",
        "--json=short",
        "monitor",
        "--match",
        "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
        "--match",
        "type='method_return',sender='org.freedesktop.Notifications'",
        "--match",
        "type='signal',interface='org.freedesktop.Notifications',member='NotificationClosed'",
    ];
    let mut asked: Vec<(Value, Value, Note)> = vec![];
    let mut count = 0;
    follow("busctl", args, move |l| {
        let Ok(m) = serde_json::from_str::<Value>(l) else { return };
        let data = &m["payload"]["data"];
        let Ok(mut all) = list.lock() else { return };
        let new = match (m["type"].as_str(), m["member"].as_str()) {
            (Some("method_call"), Some("Notify")) => {
                count += 1;
                if let Some(n) = note(data, count) {
                    asked.push((m["sender"].clone(), m["cookie"].clone(), n));
                    let many = asked.len().saturating_sub(MOST);
                    asked.drain(..many);
                }
                return;
            }
            (Some("method_return"), _) => {
                // The answer says which number it got.
                let Some(i) = asked.iter().position(|a| a.0 == m["destination"] && a.1 == m["reply_cookie"]) else { return };
                let mut n = asked.remove(i).2;
                let Some(id) = data[0].as_u64() else { return };
                n.id = id as u32;
                all.retain(|o| o.id != n.id);
                all.insert(0, n);
                all.truncate(MOST);
                vec![id as u32]
            }
            (Some("signal"), Some("NotificationClosed")) => {
                // 1: its time was over. It stays in the list, as it does in that of Plasma.
                let (Some(id), Some(2..)) = (data[0].as_u64(), data[1].as_u64()) else { return };
                all.retain(|o| o.id as u64 != id);
                vec![]
            }
            _ => return,
        };
        say(Event::All(all.clone(), new));
    });
    std::thread::spawn(move || {
        while let Ok(c) = get.recv() {
            let gone: Vec<u32> = match (c, all.lock()) {
                (Cmd::Stop, _) | (_, Err(_)) => return,
                (Cmd::Look, _) => continue,
                (Cmd::Press(id) | Cmd::Remove(id) | Cmd::Call(id, _) | Cmd::Button(id, _), Ok(mut a)) => {
                    a.retain(|n| n.id != id);
                    vec![id]
                }
                (Cmd::Clear, Ok(mut a)) => a.drain(..).map(|n| n.id).collect(),
            };
            for id in gone {
                bus(SERVER[0], SERVER[1], SERVER[2], "CloseNotification", &["u", &id.to_string()]);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_message_without_its_tags() {
        assert_eq!(plain("<b>Hi</b> &amp; <a href=\"x\">bye</a><br/>1 < 2 &lt;b&gt;"), "Hi & bye\n1 < 2 <b>");
        assert_eq!(plain("&amp;lt;"), "&lt;", "only once");
    }
    #[test]
    fn a_message_as_it_is_sent() {
        let v = serde_json::json!(["Nobody", 0, "", "Title", "<i>Body</i>", [], {"urgency": {"type": "y", "data": 1}}, -1]);
        let n = note(&v, 1).unwrap();
        assert_eq!((n.app.as_str(), n.title.as_str(), n.body.as_str(), n.face), ("Nobody", "Title", "Body", None));
        assert!(note(&serde_json::json!(["x", 0, "", "", "", [], {}, -1]), 1).is_none());
        let bad = serde_json::json!({"image-data": {"type": "(iiibiiay)", "data": [4000, 4000, 16000, true, 8, 4, [1, 2, 3]]}});
        assert_eq!(face(&bad, "", 1), None, "it says it is larger than it is");
    }
}

// The other bars of this session, one for each further screen, show the same notifications. The first one writes them where only
// this user can read, in memory, and does what the others ask for.

fn shelf() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("glassisle-notes.json"))
}
/// For the bars of the other screens.
pub fn share(all: &[Note]) {
    let Some(p) = shelf() else { return };
    let click = |c: &Click| match c {
        Click::Open(s) => ["open", s.as_str()].map(String::from),
        Click::Tell(s) => ["tell", s.as_str()].map(String::from),
        Click::Named(s) => ["named", s.as_str()].map(String::from),
    };
    let one = |n: &Note| {
        serde_json::json!({
            "id": n.id, "app": n.app, "aumid": n.aumid, "title": n.title, "body": n.body, "at": n.at, "source": n.source, "asks": n.asks,
            "face": n.face.as_ref().map(|f| (f.path.clone(), f.round)), "click": n.click.as_ref().map(click), "buttons": buttons(n.id),
        })
    };
    let text = Value::Array(all.iter().map(one).collect()).to_string();
    let new = p.with_extension("new");
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?.write_all(text.as_bytes())?;
        std::fs::rename(&new, &p)
    };
    let _ = write();
}
fn told(v: &Value) -> Option<Note> {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let click = v["click"].as_array().and_then(|c| {
        let what = c.get(1)?.as_str()?.to_string();
        Some(match c.first()?.as_str()? {
            "open" => Click::Open(what),
            "tell" => Click::Tell(what),
            _ => Click::Named(what),
        })
    });
    let face = v["face"].as_array().and_then(|f| Some(Face { path: f.first()?.as_str()?.into(), round: f.get(1)?.as_bool()? }));
    Some(Note { id: v["id"].as_u64()? as u32, app: s("app"), aumid: s("aumid"), title: s("title"), body: s("body"), at: v["at"].as_i64()?, face, click, source: v["source"].as_str().map(String::from), tray: None, asks: v["asks"].as_bool()? })
}
/// What the first bar has written, if that is new.
pub fn shared() -> Option<Vec<Note>> {
    static LAST: Mutex<Option<std::time::SystemTime>> = Mutex::new(None);
    let p = shelf()?;
    let at = p.metadata().ok()?.modified().ok()?;
    if LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(at) == Some(at) {
        return None;
    }
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    let words = |v: &Value| v["buttons"].as_array().map(|b| b.iter().filter_map(|b| Some((String::new(), b.as_str()?.to_string()))).collect::<Vec<_>>());
    let named = all.iter().filter_map(|v| Some((v["id"].as_u64()? as u32, words(v)?))).collect();
    *BUTTONS.lock().unwrap_or_else(|e| e.into_inner()) = named;
    Some(all.iter().filter_map(told).collect())
}
impl Cmd {
    fn word(self) -> Option<String> {
        Some(match self {
            Cmd::Press(id) => format!("note-press-{id}"),
            Cmd::Remove(id) => format!("note-remove-{id}"),
            Cmd::Button(id, n) => format!("note-button-{id}-{n}"),
            Cmd::Call(id, yes) => format!("note-call-{id}-{}", u8::from(yes)),
            Cmd::Clear => "note-clear".into(),
            Cmd::Look | Cmd::Stop => return None,
        })
    }
    /// What another bar has asked for.
    pub fn named(word: &str) -> Option<Cmd> {
        let mut parts = word.strip_prefix("note-")?.split('-');
        let what = parts.next()?;
        let mut number = || parts.next()?.parse::<u32>().ok();
        Some(match what {
            "press" => Cmd::Press(number()?),
            "remove" => Cmd::Remove(number()?),
            "button" => Cmd::Button(number()?, number()? as usize),
            "call" => Cmd::Call(number()?, number()? == 1),
            "clear" => Cmd::Clear,
            _ => return None,
        })
    }
}
/// For a bar of another screen: the first one is asked to do it.
pub fn forward() -> Sender<Cmd> {
    let (send, get) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        for word in get.iter().filter_map(Cmd::word) {
            let _ = crate::serve::show(&word);
        }
    });
    send
}
#[cfg(test)]
mod shared_tests {
    use super::*;

    #[test]
    fn what_another_bar_asks_for_is_understood() {
        for c in [Cmd::Press(7), Cmd::Remove(8), Cmd::Button(9, 1), Cmd::Call(3, true), Cmd::Clear] {
            assert_eq!(format!("{:?}", Cmd::named(&c.word().unwrap())), format!("{:?}", Some(c)));
        }
        assert!(Cmd::named("note-remove-x").is_none() && Cmd::named("next").is_none());
    }
    #[test]
    fn a_note_is_the_same_on_the_other_screen() {
        let v = serde_json::json!({"id": 4, "app": "A", "aumid": "a", "title": "T", "body": "B", "at": 5, "source": null, "asks": true, "face": ["/x.png", true], "click": ["open", "/f"]});
        let n = told(&v).unwrap();
        assert_eq!((n.id, n.title.as_str(), n.asks, n.click), (4, "T", true, Some(Click::Open("/f".into()))));
        assert!(n.face.is_some_and(|f| f.round));
    }
}
