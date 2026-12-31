use std::time::Instant;

/// Programs for talking, by the file name of their program in small letters.
pub const APPS: &[(&str, &[&str])] = &[
    ("Discord", &["discord", "discordcanary", "discordptb", "vesktop", "webcord", "legcord"]),
    ("TeamSpeak", &["ts3client_linux_amd64", "ts3client", "teamspeak"]),
    ("Microsoft Teams", &["teams-for-linux", "teams"]),
    ("Zoom", &["zoom", "zoom.real"]),
    ("Skype", &["skypeforlinux", "skype"]),
    ("Slack", &["slack"]),
    ("Mumble", &["mumble"]),
];

/// What the program's icon in the notification area says of a call. Discord paints a pale green disc with a dark rim while
/// the microphone is open and silent, a full bright one while its user speaks, and a red stroke through a microphone while they
/// are muted there, or through headphones while they hear nothing either. Nothing else tells that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Open,
    Talking,
    Muted,
    Deaf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// Its name, such as `Discord`, and the path of its program.
    pub name: &'static str,
    pub exe: String,
    /// The microphone it records from is muted in Windows. What is muted inside the program cannot be seen.
    pub muted: bool,
    /// Sound is coming in from the microphone.
    pub talking: bool,
    /// How loud, 0–20.
    pub level: u8,
    /// Its volume in the mixer, if it plays anything.
    pub volume: Option<f32>,
    /// When it was first seen.
    pub since: Instant,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    /// The programs that record from a microphone now.
    Mics(Vec<String>),
    /// Somebody looks, so levels are wanted; `panel`: at the panel, which also shows the volume.
    Look {
        seen: bool,
        panel: bool,
    },
    /// Mute or unmute the microphone the call uses, for all programs, as Windows does.
    Mute(bool),
    Volume(f32),
}

/// Which of them it is.
pub fn app_of(path: &str) -> Option<&'static str> {
    let file = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    APPS.iter().find(|a| a.1.contains(&file.as_str())).map(|a| a.0)
}
pub fn worth_a_look(microphone: &[String]) -> bool {
    microphone.iter().any(|m| app_of(m).is_some())
}

/// How loud it is at the microphone: 0–1, about ten times a second while somebody looks.
struct Ear {
    child: std::process::Child,
    level: std::sync::Arc<std::sync::atomic::AtomicU32>,
}
impl Ear {
    fn new() -> Option<Ear> {
        use std::io::Read;
        use std::os::unix::process::CommandExt;
        let mut c = std::process::Command::new("parec");
        c.args(["--raw", "--format=s16le", "--rate=8000", "--channels=1", "--latency-msec=100", "--client-name=glassisle"]);
        c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).process_group(0);
        // It must never go on listening without this program.
        unsafe {
            c.pre_exec(|| Ok(rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))?));
        }
        let mut child = c.spawn().ok()?;
        let mut from = child.stdout.take()?;
        let level = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let to = level.clone();
        std::thread::spawn(move || {
            let mut b = [0; 1600];
            // Only the loudest moment is kept, nothing of what was said.
            while from.read_exact(&mut b).is_ok() {
                let peak = b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs()).max().unwrap_or(0);
                to.store((f32::from(peak) / 32768.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
            }
        });
        Some(Ear { child, level })
    }
    fn loud(&self) -> f32 {
        f32::from_bits(self.level.load(std::sync::atomic::Ordering::Relaxed))
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Tells of a call while one runs. It hears from `Cmd::Mics` who records.
pub fn start(post: crate::Post<Option<Call>>) -> std::sync::mpsc::Sender<Cmd> {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;
    let (send, get) = channel();
    std::thread::spawn(move || {
        let mut call: Option<Call> = None;
        let mut ear: Option<Ear> = None;
        let (mut seen, mut looked) = (false, Instant::now());
        let own = |exe: &str| super::audio::now().sessions.into_iter().find(|s| s.exe.eq_ignore_ascii_case(exe)).map(|s| s.volume);
        let muted = || super::run::ask("pactl", &["get-source-mute", "@DEFAULT_SOURCE@"]).is_some_and(|a| a.contains("yes"));
        loop {
            let wait = if call.is_none() { 3_600_000 } else if seen { 100 } else { 2000 };
            let was = call.clone();
            match get.recv_timeout(Duration::from_millis(wait)) {
                Ok(Cmd::Mics(all)) => {
                    let found = all.iter().find_map(|m| Some((app_of(m)?, m.clone())));
                    call = found.map(|(name, exe)| match call.take() {
                        Some(c) if c.exe == exe => c,
                        _ => Call { name, volume: own(&exe), exe, muted: muted(), talking: false, level: 0, since: Instant::now() },
                    });
                }
                Ok(Cmd::Look { seen: s, .. }) => seen = s,
                Ok(Cmd::Mute(m)) => {
                    super::run::tell("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", if m { "1" } else { "0" }]);
                    if let Some(c) = &mut call {
                        c.muted = m;
                    }
                }
                Ok(Cmd::Volume(v)) => {
                    if let Some(c) = &mut call {
                        super::audio::each(&c.exe, "set-sink-input-volume", &format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round()));
                        c.volume = Some(v);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Listening is only for the picture of it.
            if seen && call.is_some() {
                ear = ear.or_else(Ear::new);
            } else {
                ear = None;
            }
            if let Some(c) = &mut call {
                if looked.elapsed().as_millis() > 1500 {
                    looked = Instant::now();
                    (c.muted, c.volume) = (muted(), own(&c.exe));
                }
                let loud = ear.as_ref().filter(|_| !c.muted).map_or(0.0, Ear::loud);
                (c.level, c.talking) = ((loud.sqrt() * 20.0).min(20.0) as u8, loud > 0.03);
            }
            if call != was {
                post(call.clone());
            }
        }
    });
    send
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_is_for_talking() {
        assert_eq!((app_of("/usr/share/discord/Discord"), app_of("firefox")), (Some("Discord"), None));
        assert!(worth_a_look(&["x".into(), "ZOOM".into()]));
    }
}
