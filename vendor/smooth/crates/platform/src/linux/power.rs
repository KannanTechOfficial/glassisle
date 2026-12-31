use super::run::{ask, tell};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    pub saver: bool,
    pub minutes: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Efficiency,
    Balanced,
    Performance,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub id: u128,
    pub name: String,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Pick {
    Refresh,
    Mode(Mode),
    Plan(u128),
}

/// One screen whose brightness can be changed, 0–1.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub monitor: isize,
    pub level: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Refresh,
    Set(isize, f32),
}

fn read(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|t| t.trim().to_string())
}
fn supplies(kind: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<_> = all.filter(|p| read(&p.join("type")).as_deref() == Some(kind)).collect();
    v.sort();
    v
}

pub fn battery() -> Option<Battery> {
    // Those of mice and keyboards are listed as well.
    let b = supplies("Battery").into_iter().find(|p| read(&p.join("scope")).as_deref() != Some("Device"))?;
    let text = |k: &str| read(&b.join(k));
    let number = |k: &str| text(k)?.parse::<f64>().ok();
    let status = text("status").unwrap_or_default();
    let plugged = supplies("Mains").iter().chain(&supplies("USB")).any(|p| read(&p.join("online")).as_deref() == Some("1")) || status == "Charging";
    let (left, rate) = (number("charge_now").or(number("energy_now")), number("current_now").or(number("power_now")));
    let minutes = left.zip(rate).filter(|(_, r)| status == "Discharging" && *r > 10_000.0).map(|(l, r)| (l / r * 60.0) as u32);
    Some(Battery { percent: number("capacity")?.clamp(0.0, 100.0) as u8, charging: status == "Charging", plugged, saver: mode() == Some(Mode::Efficiency), minutes })
}

const PROFILES: [(&str, Mode); 3] = [("power-saver", Mode::Efficiency), ("balanced", Mode::Balanced), ("performance", Mode::Performance)];

/// What is chosen in the battery menu of Plasma.
pub fn mode() -> Option<Mode> {
    let now = ask("busctl", &["get-property", "net.hadess.PowerProfiles", "/net/hadess/PowerProfiles", "net.hadess.PowerProfiles", "ActiveProfile"])?;
    PROFILES.iter().find(|p| now.contains(&format!("\"{}\"", p.0))).map(|p| p.1)
}
pub fn set_mode(m: Mode) -> bool {
    PROFILES.iter().find(|p| p.1 == m).is_some_and(|p| tell("powerprofilesctl", &["set", p.0]))
}

fn panel() -> Option<PathBuf> {
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|e| e.path()).next()
}
/// The brightness of the screen of a laptop.
pub fn screens() -> Vec<Screen> {
    let one = || {
        let p = panel()?;
        let n = |k: &str| read(&p.join(k))?.parse::<f32>().ok();
        Some(Screen { monitor: 0, level: (n("brightness")? / n("max_brightness")?.max(1.0)).clamp(0.0, 1.0) })
    };
    one().into_iter().collect()
}
/// logind lets the one who sits in front of it do that.
pub fn set_brightness(level: f32) -> bool {
    let Some(p) = panel() else { return false };
    let Some(most) = read(&p.join("max_brightness")).and_then(|m| m.parse::<f32>().ok()) else { return false };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Never all dark.
    let to = (most * level.clamp(0.01, 1.0)).round().to_string();
    tell("busctl", &["call", "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", "ssu", "backlight", &name, &to])
}

/// End, pause or lock the session.
pub fn session(verb: &str) {
    match verb {
        "lock" => tell("loginctl", &["lock-session"]),
        "sign out" => tell("busctl", &["--user", "call", "org.kde.LogoutPrompt", "/LogoutPrompt", "org.kde.LogoutPrompt", "promptLogout"]),
        // Plasma asks once more, and gives programs the time to save.
        "restart" => tell("busctl", &["--user", "call", "org.kde.LogoutPrompt", "/LogoutPrompt", "org.kde.LogoutPrompt", "promptReboot"]),
        "shut down" => tell("busctl", &["--user", "call", "org.kde.LogoutPrompt", "/LogoutPrompt", "org.kde.LogoutPrompt", "promptShutDown"]),
        "sleep" => tell("systemctl", &["suspend"]),
        _ => false,
    };
}
