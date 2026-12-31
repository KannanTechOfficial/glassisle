//! Taking the place of the panels and the pop-ups of Plasma, and giving it back.
//!
//! Nothing of Plasma is deleted. Its panels are told that they belong to a screen that is not there, so they keep all of their
//! settings and are not shown; its pop-ups are held back by its own "Do not disturb". What was set before is written down.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const LAYOUT: &str = "plasma-org.kde.plasma.desktop-appletsrc";
const NOTIFY: &str = "plasmanotifyrc";
const PLASMA: &str = "plasma-plasmashell.service";
const SERVICE: &str = "glassisle.service";
const BACK: &str = "glassisle-back.service";
/// No computer has that many.
const NOWHERE: &str = "99";
const QUIET: [(&str, &str, &str); 2] = [("DoNotDisturb", "Until", "2199,1,1,0,0,0"), ("Notifications", "CriticalInDndMode", "false")];

/// How it was before.
#[derive(Default, Serialize, Deserialize)]
struct Before {
    /// Which panel was on which screen.
    panels: Vec<(String, String)>,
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

/// The panels, and on which screen each is.
fn panels(layout: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut at: Option<(String, Option<String>, bool)> = None;
    let mut end = |p: Option<(String, Option<String>, bool)>| {
        if let Some((id, Some(screen), true)) = p {
            out.push((id, screen));
        }
    };
    for l in layout.lines().map(str::trim) {
        if l.starts_with('[') {
            end(at.take());
            let id = l.strip_prefix("[Containments][").and_then(|l| l.strip_suffix(']')).filter(|i| i.bytes().all(|b| b.is_ascii_digit()));
            at = id.map(|i| (i.to_string(), None, false));
        } else if let Some(p) = &mut at {
            if let Some(s) = l.strip_prefix("lastScreen=") {
                p.1 = Some(s.to_string());
            }
            p.2 |= l == "plugin=org.kde.panel";
        }
    }
    end(at);
    out
}
fn layout() -> Result<String, String> {
    std::fs::read_to_string(config(LAYOUT)).map_err(|e| format!("the panels of Plasma could not be read: {e}"))
}

/// Set the screens of panels while Plasma does not run: it writes down its own when it ends.
fn place(all: &[(String, String)]) -> Result<(), String> {
    run("systemctl", &["--user", "stop", PLASMA])?;
    let done = all.iter().try_for_each(|(id, screen)| set(LAYOUT, &["Containments", id], "lastScreen", Some(screen)));
    // Whatever happened, there has to be a desktop.
    run("systemctl", &["--user", "start", PLASMA])?;
    done
}

/// The bar takes the place of the panels, now and whenever somebody signs in.
pub fn replace() -> Result<(), String> {
    let text = layout()?;
    let shown: Vec<(String, String)> = panels(&text).into_iter().filter(|p| p.1 != NOWHERE).collect();
    let state = kept().join("before.json");
    if !state.exists() {
        // Whole files too, for whoever wants to look at them.
        for f in [LAYOUT, NOTIFY, "plasmashellrc", "kglobalshortcutsrc"] {
            if let Ok(t) = std::fs::read_to_string(config(f)) {
                write(&kept().join(f), &t)?;
            }
        }
        let quiet = std::fs::read_to_string(config(NOTIFY)).unwrap_or_default();
        let before = Before { panels: shown.clone(), quiet: QUIET.iter().map(|q| smooth_platform::util::value(&quiet, q.0, q.1)).collect() };
        write(&state, &serde_json::to_string_pretty(&before).map_err(|e| e.to_string())?)?;
    }
    // Where it stays when what it was built from is gone.
    let program = home(".local/bin/glassisle");
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    if own != program {
        let new = program.with_extension("new");
        std::fs::create_dir_all(home(".local/bin")).and_then(|()| std::fs::copy(&own, &new)).and_then(|_| std::fs::rename(&new, &program)).map_err(|e| e.to_string())?;
    }
    crate::windows::install(&program)?;
    let p = program.display();
    write(
        &config("systemd/user").join(SERVICE),
        // Programs that are started from the bar belong to nobody else, but must not end with it.
        &format!("[Unit]\nDescription=GlassIsle\nPartOf=graphical-session.target\nAfter=graphical-session.target {PLASMA}\nOnFailure={BACK}\nStartLimitIntervalSec=60\nStartLimitBurst=5\n\n[Service]\nExecStart=\"{p}\" --in-place\nRestart=on-failure\nRestartSec=1\nKillMode=process\n\n[Install]\nWantedBy=graphical-session.target\n"),
    )?;
    write(&config("systemd/user").join(BACK), &format!("[Unit]\nDescription=Give Plasma its panels back\n\n[Service]\nType=oneshot\nExecStart=\"{p}\" --restore-kde\n"))?;
    run("systemctl", &["--user", "daemon-reload"])?;
    for q in QUIET {
        set(NOTIFY, &[q.0], q.1, Some(q.2))?;
    }
    if !shown.is_empty() {
        let away: Vec<_> = shown.into_iter().map(|p| (p.0, NOWHERE.to_string())).collect();
        place(&away)?;
    }
    run("systemctl", &["--user", "enable", SERVICE])?;
    run("systemctl", &["--user", "restart", SERVICE])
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
    for (q, was) in QUIET.iter().zip(&before.quiet) {
        set(NOTIFY, &[q.0], q.1, was.as_deref())?;
    }
    // Only those that are still there.
    let now = panels(&layout()?);
    let back: Vec<_> = before.panels.into_iter().filter(|b| now.iter().any(|n| n.0 == b.0 && n.1 == NOWHERE)).collect();
    if !back.is_empty() {
        place(&back)?;
    }
    std::fs::remove_file(&state).map_err(|e| e.to_string())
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
    fn panels_are_told_from_what_is_in_them() {
        let text = "[Containments][1]\nlastScreen=0\nplugin=org.kde.plasma.folder\n\n[Containments][53]\nlastScreen=0\nplugin=org.kde.panel\n\n[Containments][53][Applets][54]\nlastScreen=7\nplugin=org.kde.panel\n\n[Containments][60]\nlastScreen=-1\nplugin=org.kde.plasma.private.systemtray\n\n[Containments][71]\nplugin=org.kde.panel\nlastScreen=1";
        assert_eq!(panels(text), [("53".to_string(), "0".to_string()), ("71".to_string(), "1".to_string())]);
    }
}
