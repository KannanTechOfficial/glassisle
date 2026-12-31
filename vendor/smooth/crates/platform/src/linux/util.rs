use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Choices the user made in Windows that the shell follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub h24: bool,
    /// The language Windows is in, one of `i18n::locales`.
    pub language: &'static str,
    /// The accent colour of Windows as `0xrrggbb`, the shades it uses itself: on dark, on light. Programs with moving
    /// wallpapers can keep it in step with the picture.
    pub accent: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: isize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub primary: bool,
}

/// Utility: what a screen is called, and how to know it again.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenName {
    /// As in `Monitor::name`: `\\.\DISPLAY1`. Windows may give it to another screen after a restart.
    pub device: String,
    /// The model and where it is plugged in. Stays the same. The app finds it in the same way.
    pub key: String,
    /// `EK220Q H3`; empty for the screen of a laptop.
    pub model: String,
}

pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Where our settings are.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SMOOTH_HOME") {
        return p.into();
    }
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share");
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(home).join(smooth_core::APP)
}
pub fn to_local(utc: i64) -> i64 {
    use chrono::{Local, Offset, TimeZone};
    utc + Local.timestamp_opt(utc, 0).earliest().map_or(0, |t| t.offset().fix().local_minus_utc() as i64)
}
pub fn local_now() -> i64 {
    to_local(now())
}
/// Whether the corners and the materials of Windows 11 are there. Ours look like those.
pub fn win11() -> bool {
    true
}
/// What is set in Plasma, and how the language writes the time.
pub fn system_look() -> SystemLook {
    let globals = std::fs::read_to_string(config_dir().join("kdeglobals")).unwrap_or_default();
    let light = value(&globals, "Colors:Window", "BackgroundNormal").and_then(|v| {
        let c: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        (c.len() >= 3).then(|| c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722)
    });
    let slow: Option<f32> = value(&globals, "KDE", "AnimationDurationFactor").and_then(|v| v.parse().ok());
    let time = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_TIME")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let h12 = ["en_US", "en_IN", "en_CA", "en_AU", "en_NZ", "en_PH", "hi_IN", "ta_IN"].iter().any(|l| time.starts_with(l));
    SystemLook { dark: light.is_none_or(|l| l < 128.0), transparency: true, animations: slow.is_none_or(|s| s > 0.0), h24: !h12, language: "en", accent: None }
}
pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
}
/// One value from a file with [groups].
pub fn value(text: &str, group: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            inside = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) == Some(group);
        } else if let Some((k, v)) = l.split_once('=').filter(|_| inside) {
            if k.trim() == key {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}
/// Whether a comma stands before the parts of a whole.
pub fn decimal_comma() -> bool {
    let lang = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_NUMERIC")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let point = ["en", "zh", "ja", "ko", "he", "th", "hi", "ta", "te", "bn", "ml", "kn", "mr", "gu", "pa", "ms", "ga", "mt", "C"];
    !lang.is_empty() && !point.contains(&lang.split(['_', '.']).next().unwrap_or_default()) && !lang.starts_with("es_MX")
}
