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
    one().into_iter().chain(others().into_iter().map(|o| Screen { monitor: o.0, level: o.2 })).collect()
}
const LIGHT: &str = "org.kde.ScreenBrightness";
fn about(path: &str, k: &str) -> Option<String> {
    let of = if path.ends_with("ScreenBrightness") { LIGHT.to_string() } else { format!("{LIGHT}.Display") };
    Some(ask("busctl", &["--user", "get-property", LIGHT, path, &of, k])?.trim().to_string())
}
/// Those that are connected by a cable, as far as Plasma can tell them how bright to be: number, path, and how bright.
fn others() -> Vec<(isize, String, f32)> {
    let names = about("/org/kde/ScreenBrightness", "DisplaysDBusNames").unwrap_or_default();
    let all: Vec<String> = names.split('"').skip(1).step_by(2).map(|n| format!("/org/kde/ScreenBrightness/{n}")).collect();
    let one = |(i, p): (usize, String)| {
        if about(&p, "IsInternal")?.ends_with("true") {
            return None;
        }
        let n = |k: &str| about(&p, k)?.split(' ').nth(1)?.parse::<f32>().ok();
        let level = n("Brightness")? / n("MaxBrightness")?.max(1.0);
        Some((i as isize + 1, p, level.clamp(0.0, 1.0)))
    };
    all.into_iter().enumerate().filter_map(one).collect()
}
/// The number of the monitor that Plasma calls so, when only one has that name.
pub fn number_of(model: &str) -> Option<isize> {
    let labels: Vec<_> = others().into_iter().map(|(n, p, _)| (n, about(&p, "Label").unwrap_or_default())).collect();
    named(&labels, model)
}
fn named(labels: &[(isize, String)], model: &str) -> Option<isize> {
    let mut all = labels.iter().filter(|l| !model.is_empty() && l.1.contains(model));
    all.next().filter(|_| all.next().is_none()).map(|l| l.0)
}
#[cfg(test)]
#[test]
fn a_monitor_is_known_by_its_name() {
    let all = [(1, "s \"Acer EK220Q\"".to_string()), (2, "s \"Dell U2720\"".to_string()), (3, "s \"Dell U2720\"".to_string())];
    assert_eq!((named(&all, "EK220Q"), named(&all, "U2720"), named(&all, "")), (Some(1), None, None));
}
/// The same for somebody who moves a slider: only the last wish counts.
pub fn wish_brightness(monitor: isize, level: f32) {
    use std::sync::{mpsc, Mutex, OnceLock};
    static TO: OnceLock<Mutex<mpsc::Sender<(isize, f32)>>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (send, get) = mpsc::channel::<(isize, f32)>();
        std::thread::spawn(move || {
            while let Ok(v) = get.recv() {
                let (m, v) = get.try_iter().last().unwrap_or(v);
                if m == 0 {
                    set_brightness(v);
                } else if let Some((_, p, _)) = others().into_iter().find(|o| o.0 == m) {
                    let most = about(&p, "MaxBrightness").and_then(|t| t.split(' ').nth(1)?.parse::<f32>().ok()).unwrap_or(10000.0);
                    tell("busctl", &["--user", "call", LIGHT, &p, "org.kde.ScreenBrightness.Display", "SetBrightness", "iu", &((most * v.clamp(0.01, 1.0)) as i32).to_string(), "0"]);
                }
            }
        });
        Mutex::new(send)
    });
    let _ = to.lock().unwrap_or_else(|e| e.into_inner()).send((monitor, level));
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

/// Nobody puts the computer to sleep by itself, nor darkens or locks the screen, for as long as this is there. Plasma forgets it when
/// the connection ends, so it cannot outlive the program.
/// Some program asks the computer to stay awake, as a player does while it shows a film.
pub fn kept_awake() -> bool {
    ask("busctl", &["--user", "--timeout=1", "call", "org.freedesktop.PowerManagement", "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit", "HasInhibit"])
        .is_some_and(|a| a.contains("true"))
}
pub struct Awake {
    _held: Vec<zbus::blocking::Connection>,
}
impl Awake {
    pub fn new(why: &str) -> Option<Awake> {
        let ask = |to: &str, path: &str| {
            let c = zbus::blocking::Connection::session().ok()?;
            c.call_method(Some(to), path, Some(to), "Inhibit", &("GlassIsle", why)).ok()?;
            Some(c)
        };
        let held: Vec<_> = [("org.freedesktop.ScreenSaver", "/ScreenSaver"), ("org.freedesktop.PowerManagement.Inhibit", "/org/freedesktop/PowerManagement/Inhibit")].iter().filter_map(|(to, path)| ask(to, path)).collect();
        (!held.is_empty()).then_some(Awake { _held: held })
    }
}
