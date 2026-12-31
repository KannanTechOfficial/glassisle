//! What a desktop does for its programs, once the panels of Plasma are gone: it takes their notifications, and it says that there
//! is a place for tray icons. In Plasma both are part of the panels.
use super::notify::{note, Cmd, Event, Note, BUTTONS, MOST};
use crate::Post;
use serde_json::{json, Value};
use smooth_core::toast::Click;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::blocking::{connection, Connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value as Any};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// Why one was closed.
const EXPIRED: u32 = 1;
const DISMISSED: u32 = 2;
const ASKED: u32 = 3;

struct Server {
    all: Arc<Mutex<Vec<Note>>>,
    say: Arc<Post<Event>>,
    /// One that is over by itself.
    over: Sender<(u32, Instant)>,
    last: u32,
}

/// The way `busctl` writes it, which is what `note` reads.
fn plain(v: &Any<'_>) -> Value {
    match v {
        Any::U8(n) => json!(n),
        Any::Bool(b) => json!(b),
        Any::I32(n) => json!(n),
        Any::U32(n) => json!(n),
        Any::I64(n) => json!(n),
        Any::U64(n) => json!(n),
        Any::Str(s) => json!(s.as_str()),
        Any::Array(a) => a.iter().map(plain).collect(),
        Any::Structure(s) => s.fields().iter().map(plain).collect(),
        Any::Value(v) => plain(v),
        _ => Value::Null,
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["actions", "body", "body-hyperlinks", "body-markup", "icon-static", "persistence"]
    }
    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("GlassIsle", "KannanTechOfficial", env!("CARGO_PKG_VERSION"), "1.2")
    }
    #[allow(clippy::too_many_arguments)]
    fn notify(&mut self, app: String, replaces: u32, icon: String, title: String, body: String, actions: Vec<String>, hints: HashMap<String, OwnedValue>, _time: i32) -> u32 {
        self.last = self.last.checked_add(1).unwrap_or(1);
        let hints: serde_json::Map<String, Value> = hints.iter().map(|(k, v)| (k.clone(), json!({ "data": plain(v) }))).collect();
        let passing = hints.get("transient").is_some_and(|t| t["data"] == json!(true) || t["data"] == json!(1));
        let id = if replaces > 0 { replaces } else { self.last };
        let asked = json!([app, replaces, icon, title, body, &actions, hints]);
        let Some(mut n) = note(&asked, u64::from(self.last)) else { return id };
        n.id = id;
        let extra: Vec<(String, String)> = actions.chunks_exact(2).filter(|a| a[0] != "default" && !a[1].trim().is_empty()).map(|a| (a[0].clone(), a[1].trim().to_string())).collect();
        if let Ok(mut b) = BUTTONS.lock() {
            b.retain(|o| o.0 != id);
            if !extra.is_empty() {
                b.push((id, extra));
            }
            let many = b.len().saturating_sub(MOST);
            b.drain(..many);
        }
        if let Ok(mut all) = self.all.lock() {
            all.retain(|o| o.id != id);
            if let Some(r) = crate::calls::of(&n, &asked) {
                (self.say)(Event::Call(Box::new(r)));
            }
            all.insert(0, n);
            all.truncate(MOST);
            (self.say)(Event::All(all.clone(), vec![id]));
        }
        if passing {
            let _ = self.over.send((id, Instant::now()));
        }
        id
    }
    async fn close_notification(&self, id: u32, #[zbus(signal_emitter)] to: SignalEmitter<'_>) {
        if self.forget(id) {
            let _ = to.notification_closed(id, ASKED).await;
        }
    }
    #[zbus(signal)]
    async fn notification_closed(to: &SignalEmitter<'_>, id: u32, reason: u32) -> zbus::Result<()>;
    #[zbus(signal)]
    async fn action_invoked(to: &SignalEmitter<'_>, id: u32, action: &str) -> zbus::Result<()>;
}
impl Server {
    fn forget(&self, id: u32) -> bool {
        let Ok(mut all) = self.all.lock() else { return false };
        let many = all.len();
        all.retain(|n| n.id != id);
        let gone = all.len() < many;
        if gone {
            (self.say)(Event::All(all.clone(), vec![]));
        }
        gone
    }
}

fn list() -> std::path::PathBuf {
    crate::util::data_dir().join("notifications.json")
}
/// Only for the one they were for. Pictures that came with them are gone after a while.
fn keep(all: &[Note]) {
    use std::io::Write;
    let one = |n: &Note| {
        let file = match &n.click {
            Some(Click::Open(f)) => Some(f),
            _ => None,
        };
        json!({ "id": n.id, "app": n.app, "aumid": n.aumid, "title": n.title, "body": n.body, "at": n.at, "file": file })
    };
    let text = Value::Array(all.iter().map(one).collect()).to_string();
    let new = list().with_extension("new");
    let _ = std::fs::remove_file(&new);
    let open = std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().write(true).create_new(true), 0o600).open(&new);
    if open.and_then(|mut f| f.write_all(text.as_bytes())).is_ok() {
        let _ = std::fs::rename(&new, list());
    }
}
fn before() -> Vec<Note> {
    let text = std::fs::read_to_string(list()).unwrap_or_default();
    read(&text)
}
fn read(text: &str) -> Vec<Note> {
    let all: Vec<Value> = serde_json::from_str(text).unwrap_or_default();
    let one = |v: Value| {
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let click = v["file"].as_str().map(|f| Click::Open(f.into()));
        Some(Note {
            id: v["id"].as_u64()? as u32,
            app: s("app"),
            aumid: s("aumid"),
            title: s("title"),
            body: s("body"),
            at: v["at"].as_i64()?,
            face: None,
            click,
            source: None,
            tray: None,
            asks: false,
        })
    };
    all.into_iter().filter_map(one).take(MOST).collect()
}

/// Take the notifications of all programs. `None` if somebody else does, and goes on doing so.
pub(super) fn notifications(say: Arc<Post<Event>>) -> Option<Sender<Cmd>> {
    let before = before();
    let last = before.iter().map(|n| n.id).max().unwrap_or(0);
    let all: Arc<Mutex<Vec<Note>>> = Arc::new(Mutex::new(before));
    // Whatever is said is also written down, so that the list is there again the next time.
    let say: Arc<Post<Event>> = {
        let to = say.clone();
        Arc::new(Arc::new(move |e: Event| {
            if let Event::All(all, _) = &e {
                keep(all);
            }
            to(e);
        }))
    };
    let (over, passing) = channel::<(u32, Instant)>();
    let server = Server { all: all.clone(), say: say.clone(), over, last };
    let c = connection::Builder::session().ok()?.serve_at(PATH, server).ok()?.build().ok()?;
    // Plasma lets go of it a moment after its panels have gone.
    let ours = (0..20).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        matches!(c.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()), Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner))
    });
    if !ours {
        return None;
    }
    if let Ok(a) = all.lock() {
        say(Event::All(a.clone(), vec![]));
    }
    let closed = |c: &Connection, id: u32, why: u32| {
        let _ = c.emit_signal(None::<&str>, PATH, NAME, "NotificationClosed", &(id, why));
    };
    let (c2, all2, say2) = (c.clone(), all.clone(), say.clone());
    std::thread::spawn(move || {
        // Said, and not to be found in the list afterwards.
        while let Ok((id, since)) = passing.recv() {
            // Each from its own beginning, however many wait.
            std::thread::sleep(Duration::from_secs(12).saturating_sub(since.elapsed()));
            let Ok(mut a) = all2.lock() else { return };
            a.retain(|n| n.id != id);
            say2(Event::All(a.clone(), vec![]));
            drop(a);
            closed(&c2, id, EXPIRED);
        }
    });
    let (send, get) = channel::<Cmd>();
    std::thread::spawn(move || {
        while let Ok(cmd) = get.recv() {
            let gone: Vec<u32> = match (cmd, all.lock()) {
                (Cmd::Stop, _) | (_, Err(_)) => return,
                (Cmd::Look, _) => continue,
                (Cmd::Press(id), Ok(mut a)) => {
                    let _ = c.emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &(id, "default"));
                    a.retain(|n| n.id != id);
                    vec![id]
                }
                (Cmd::Call(id, yes), Ok(mut a)) => {
                    if let Some(key) = crate::calls::button(id, yes) {
                        let _ = c.emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &(id, key));
                    }
                    a.retain(|n| n.id != id);
                    vec![id]
                }
                (Cmd::Button(id, n), Ok(mut a)) => {
                    let key = BUTTONS.lock().ok().and_then(|b| Some(b.iter().find(|b| b.0 == id)?.1.get(n)?.0.clone()));
                    if let Some(key) = key {
                        let _ = c.emit_signal(None::<&str>, PATH, NAME, "ActionInvoked", &(id, key));
                    }
                    a.retain(|n| n.id != id);
                    vec![id]
                }
                (Cmd::Remove(id), Ok(mut a)) => {
                    a.retain(|n| n.id != id);
                    vec![id]
                }
                (Cmd::Clear, Ok(mut a)) => a.drain(..).map(|n| n.id).collect(),
            };
            gone.into_iter().for_each(|id| closed(&c, id, DISMISSED));
        }
    });
    Some(send)
}

/// Say that somebody shows tray icons. Many programs have none otherwise.
pub(super) fn tray() {
    std::thread::spawn(|| {
        const WATCHER: &str = "org.kde.StatusNotifierWatcher";
        let name = format!("org.kde.StatusNotifierHost-{}-1", std::process::id());
        let Ok(c) = Connection::session() else { return };
        if c.request_name(name.as_str()).is_err() {
            return;
        }
        let here = || c.call_method(Some(WATCHER), "/StatusNotifierWatcher", Some(WATCHER), "RegisterStatusNotifierHost", &name.as_str()).is_ok();
        let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(&c) else { return };
        // Whoever keeps the list may start later than this, or again.
        let Ok(news) = bus.receive_name_owner_changed_with_args(&[(0, WATCHER)]) else { return };
        here();
        for n in news {
            if n.args().is_ok_and(|a| a.new_owner().is_some()) {
                here();
            }
        }
    });
}

const OWN: &str = "io.github.kannantechofficial.GlassIsle";
const DOOR: &str = "/GlassIsle";
struct Remote(Post<String>);
#[zbus::interface(name = "io.github.kannantechofficial.GlassIsle")]
impl Remote {
    /// Open something, such as `clips`. It closes if it is open.
    fn show(&self, what: String) {
        (self.0)(what);
    }
}
/// Hear what shortcuts and other programs want to be opened.
pub fn remote(post: Post<String>) {
    let c = connection::Builder::session().and_then(|b| b.serve_at(DOOR, Remote(post))).and_then(|b| b.name(OWN)).and_then(|b| b.build());
    // It is heard for as long as the connection is there.
    std::mem::forget(c);
}
/// Whether one runs.
pub fn runs() -> bool {
    let has = |c: Connection| c.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &OWN).ok()?.body().deserialize::<bool>().ok();
    Connection::session().ok().and_then(has).unwrap_or(false)
}
/// Tell the one that runs.
pub fn show(what: &str) -> Result<(), String> {
    let c = Connection::session().map_err(|e| e.to_string())?;
    c.call_method(Some(OWN), DOOR, Some(OWN), "Show", &what).map(drop).map_err(|_| "GlassIsle does not run in place of the panels".to_string())
}

// Copying, moving and downloading of other programs. In Plasma the panels show it, and without somebody who does each program
// opens a window of its own for it.

#[derive(Clone, Default)]
struct Job {
    path: String,
    app: String,
    title: String,
    total: u64,
    done: u64,
    percent: u32,
    paused: bool,
    can_pause: bool,
}
static JOBS: Mutex<Vec<Job>> = Mutex::new(vec![]);
static ANSWERS: std::sync::OnceLock<Connection> = std::sync::OnceLock::new();

/// Names stay for as long as the program runs, so each is kept once.
fn kept(name: &str) -> &'static str {
    static ALL: Mutex<Vec<&'static str>> = Mutex::new(vec![]);
    let Ok(mut all) = ALL.lock() else { return "" };
    if let Some(n) = all.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    all.push(n);
    n
}
pub(super) fn jobs() -> Vec<(crate::downloads::Download, u64)> {
    let Ok(all) = JOBS.lock() else { return vec![] };
    let one = |j: &Job| {
        let mut d = crate::downloads::Download::job(j.path.clone(), if j.title.is_empty() { j.app.clone() } else { j.title.clone() }, kept(&j.app));
        d.total = if j.total > 0 { Some(j.total) } else { (j.percent > 0).then_some(100) };
        d.can_pause = j.can_pause;
        d.state = if j.paused { crate::downloads::State::Paused } else { crate::downloads::State::Running };
        (d, if j.total > 0 { j.done } else { u64::from(j.percent) })
    };
    all.iter().map(one).collect()
}
/// Ask a program to pause its job, to go on with it, or to stop it.
pub(super) fn job(path: &str, what: &str) {
    if let Some(c) = ANSWERS.get().filter(|_| path.starts_with("/JobView")) {
        for i in ["org.kde.JobViewV2", "org.kde.JobViewV3"] {
            let _ = c.emit_signal(None::<&str>, path, i, what, &());
        }
    }
}
fn change(path: &str, f: impl FnOnce(&mut Job)) {
    if let Some(j) = JOBS.lock().ok().as_mut().and_then(|all| all.iter_mut().find(|j| j.path == path)) {
        f(j);
    }
}
fn over(path: &str) {
    if let Ok(mut all) = JOBS.lock() {
        all.retain(|j| j.path != path);
    }
}

/// What programs tell of one job: the older way, and the newer one.
struct View2(String);
#[zbus::interface(name = "org.kde.JobViewV2")]
impl View2 {
    #[zbus(name = "terminate")]
    fn terminate(&self, _error: String) {
        over(&self.0);
    }
    #[zbus(name = "setSuspended")]
    fn suspended(&self, on: bool) {
        change(&self.0, |j| j.paused = on);
    }
    #[zbus(name = "setTotalAmount")]
    fn total(&self, amount: u64, unit: String) {
        if unit == "bytes" {
            change(&self.0, |j| j.total = amount);
        }
    }
    #[zbus(name = "setProcessedAmount")]
    fn done(&self, amount: u64, unit: String) {
        if unit == "bytes" {
            change(&self.0, |j| j.done = amount);
        }
    }
    #[zbus(name = "setPercent")]
    fn percent(&self, percent: u32) {
        change(&self.0, |j| j.percent = percent);
    }
    #[zbus(name = "setSpeed")]
    fn speed(&self, _bytes: u64) {}
    #[zbus(name = "setInfoMessage")]
    fn info(&self, message: String) {
        change(&self.0, |j| j.title = message);
    }
    #[zbus(name = "setDescriptionField")]
    fn field(&self, _number: u32, _name: String, _value: String) -> bool {
        true
    }
    #[zbus(name = "clearDescriptionField")]
    fn clear(&self, _number: u32) {}
    #[zbus(name = "setDestUrl")]
    fn destination(&self, _url: OwnedValue) {}
    #[zbus(name = "setError")]
    fn error(&self, _code: u32) {}
    #[zbus(signal, name = "suspendRequested")]
    async fn suspend_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal, name = "resumeRequested")]
    async fn resume_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal, name = "cancelRequested")]
    async fn cancel_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
}
struct View3(String);
#[zbus::interface(name = "org.kde.JobViewV3")]
impl View3 {
    #[zbus(name = "terminate")]
    fn terminate(&self, _error: u32, _message: String, _hints: HashMap<String, OwnedValue>) {
        over(&self.0);
    }
    #[zbus(name = "update")]
    fn update(&self, all: HashMap<String, OwnedValue>) {
        change(&self.0, |j| tell(j, &all));
    }
    #[zbus(signal, name = "suspendRequested")]
    async fn suspend_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal, name = "resumeRequested")]
    async fn resume_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
    #[zbus(signal, name = "cancelRequested")]
    async fn cancel_requested(to: &SignalEmitter<'_>) -> zbus::Result<()>;
}
fn tell(j: &mut Job, all: &HashMap<String, OwnedValue>) {
    let of = |k: &str| all.get(k).map(|v| plain(v)).unwrap_or_default();
    if let Some(t) = of("title").as_str().or(of("infoMessage").as_str()).filter(|t| !t.is_empty()) {
        j.title = t.into();
    }
    j.total = of("totalBytes").as_u64().unwrap_or(j.total);
    j.done = of("processedBytes").as_u64().unwrap_or(j.done);
    j.percent = of("percent").as_u64().map_or(j.percent, |p| p as u32);
    j.paused = of("suspended").as_bool().unwrap_or(j.paused);
}
/// Where programs say that they begin with something.
async fn begin(to: &zbus::ObjectServer, app: String, can: i32, hints: &HashMap<String, OwnedValue>) -> zbus::zvariant::OwnedObjectPath {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let path = format!("/JobViewServer/JobView_{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    // 2: it can be paused.
    let mut j = Job { path: path.clone(), app, can_pause: can & 2 != 0, ..Default::default() };
    tell(&mut j, hints);
    if let Ok(mut all) = JOBS.lock() {
        all.push(j);
        // Programs that have crashed leave theirs behind.
        if all.len() > 40 {
            all.remove(0);
        }
    }
    let _ = to.at(path.as_str(), View2(path.clone())).await;
    let _ = to.at(path.as_str(), View3(path.clone())).await;
    zbus::zvariant::OwnedObjectPath::try_from(path).unwrap_or_default()
}
struct Jobs1;
#[zbus::interface(name = "org.kde.JobViewServer")]
impl Jobs1 {
    #[zbus(name = "requestView")]
    async fn view(&self, app: String, _icon: String, can: i32, #[zbus(object_server)] to: &zbus::ObjectServer) -> zbus::zvariant::OwnedObjectPath {
        begin(to, app, can, &HashMap::new()).await
    }
}
struct Jobs2;
#[zbus::interface(name = "org.kde.JobViewServerV2")]
impl Jobs2 {
    #[zbus(name = "requestView")]
    async fn view(&self, entry: String, can: i32, hints: HashMap<String, OwnedValue>, #[zbus(object_server)] to: &zbus::ObjectServer) -> zbus::zvariant::OwnedObjectPath {
        let app = crate::apps::owner(&entry).map_or(entry, |a| a.1);
        begin(to, app, can, &hints).await
    }
}
struct Kuiserver;
#[zbus::interface(name = "org.kde.kuiserver")]
impl Kuiserver {
    #[zbus(name = "registerService")]
    fn register(&self, _service: String, _path: String) {}
    /// Whether programs have to show it themselves.
    #[zbus(name = "requiresJobTracker")]
    fn required(&self) -> bool {
        false
    }
    #[zbus(name = "registeredJobContacts")]
    fn contacts(&self) -> Vec<String> {
        vec![]
    }
}
/// Take over the jobs of other programs. Whoever has them keeps them.
pub fn take_jobs() {
    std::thread::spawn(|| {
        const DOOR: &str = "/JobViewServer";
        let c = connection::Builder::session().and_then(|b| b.serve_at(DOOR, Jobs1)).and_then(|b| b.serve_at(DOOR, Jobs2)).and_then(|b| b.serve_at(DOOR, Kuiserver)).and_then(|b| b.build());
        let Ok(c) = c else { return };
        for name in ["org.kde.kuiserver", "org.kde.JobViewServer"] {
            // Plasma lets go of it a moment after its panels have gone.
            for _ in 0..20 {
                if matches!(c.request_name_with_flags(name, RequestNameFlags::DoNotQueue.into()), Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        let _ = ANSWERS.set(c);
    });
}
