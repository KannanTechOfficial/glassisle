use super::run::{bus, follow};
use crate::image::Pixels;
use crate::Post;
use serde_json::Value;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// Its place among all that offer something to play, and how many these are.
    pub source: Option<usize>,
    pub sources: usize,
}

impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}

impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek)
            && (self.source, self.sources) == (o.source, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the one in this place.
    Source(usize),
    Players,
    Preview(u64, Button),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
    /// So many seconds on, or back.
    Skip(i8),
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
    /// It can go on or back by some seconds. Not asked for on Windows.
    pub can_skip: bool,
}

const PATH: &str = "/org/mpris/MediaPlayer2";
const START: &str = "org.mpris.MediaPlayer2.";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Somebody who offers something to play.
struct Source {
    bus: String,
    app: String,
    state: Value,
}
impl Source {
    fn get(&self, k: &str) -> &Value {
        &self.state[k]["data"]
    }
    fn about(&self, k: &str) -> &Value {
        &self.get("Metadata")[k]["data"]
    }
    fn is(&self, k: &str) -> bool {
        self.get(k) == true
    }
    fn plays(&self) -> bool {
        self.get("PlaybackStatus") == "Playing"
    }
    fn title(&self) -> String {
        self.about("xesam:title").as_str().unwrap_or_default().to_string()
    }
}

fn sources() -> Vec<Source> {
    let names = bus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", &[]);
    let names: Vec<String> = names.and_then(|n| serde_json::from_value::<Vec<Vec<String>>>(n).ok()).into_iter().flatten().flatten().collect();
    // That one only passes on what the others say.
    let players = names.into_iter().filter(|n| n.starts_with(START) && !n.ends_with(".playerctld"));
    let one = |b: String| {
        let state = bus(&b, PATH, PROPERTIES, "GetAll", &["s", PLAYER])?.get(0)?.clone();
        let own = |k| Some(bus(&b, PATH, PROPERTIES, "Get", &["ss", "org.mpris.MediaPlayer2", k])?[0]["data"].as_str()?.to_string());
        let entry = own("DesktopEntry").filter(|e| !e.is_empty()).or_else(|| own("Identity")).unwrap_or_else(|| b[START.len()..].to_string());
        let app = crate::apps::owner(&entry).map_or(entry, |o| o.0);
        Some(Source { bus: b, app, state })
    };
    // A player with nothing in it is not worth mentioning.
    players.filter_map(one).filter(|s| s.get("PlaybackStatus") != "Stopped" && !s.title().is_empty()).collect()
}

fn picture(url: &str) -> Option<Arc<Pixels>> {
    let bytes = match url.strip_prefix("file://") {
        Some(f) => std::fs::read(crate::files::decoded(f)).ok()?,
        None if url.starts_with("https://") => crate::web::bytes(url).ok()?,
        None => return None,
    };
    crate::image::decode(&bytes, 512).ok().map(Arc::new)
}

/// Tells what is played, and does what it is sent.
pub fn start(post: Post<Option<Track>>, players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (send, get) = channel();
    let look = send.clone();
    let args =
        &["--user", "--json=short", "monitor", "--match", "type='signal',path='/org/mpris/MediaPlayer2'", "--match", "type='signal',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'"];
    follow("busctl", args, move |_| {
        let _ = look.send(Cmd::Changed);
    });
    std::thread::spawn(move || {
        let mut chosen: Option<String> = None;
        let mut cover: (String, Option<Arc<Pixels>>) = Default::default();
        let mut said: Option<Option<Track>> = None;
        let mut heard: Option<Vec<Player>> = None;
        let mut cmd = std::collections::VecDeque::from([Cmd::Sessions]);
        while let Some(c) = cmd.pop_front().or_else(|| get.recv().ok()) {
            let mut all = sources();
            // Whoever plays goes first, and the one that was followed before the others.
            let at = |all: &[Source]| {
                let own = all.iter().position(|s| Some(&s.bus) == chosen.as_ref());
                own.filter(|n| all[*n].plays()).or_else(|| all.iter().position(Source::plays)).or(own).or((!all.is_empty()).then_some(0))
            };
            let mut n = match c {
                Cmd::Source(n) if n < all.len() => Some(n),
                _ => at(&all),
            };
            if let Some(s) = n.map(|n| &all[n]) {
                let tell = |member: &str, args: &[&str]| bus(&s.bus, PATH, PLAYER, member, args);
                match c {
                    Cmd::Toggle => tell("PlayPause", &[]),
                    Cmd::Next => tell("Next", &[]),
                    Cmd::Prev => tell("Previous", &[]),
                    Cmd::Seek(to) => {
                        let track = s.about("mpris:trackid").as_str().unwrap_or("/org/mpris/MediaPlayer2/TrackList/NoTrack");
                        tell("SetPosition", &["ox", track, &((to * 1e6) as i64).to_string()])
                    }
                    _ => None,
                };
            }
            // The keys below the pictures of windows are for the player of that window.
            if let Cmd::Preview(key, button) = c {
                if let Some(s) = all.get(key as usize) {
                    let by = |n: i8| (i64::from(n) * 1_000_000).to_string();
                    // Without the two lines a number below zero would be taken for an option.
                    let _ = match button {
                        Button::Previous => bus(&s.bus, PATH, PLAYER, "Previous", &[]),
                        Button::Play => bus(&s.bus, PATH, PLAYER, "Play", &[]),
                        Button::Pause => bus(&s.bus, PATH, PLAYER, "Pause", &[]),
                        Button::Next => bus(&s.bus, PATH, PLAYER, "Next", &[]),
                        Button::Skip(n) => bus(&s.bus, PATH, PLAYER, "Seek", &["x", "--", &by(n)]),
                    };
                }
            }
            // The button shows what was asked for; whoever does not do it is to be shown as it is.
            if c == Cmd::Toggle {
                said = None;
            }
            // Changes come in crowds, and what was asked for takes a moment.
            std::thread::sleep(std::time::Duration::from_millis(80));
            for later in get.try_iter() {
                if !matches!(later, Cmd::Changed | Cmd::Sessions | Cmd::Song | Cmd::Players) {
                    cmd.push_back(later);
                }
            }
            all = sources();
            if let Cmd::Source(_) = c {
                n = n.filter(|n| *n < all.len());
            } else {
                n = at(&all);
            }
            let track = n.map(|n| {
                let s = &all[n];
                let url = s.about("mpris:artUrl").as_str().unwrap_or_default();
                if cover.0 != url {
                    cover = (url.to_string(), picture(url));
                }
                let artist: Vec<&str> = s.about("xesam:artist").as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let seconds = |v: &Value| v.as_f64().unwrap_or(0.0) / 1e6;
                Track {
                    app: s.app.clone(),
                    title: s.title(),
                    artist: artist.join(", "),
                    cover: cover.1.clone(),
                    playing: s.plays(),
                    position: seconds(s.get("Position")),
                    duration: seconds(s.about("mpris:length")),
                    at: Instant::now(),
                    can_next: s.is("CanGoNext"),
                    can_prev: s.is("CanGoPrevious"),
                    can_seek: s.is("CanSeek"),
                    source: Some(n),
                    sources: all.len(),
                }
            });
            chosen = n.map(|n| all[n].bus.clone());
            if said.as_ref() != Some(&track) {
                said = Some(track.clone());
                post(track);
            }
            let list: Vec<Player> = all
                .iter()
                .enumerate()
                .map(|(i, s)| Player {
                    key: i as u64,
                    app: s.app.clone(),
                    playing: s.plays(),
                    can_play_pause: s.is("CanPlay") || s.is("CanPause"),
                    can_prev: s.is("CanGoPrevious"),
                    can_next: s.is("CanGoNext"),
                    can_skip: s.is("CanSeek"),
                })
                .collect();
            if heard.as_ref() != Some(&list) {
                heard = Some(list.clone());
                players(list);
            }
        }
    });
    send
}
