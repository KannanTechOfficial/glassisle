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
    // What was chosen for all programs, or else the colour of what is marked.
    let accent = [("General", "AccentColor"), ("Colors:Selection", "BackgroundNormal")].iter().find_map(|(g, k)| {
        let c: Vec<u32> = value(&globals, g, k)?.split(',').filter_map(|n| n.trim().parse().ok()).filter(|n| *n < 256).collect();
        (c.len() >= 3).then(|| c[0] << 16 | c[1] << 8 | c[2])
    });
    let slow: Option<f32> = value(&globals, "KDE", "AnimationDurationFactor").and_then(|v| v.parse().ok());
    let time = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_TIME")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let h12 = ["en_US", "en_IN", "en_CA", "en_AU", "en_NZ", "en_PH", "hi_IN", "ta_IN"].iter().any(|l| time.starts_with(l));
    SystemLook { dark: light.is_some_and(|l| l < 128.0), transparency: true, animations: slow.is_none_or(|s| s > 0.0), h24: !h12, language: smooth_core::i18n::detect(&ui_language()), accent: accent.map(|c| (c, c)) }
}
/// The language Plasma shows itself in, such as `ta_IN`.
fn ui_language() -> String {
    let set = std::fs::read_to_string(config_dir().join("plasma-localerc")).unwrap_or_default();
    let of = |k: &str| value(&set, "Translations", k).or_else(|| value(&set, "Formats", k));
    let env = || ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    let all = of("LANGUAGE").or_else(env).or_else(|| of("LANG")).unwrap_or_default();
    all.split([':', '.', '@']).next().unwrap_or_default().to_string()
}
/// The languages there is a keyboard for. Plasma names keyboards by country; most of those are the language, too.
pub fn typed_languages() -> Vec<String> {
    const NAMES: [(&str, &str); 14] = [("us", "en"), ("gb", "en"), ("in", "hi"), ("cn", "zh"), ("jp", "ja"), ("kr", "ko"), ("br", "pt"), ("latam", "es"), ("cz", "cs"), ("dk", "da"), ("gr", "el"), ("ua", "uk"), ("se", "sv"), ("at", "de")];
    let set = std::fs::read_to_string(config_dir().join("kxkbrc")).unwrap_or_default();
    let mut all: Vec<String> = value(&set, "Layout", "LayoutList").unwrap_or_default().split(',').filter(|l| !l.is_empty()).map(|l| NAMES.iter().find(|n| n.0 == l).map_or(l, |n| n.1).to_string()).collect();
    all.push(ui_language());
    all
}
/// The name of the user as it was written down when the account was made, else the one that is typed to sign in.
pub fn user_name() -> String {
    let own = std::env::var("USER").unwrap_or_default();
    let all = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let full = all.lines().find_map(|l| {
        let mut parts = l.split(':');
        (parts.next()? == own).then_some(())?;
        // After it come the room and the telephone.
        parts.nth(3)?.split(',').next().map(|n| n.trim().to_string())
    });
    full.filter(|n| !n.is_empty()).unwrap_or(own)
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
/// The same in the language of the user, if it is there in that: `Name[ta]=`.
pub fn spoken(text: &str, group: &str, key: &str) -> Option<String> {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    spoken_in(text, group, key, &lang)
}
fn spoken_in(text: &str, group: &str, key: &str, lang: &str) -> Option<String> {
    let whole = lang.split(['.', '@']).next().unwrap_or_default();
    let short = whole.split('_').next().unwrap_or_default();
    [whole, short].iter().filter(|l| !l.is_empty()).find_map(|l| value(text, group, &format!("{key}[{l}]"))).or_else(|| value(text, group, key))
}
#[cfg(test)]
mod spoken_tests {
    #[test]
    fn names_in_the_language_of_the_user() {
        let t = "[Desktop Entry]\nName=Files\nName[ta]=கோப்புகள்\nName[pt_BR]=Arquivos\n";
        let of = |l| super::spoken_in(t, "Desktop Entry", "Name", l).unwrap();
        assert_eq!((of("ta_IN.UTF-8").as_str(), of("pt_BR").as_str(), of("pt").as_str(), of("C").as_str(), of("").as_str()), ("கோப்புகள்", "Arquivos", "Files", "Files", "Files"));
    }
}
/// It ends when this program does, however that happens.
pub fn tied(c: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    unsafe {
        c.pre_exec(|| Ok(rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL))?));
    }
}
/// Whether a comma stands before the parts of a whole.
pub fn decimal_comma() -> bool {
    let lang = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_NUMERIC")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let point = ["en", "zh", "ja", "ko", "he", "th", "hi", "ta", "te", "bn", "ml", "kn", "mr", "gu", "pa", "ms", "ga", "mt", "C"];
    !lang.is_empty() && !point.contains(&lang.split(['_', '.']).next().unwrap_or_default()) && !lang.starts_with("es_MX")
}

/// Let somebody click on a colour anywhere on the screen. As it is written: `#7aa2f7`.
pub fn pick_colour() -> Option<String> {
    let args = ["--user", "--json=short", "--timeout=120", "call", "org.kde.KWin", "/ColorPicker", "org.kde.kwin.ColorPicker", "pick"];
    let v: serde_json::Value = serde_json::from_str(&super::run::ask("busctl", &args)?).ok()?;
    // Some versions put it into a structure.
    let d = &v["data"][0];
    let c = d.as_u64().or_else(|| d[0].as_u64())?;
    Some(format!("#{:06x}", c & 0xff_ffff))
}
/// Where programs keep what belongs to the user.
pub fn share_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"))
}
/// Let somebody choose a file of these kinds. Waits for it.
pub fn pick_file(title: &str, kinds: &str) -> Option<String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let said = super::run::ask("kdialog", &["--title", title, "--getopenfilename", &home, kinds])?;
    Some(said.trim_end_matches('\n').to_string()).filter(|p| std::path::Path::new(p).is_file())
}

/// The folder of pictures, in whatever language that is named.
pub fn pictures_dir() -> std::path::PathBuf {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let said = super::run::ask("xdg-user-dir", &["PICTURES"]).map(|t| std::path::PathBuf::from(t.trim()));
    said.filter(|p| p.is_absolute() && *p != home).unwrap_or_else(|| home.join("Pictures"))
}
