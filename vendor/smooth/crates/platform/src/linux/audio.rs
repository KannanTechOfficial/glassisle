use super::run::{ask, follow, tell};
use crate::Post;
use serde_json::Value;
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

pub const BANDS: usize = 5;

fn list(what: &str) -> Vec<Value> {
    let said = ask("pactl", &["-f", "json", "list", what]).unwrap_or_default();
    serde_json::from_str(&said).unwrap_or_default()
}
fn volume(v: &Value) -> f32 {
    let all: Vec<f64> = v["volume"].as_object().into_iter().flatten().filter_map(|c| c.1["value"].as_f64()).collect();
    (all.iter().sum::<f64>() / all.len().max(1) as f64 / 65536.0) as f32
}

/// What PipeWire plays on, and who plays.
pub fn now() -> Sound {
    let first = ask("pactl", &["get-default-sink"]).unwrap_or_default().trim().to_string();
    let sinks = list("sinks");
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let is_head = |v: &Value| {
        let what = format!("{} {} {}", v["active_port"], v["properties"]["device.form_factor"], v["properties"]["device.icon_name"]).to_lowercase();
        what.contains("head")
    };
    let devices = sinks.iter().map(|s| Device { id: text(&s["name"]), name: text(&s["description"]), headphones: is_head(s) }).collect();
    let own = sinks.iter().find(|s| s["name"] == first.as_str());
    let mut sessions: Vec<Session> = vec![];
    for i in list("sink-inputs") {
        let p = &i["properties"];
        let exe = [&p["application.process.binary"], &p["application.name"]].iter().find_map(|v| v.as_str()).unwrap_or_default().to_string();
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

fn each(exe: &str, what: &str, to: &str) {
    for i in list("sink-inputs") {
        let p = &i["properties"];
        if [&p["application.process.binary"], &p["application.name"]].iter().any(|v| v.as_str() == Some(exe)) {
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
        const SINK: &str = "@DEFAULT_SINK@";
        let mut said = None;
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
            for c in all {
                match c {
                    Cmd::Volume(v) => tell("pactl", &["set-sink-volume", SINK, &percent(v)]),
                    Cmd::Step(n) => tell("pactl", &["set-sink-volume", SINK, &percent(now().volume + n as f32 * 0.02)]),
                    Cmd::ToggleMute => tell("pactl", &["set-sink-mute", SINK, "toggle"]),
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
