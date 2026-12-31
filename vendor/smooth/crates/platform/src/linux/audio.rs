use super::run::{ask, follow, tell};
use crate::Post;
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub headphones: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Program path, or empty for system sounds.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
}

impl Session {
    /// Is it the sound of `app`, by the name that has in the media controls?
    pub fn is_of(&self, app: &str) -> bool {
        let stem = std::path::Path::new(&self.exe).file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        stem.len() > 2 && app.to_lowercase().contains(&stem)
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sound {
    pub volume: f32,
    pub muted: bool,
    /// Whether all microphones are muted; `None` when there is none, or nobody has asked yet.
    pub quiet: Option<bool>,
    /// Id of the output in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    pub sessions: Vec<Session>,
    /// The program that `SessionStep` was just for, and how loud it is now.
    pub stepped: Option<(String, f32)>,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    Volume(f32),
    /// Change by hundredths.
    Step(i32),
    /// Let hear how loud it is now.
    Chime,
    ToggleMute,
    Device(String),
    Session(String, f32),
    /// Change the volume of one app by hundredths.
    SessionStep(String, i32),
    SessionMute(String, bool),
    /// Keep the per-app list fresh; only while someone is looking at it.
    Watch(bool),
    /// The same for the microphones.
    WatchMicrophones(bool),
    /// Mute every microphone, or let them hear again.
    MuteMicrophones(bool),
}

pub use crate::levels::BANDS;

static LISTENING: AtomicU32 = AtomicU32::new(0);

/// Listen to what is played and report how much each band moves, about 20 times a second. Only the levels leave this function; the
/// sound itself is thrown away.
pub fn listen(app: String, post: Post<[f32; BANDS]>) {
    use crate::levels::{bands, Dance, N};
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    const RATE: usize = 24000;
    let me = LISTENING.fetch_add(1, Relaxed) + 1;
    std::thread::spawn(move || {
        while LISTENING.load(Relaxed) == me {
            let mut c = std::process::Command::new("parec");
            c.args(["--raw", "--format=float32le", "--rate=24000", "--channels=1", "--latency-msec=50", "--client-name=glassisle"]);
            // Only the player, so that the bars do not dance to a message or a call. If it cannot be told, all there is.
            let own = |(i, exe): &(Value, String)| i["corked"] == false && Session { exe: exe.clone(), volume: 0.0, muted: false, playing: true }.is_of(&app);
            c.arg(streams().iter().find(|s| own(s)).map_or("--device=@DEFAULT_MONITOR@".into(), |s| format!("--monitor-stream={}", s.0["index"])));
            c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).process_group(0);
            // It must never go on listening without this program.
            unsafe {
                c.pre_exec(|| Ok(rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))?));
            }
            let Ok(mut child) = c.spawn() else { return };
            if let Some(mut from) = child.stdout.take() {
                let (mut ring, mut at, mut dance) = (vec![0_f32; N], 0, Dance::default());
                let mut b = vec![0; RATE / 20 * 4];
                while LISTENING.load(Relaxed) == me && from.read_exact(&mut b).is_ok() {
                    for s in b.chunks_exact(4) {
                        ring[at] = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                        at = (at + 1) % N;
                    }
                    if let Some(v) = dance.step(bands(&ring, at, RATE as f32)).filter(|_| LISTENING.load(Relaxed) == me) {
                        post(v);
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            // The output has gone, or there is no sound here.
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}
pub fn stop_listening() {
    LISTENING.fetch_add(1, Relaxed);
}

pub(crate) fn list(what: &str) -> Vec<Value> {
    let said = ask("pactl", &["-f", "json", "list", what]).unwrap_or_default();
    serde_json::from_str(&said).unwrap_or_default()
}
fn volume(v: &Value) -> f32 {
    let all: Vec<f64> = v["volume"].as_object().into_iter().flatten().filter_map(|c| c.1["value"].as_f64()).collect();
    (all.iter().sum::<f64>() / all.len().max(1) as f64 / 65536.0) as f32
}

/// Easy Effects takes the sound of all programs in here. How loud this is changes nothing that can be heard.
const EFFECTS: &str = "easyeffects_sink";
/// Where its last step goes to, in what `pw-link -l` says.
fn after_effects(links: &str) -> Option<String> {
    let mut ours = false;
    for l in links.lines() {
        if !l.starts_with(' ') {
            ours = l.starts_with("ee_soe_output_level:output_");
        } else if let Some(to) = l.trim().strip_prefix("|->").filter(|_| ours) {
            return to.trim().rsplit_once(':').map(|t| t.0.to_string());
        }
    }
    None
}
fn first_sink() -> String {
    ask("pactl", &["get-default-sink"]).unwrap_or_default().trim().to_string()
}
/// The device that would be chosen: headphones that were connected go before the speakers.
fn best_device(sinks: &[Value]) -> Option<String> {
    let rank = |s: &Value| match &s["properties"]["priority.session"] {
        Value::String(t) => t.parse().unwrap_or(0),
        v => v.as_i64().unwrap_or(0),
    };
    let real = sinks.iter().filter(|s| s["name"] != EFFECTS && s["properties"]["device.api"].is_string());
    real.max_by_key(|s| rank(s)).and_then(|s| s["name"].as_str()).map(String::from)
}
/// The one whose volume is heard: behind the effects, if there are any. While nothing plays they lead nowhere.
fn heard(first: &str, sinks: &[Value]) -> String {
    let behind = || ask("pw-link", &["-l"]).and_then(|l| after_effects(&l)).filter(|n| sinks.iter().any(|s| s["name"] == n.as_str())).or_else(|| best_device(sinks));
    (first == EFFECTS).then(behind).flatten().unwrap_or_else(|| first.to_string())
}

/// How loud one is, in the steps of PipeWire, and if it is muted.
type Level = (u32, bool);
#[derive(Clone, Debug, PartialEq)]
struct Pair {
    real: String,
    effects: Level,
    heard: Level,
}
/// What the two have to become after a change. The keys for the volume turn the one that is not heard, so the other follows it.
/// Anything else, and another device, counts as it is.
fn together(was: Option<&Pair>, is: &Pair) -> Level {
    match was {
        Some(w) if w.real == is.real && w.effects != is.effects => (is.effects.0.min(65536), is.effects.1),
        _ => is.heard,
    }
}
fn keep_together(was: &mut Option<Pair>) {
    let first = first_sink();
    let sinks = list("sinks");
    let real = heard(&first, &sinks);
    if real == first {
        *was = None;
        return;
    }
    let level = |name: &str| sinks.iter().find(|s| s["name"] == name).map(|s| ((volume(s) * 65536.0).round() as u32, s["mute"] == true));
    let (Some(effects), Some(of_real)) = (level(EFFECTS), level(&real)) else { return };
    let is = Pair { real, effects, heard: of_real };
    let to = together(was.as_ref(), &is);
    for (name, has) in [(EFFECTS, is.effects), (&is.real, is.heard)] {
        if has.0 != to.0 {
            tell("pactl", &["set-sink-volume", name, &to.0.to_string()]);
        }
        if has.1 != to.1 {
            tell("pactl", &["set-sink-mute", name, if to.1 { "1" } else { "0" }]);
        }
    }
    *was = Some(Pair { effects: to, heard: to, ..is });
}

/// What PipeWire plays on, and who plays.
/// What is played now, and the program behind each. Some play through a library that only gives its own name, as LastWave does
/// with `mpv`; who is connected says more.
fn streams() -> Vec<(Value, String)> {
    let all = list("sink-inputs");
    let bare = |i: &Value| i["properties"]["application.process.binary"].as_str().is_none();
    let who = if all.iter().any(bare) { list("clients") } else { vec![] };
    all.into_iter().map(|i| { let exe = behind(&i, &who); (i, exe) }).collect()
}
fn behind(i: &Value, clients: &[Value]) -> String {
    let p = &i["properties"];
    // A number in one list, a text in the other.
    let same = |c: &&Value| c["index"].to_string().trim_matches('"') == i["client"].to_string().trim_matches('"');
    let client = clients.iter().find(same).map(|c| &c["properties"]["application.process.binary"]);
    [Some(&p["application.process.binary"]), client, Some(&p["application.name"])].into_iter().flatten().find_map(|v| v.as_str()).unwrap_or_default().to_string()
}
pub fn now() -> Sound {
    let first = first_sink();
    let sinks = list("sinks");
    let real = heard(&first, &sinks);
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let is_head = |v: &Value| {
        let what = format!("{} {} {}", v["active_port"], v["properties"]["device.form_factor"], v["properties"]["device.icon_name"]).to_lowercase();
        what.contains("head")
    };
    let devices = sinks.iter().map(|s| Device { id: text(&s["name"]), name: text(&s["description"]), headphones: is_head(s) }).collect();
    let own = sinks.iter().find(|s| s["name"] == real.as_str());
    let mut sessions: Vec<Session> = vec![];
    for (i, exe) in streams() {
        let p = &i["properties"];
        // Effects between the programs and the speakers are not programs.
        if exe.is_empty() || p["media.role"] == "DSP" || exe.contains("easyeffects") {
            continue;
        }
        let one = Session { exe, volume: volume(&i), muted: i["mute"] == true, playing: i["corked"] == false };
        match sessions.iter_mut().find(|s| s.exe == one.exe) {
            Some(s) => s.playing |= one.playing,
            None => sessions.push(one),
        }
    }
    Sound { volume: own.map_or(0.0, volume).min(1.0), muted: own.is_some_and(|s| s["mute"] == true), quiet: None, device: first, devices, sessions, stepped: None }
}

pub(crate) fn each(exe: &str, what: &str, to: &str) {
    for (i, own) in streams() {
        if own == exe || i["properties"]["application.name"] == exe {
            tell("pactl", &[what, &i["index"].to_string(), to]);
        }
    }
}

/// Tells of every change, and does what it is sent.
pub fn start(post: Post<Sound>) -> Sender<Cmd> {
    let (send, get) = channel();
    let look = send.clone();
    follow("pactl", &["subscribe"], move |l| {
        if l.contains("sink") || l.contains("server") {
            let _ = look.send(Cmd::Refresh);
        }
    });
    std::thread::spawn(move || {
        let percent = |v: f32| format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round());
        let mut said = None;
        let mut pair = None;
        keep_together(&mut pair);
        let _ = say(&post, &mut said);
        while let Ok(first) = get.recv() {
            // A slider sends more than can be done; only the last of each kind counts.
            let mut all: Vec<Cmd> = vec![first];
            std::thread::sleep(std::time::Duration::from_millis(15));
            for c in get.try_iter() {
                if let Some(last) = all
                    .last_mut()
                    .filter(|l| matches!((&**l, &c), (Cmd::Volume(_), Cmd::Volume(_)) | (Cmd::Refresh, Cmd::Refresh)) || matches!((&**l, &c), (Cmd::Session(a, _), Cmd::Session(b, _)) if a == b))
                {
                    *last = c;
                } else {
                    all.push(c);
                }
            }
            let sink = if all.iter().any(|c| matches!(c, Cmd::Volume(_) | Cmd::Step(_) | Cmd::ToggleMute)) { heard(&first_sink(), &list("sinks")) } else { String::new() };
            for c in all {
                match c {
                    Cmd::Volume(v) => tell("pactl", &["set-sink-volume", &sink, &percent(v)]),
                    Cmd::Step(n) => tell("pactl", &["set-sink-volume", &sink, &percent(now().volume + n as f32 * 0.02)]),
                    Cmd::ToggleMute => tell("pactl", &["set-sink-mute", &sink, "toggle"]),
                    Cmd::Device(id) => tell("pactl", &["set-default-sink", &id]),
                    Cmd::MuteMicrophones(on) => tell("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", if on { "1" } else { "0" }]),
                    Cmd::Session(exe, v) => {
                        each(&exe, "set-sink-input-volume", &percent(v));
                        true
                    }
                    Cmd::SessionMute(exe, on) => {
                        each(&exe, "set-sink-input-mute", if on { "1" } else { "0" });
                        true
                    }
                    Cmd::Refresh | Cmd::Chime | Cmd::SessionStep(..) | Cmd::Watch(_) | Cmd::WatchMicrophones(_) => true,
                };
            }
            keep_together(&mut pair);
            let _ = say(&post, &mut said);
        }
    });
    send
}
fn say(post: &Post<Sound>, said: &mut Option<Sound>) -> bool {
    let s = now();
    let new = said.as_ref() != Some(&s);
    if new {
        *said = Some(s.clone());
        post(s);
    }
    new
}

/// Something is over.
pub fn ding() {
    let all = ["/usr/share/sounds/ocean/stereo/completion-success.oga", "/usr/share/sounds/freedesktop/stereo/complete.oga"];
    if let Some(f) = all.iter().find(|f| std::path::Path::new(f).is_file()) {
        std::thread::spawn(|| super::run::tell("pw-play", &[f]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_plays_through_a_library() {
        let v = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        let clients = [v(r#"{"index": 7, "properties": {"application.process.binary": "lastwave"}}"#)];
        assert_eq!(behind(&v(r#"{"client": "7", "properties": {"application.name": "mpv"}}"#), &clients), "lastwave");
        assert_eq!(behind(&v(r#"{"client": "8", "properties": {"application.name": "mpv"}}"#), &clients), "mpv");
        assert_eq!(behind(&v(r#"{"client": "7", "properties": {"application.process.binary": "chrome"}}"#), &clients), "chrome");
    }
    #[test]
    fn the_device_behind_the_effects_is_found() {
        let links = "easyeffects_sink:monitor_FL\n  |-> ee_soe_bass_enhancer:input_FL\nee_soe_output_level:input_FL\n  |<- ee_soe_spectrum:output_FL\nee_soe_output_level:output_FL\n  |-> alsa_output.pci.analog-stereo:playback_FL\n";
        assert_eq!(after_effects(links).as_deref(), Some("alsa_output.pci.analog-stereo"));
        assert_eq!(after_effects("mpv:output_FL\n  |-> easyeffects_sink:playback_FL\n"), None);
    }
    #[test]
    fn while_nothing_plays_the_best_device_counts() {
        let one = |name: &str, rank: &str| serde_json::json!({ "name": name, "properties": { "device.api": "alsa", "priority.session": rank } });
        let effects = serde_json::json!({ "name": EFFECTS, "properties": { "priority.session": "9999" } });
        assert_eq!(best_device(&[effects.clone(), one("speakers", "1009"), one("headphones", "1010")]).as_deref(), Some("headphones"));
        assert_eq!(best_device(&[effects]), None);
    }
    #[test]
    fn both_volumes_stay_the_same() {
        let p = |real: &str, effects, heard| Pair { real: real.into(), effects, heard };
        let was = p("a", (100, false), (100, false));
        assert_eq!(together(None, &p("a", (9, false), (50, false))), (50, false), "at first what is heard counts");
        assert_eq!(together(Some(&was), &p("a", (120, false), (100, false))), (120, false), "a key");
        assert_eq!(together(Some(&was), &p("a", (100, true), (100, false))), (100, true));
        assert_eq!(together(Some(&was), &p("a", (100, false), (80, false))), (80, false), "our slider");
        assert_eq!(together(Some(&was), &p("a", (90000, false), (100, false))), (65536, false), "never louder than it can be");
        assert_eq!(together(Some(&was), &p("b", (100, false), (30, false))), (30, false), "headphones keep their own");
    }
}
