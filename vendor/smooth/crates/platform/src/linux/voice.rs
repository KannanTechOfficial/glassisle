use std::time::Instant;

/// Programs for talking, by the file name of their program in small letters.
pub const APPS: &[(&str, &[&str])] = &[
    ("Discord", &["discord.exe", "discordcanary.exe", "discordptb.exe"]),
    ("TeamSpeak", &["ts3client_win64.exe", "ts3client_win32.exe", "teamspeak.exe"]),
    ("Microsoft Teams", &["ms-teams.exe", "teams.exe"]),
    ("Zoom", &["zoom.exe"]),
    ("Skype", &["skype.exe"]),
    ("Slack", &["slack.exe"]),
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
