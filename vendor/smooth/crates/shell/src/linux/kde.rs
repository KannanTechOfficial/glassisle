//! Taking the place of the panels and the pop-ups of Plasma, and giving it back.
//!
//! Its panels are taken out of its layout, word for word, and kept beside a copy of the whole file. With them go its pop-ups, its
//! tray and its clipboard list, which are parts of them; `smooth_platform::serve` does that for programs instead.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LAYOUT: &str = "plasma-org.kde.plasma.desktop-appletsrc";
/// What was taken out of it.
const PANELS: &str = "panels";
const NOTIFY: &str = "plasmanotifyrc";
const PLASMA: &str = "plasma-plasmashell.service";
const SERVICE: &str = "glassisle.service";
const BACK: &str = "glassisle-back.service";
const QUIET: [(&str, &str, &str); 2] = [("DoNotDisturb", "Until", "2199,1,1,0,0,0"), ("Notifications", "CriticalInDndMode", "false")];

/// How it was before.
#[derive(Default, Serialize, Deserialize)]
struct Before {
    /// What was set in `QUIET`, if anything was.
    quiet: Vec<Option<String>>,
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let s = Command::new(program).args(args).stdout(Stdio::null()).status().map_err(|e| format!("{program}: {e}"))?;
    if s.success() {
        Ok(())
    } else {
        Err(format!("{program} {} did not work", args.join(" ")))
    }
}
fn config(file: &str) -> PathBuf {
    smooth_platform::util::config_dir().join(file)
}
fn kept() -> PathBuf {
    smooth_platform::util::data_dir().join("kde-before")
}
fn home(rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest)
}
fn write(f: &Path, text: &str) -> Result<(), String> {
    let dir = f.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).and_then(|()| std::fs::write(f, text)).map_err(|e| format!("{}: {e}", f.display()))
}
fn set(file: &str, groups: &[&str], key: &str, value: Option<&str>) -> Result<(), String> {
    let mut args = vec!["--file", file];
    groups.iter().for_each(|g| args.extend(["--group", g]));
    args.extend(["--key", key]);
    match value {
        // Whoever has it open hears of it.
        Some(v) => args.extend(["--notify", "--", v]),
        None => args.extend(["--notify", "--delete"]),
    }
    run("kwriteconfig6", &args)
}

/// The layout without its panels, and everything that belongs to them.
fn parted(layout: &str) -> (String, String) {
    let number = |l: &str| Some(l.strip_prefix("[Containments][")?.split_once(']')?.0.to_string());
    let (mut ids, mut at) = (vec![], None);
    for l in layout.lines().map(str::trim) {
        if l.starts_with('[') {
            at = number(l).filter(|n| l == format!("[Containments][{n}]"));
        } else if let Some(n) = at.as_ref().filter(|_| l == "plugin=org.kde.panel") {
            ids.push(n.clone());
        }
    }
    let (mut rest, mut panels, mut inside) = (String::new(), String::new(), false);
    for l in layout.lines() {
        if l.starts_with('[') {
            inside = number(l).is_some_and(|n| ids.contains(&n));
        }
        let to = if inside { &mut panels } else { &mut rest };
        to.push_str(l);
        to.push('\n');
    }
    (rest, panels)
}
fn layout() -> Result<String, String> {
    std::fs::read_to_string(config(LAYOUT)).map_err(|e| format!("the panels of Plasma could not be read: {e}"))
}
/// Change the layout while Plasma does not run: it writes down its own when it ends.
fn change(how: impl FnOnce(String) -> Result<String, String>) -> Result<(), String> {
    run("systemctl", &["--user", "stop", PLASMA])?;
    let done = layout().and_then(how).and_then(|t| smooth_core::store::write_atomic(&config(LAYOUT), t.as_bytes()).map_err(|e| e.to_string()));
    // Whatever happened, there has to be a desktop.
    run("systemctl", &["--user", "start", PLASMA])?;
    done
}
/// How many panels Plasma shows, once it answers.
fn shown() -> Option<u32> {
    (0..40).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let args = ["--user", "--timeout=3", "call", "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", "s", "print(panels().length)"];
        let o = Command::new("busctl").args(args).stderr(Stdio::null()).output().ok().filter(|o| o.status.success())?;
        String::from_utf8_lossy(&o.stdout).trim().strip_prefix("s \"")?.strip_suffix('"')?.parse().ok()
    })
}
fn panels_back() -> Result<(), String> {
    let away = kept().join(PANELS);
    let Ok(old) = std::fs::read_to_string(&away) else { return Ok(()) };
    change(|now| {
        // Those somebody has made meanwhile stay, but not in the place of the old ones.
        let first = |t: &str| t.lines().find(|l| l.starts_with('[')).map(str::to_string);
        if first(&old).is_some_and(|f| now.lines().any(|l| l == f)) {
            return Err(format!("the panels are there already; the old ones stay in {}", away.display()));
        }
        Ok(format!("{}\n\n{old}", now.trim_end()))
    })?;
    std::fs::remove_file(&away).map_err(|e| e.to_string())
}

/// The bar takes the place of the panels, now and whenever somebody signs in.
pub fn replace() -> Result<(), String> {
    let (_, panels) = parted(&layout()?);
    let state = kept().join("before.json");
    if !state.exists() {
        // Whole files too, for whoever wants to look at them.
        for f in [LAYOUT, NOTIFY, "plasmashellrc", "kglobalshortcutsrc"] {
            if let Ok(t) = std::fs::read_to_string(config(f)) {
                write(&kept().join(f), &t)?;
            }
        }
        let quiet = std::fs::read_to_string(config(NOTIFY)).unwrap_or_default();
        let before = Before { quiet: QUIET.iter().map(|q| smooth_platform::util::value(&quiet, q.0, q.1)).collect() };
        write(&state, &serde_json::to_string_pretty(&before).map_err(|e| e.to_string())?)?;
    }
    // Where it stays when what it was built from is gone.
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    // From a package it is there for good, and a copy would never get its new versions.
    let packed = own.starts_with("/usr/bin");
    let program = if packed { own.clone() } else { home(".local/bin/glassisle") };
    if own != program {
        let new = program.with_extension("new");
        std::fs::create_dir_all(home(".local/bin")).and_then(|()| std::fs::copy(&own, &new)).and_then(|_| std::fs::rename(&new, &program)).map_err(|e| e.to_string())?;
    }
    if !packed {
        crate::windows::install(&program)?;
    }
    let p = program.display();
    write(
        &config("systemd/user").join(SERVICE),
        // `direct`: Plasma only gets its panels back when starting it again does not help.
        // Programs that are started from the bar belong to nobody else, but must not end with it.
        &format!("[Unit]\nDescription=GlassIsle\nPartOf=graphical-session.target\nAfter=graphical-session.target {PLASMA}\nOnFailure={BACK}\nStartLimitIntervalSec=60\nStartLimitBurst=5\n\n[Service]\nExecStart=\"{p}\" --in-place\nRestart=on-failure\nRestartMode=direct\nRestartSec=1\nKillMode=process\n\n[Install]\nWantedBy=graphical-session.target\n"),
    )?;
    write(&config("systemd/user").join(BACK), &format!("[Unit]\nDescription=Give Plasma its panels back\n\n[Service]\nType=oneshot\nExecStart=\"{p}\" --restore-kde\n"))?;
    run("systemctl", &["--user", "daemon-reload"])?;
    for q in QUIET {
        set(NOTIFY, &[q.0], q.1, Some(q.2))?;
    }
    run("systemctl", &["--user", "enable", SERVICE])?;
    if !panels.is_empty() {
        write(&kept().join(PANELS), &panels)?;
        change(|now| Ok(parted(&now).0))?;
    }
    run("systemctl", &["--user", "restart", SERVICE])?;
    match shown() {
        Some(0) => Ok(()),
        Some(n) => Err(format!("Plasma still shows {n} of its panels")),
        None => Err("Plasma does not say whether its panels are gone".into()),
    }
}

/// Everything as it was before `replace`.
pub fn restore() -> Result<(), String> {
    if std::os::unix::net::UnixStream::connect(socket()).is_err() {
        // The session is over, and that is why the bar has ended. It is to be there again in the next one.
        return Ok(());
    }
    let state = kept().join("before.json");
    let before: Before = std::fs::read_to_string(&state).ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("nothing is known of how it was before")?;
    let _ = run("systemctl", &["--user", "disable", "--now", SERVICE]);
    // First of all somebody needs a panel; whatever else does not work can be told afterwards.
    panels_back()?;
    for (q, was) in QUIET.iter().zip(&before.quiet) {
        set(NOTIFY, &[q.0], q.1, was.as_deref())?;
    }
    icons(false);
    smooth_platform::keys::give_back();
    std::fs::remove_file(&state).map_err(|e| e.to_string())
}
/// The icons on the desktop of Plasma. They are not moved: its folder view only shows those with a name that no file has. What it
/// showed before is written down next to that, and comes back.
const ICONS: &str = "desktops().forEach(function(d){if(d.type!='org.kde.plasma.folder')return;d.currentConfigGroup=['General'];\
var was=String(d.readConfig('glassisleMode',''));if(HIDE){if(was!='')return;\
d.writeConfig('glassisleMode',d.readConfig('filterMode','0'));d.writeConfig('glassislePattern',d.readConfig('filterPattern','*'));\
d.writeConfig('filterMode',1);d.writeConfig('filterPattern','.glassisle-shows-none');}else{if(was=='')return;\
d.writeConfig('filterMode',parseInt(was));d.writeConfig('filterPattern',d.readConfig('glassislePattern','*'));\
d.writeConfig('glassisleMode','');d.writeConfig('glassislePattern','');}d.reloadConfig();});";
/// Waits for Plasma.
pub fn icons(hide: bool) -> bool {
    if !hide && !layout().is_ok_and(|t| t.lines().any(|l| l.strip_prefix("glassisleMode=").is_some_and(|v| !v.is_empty()))) {
        return true;
    }
    let script = ICONS.replace("HIDE", if hide { "true" } else { "false" });
    let args = ["--user", "--timeout=5", "call", "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", "s", &script];
    Command::new("busctl").args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}
/// Whether the bar is there after signing in.
pub fn autostart() -> bool {
    run("systemctl", &["--user", "--quiet", "is-enabled", SERVICE]).is_ok()
}
pub fn set_autostart(on: bool) -> Result<(), String> {
    run("systemctl", &["--user", "--quiet", if on { "enable" } else { "disable" }, SERVICE])
}
/// The same from within the service itself, which ends by that.
pub fn leave() {
    let _ = run("systemctl", &["--user", "start", "--no-block", BACK]);
}
fn socket() -> PathBuf {
    let name = PathBuf::from(std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into()));
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panels_are_told_from_the_rest() {
        let desk = "[Containments][1]\nplugin=org.kde.plasma.folder\n\n";
        let panel = "[Containments][53]\nlastScreen=0\nplugin=org.kde.panel\n\n[Containments][53][Applets][57]\nplugin=org.kde.plasma.systemtray\n\n[Containments][53][Applets][57][Applets][58]\nplugin=x\n\n";
        let last = "[Containments][5]\nplugin=org.kde.image\n\n[ScreenMapping]\nscreenMapping=[Containments][53]\n";
        let (rest, panels) = parted(&format!("{desk}{panel}{last}"));
        assert_eq!((rest.as_str(), panels.as_str()), (format!("{desk}{last}").as_str(), panel));
        assert_eq!(parted(&rest), (rest.clone(), String::new()));
    }
}
