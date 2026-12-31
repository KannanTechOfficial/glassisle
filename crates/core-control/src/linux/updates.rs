// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Updates of everything: packages, Snap, Flatpak and the firmware.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::tools::{ask, has, with_input};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section, task};

const PAGE: &str = "updates";
/// Looking takes seconds, so what was found counts for a while.
const FRESH: Duration = Duration::from_secs(600);
const AUTO: &str = "/etc/apt/apt.conf.d/20auto-upgrades";
/// How many are named one by one.
const NAMED: usize = 12;

/// A program with its new version.
type Update = (String, String);

#[derive(Clone, Default)]
struct Found {
    packages: Vec<Update>,
    snaps: Vec<Update>,
    flatpaks: Vec<Update>,
    firmware: Vec<Update>,
}
static FOUND: Mutex<Option<(Instant, Found)>> = Mutex::new(None);

fn forget() {
    *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// `Inst name [1.0] (1.1 Ubuntu:27.04 [amd64])`
fn packages(said: &str) -> Vec<Update> {
    said.lines()
        .filter_map(|line| {
            let line = line.strip_prefix("Inst ")?;
            let (name, rest) = line.split_once(' ')?;
            let new = rest.split_once('(')?.1.split(' ').next()?;
            Some((name.to_owned(), new.to_owned()))
        })
        .collect()
}
/// A table; the first line has the names of the columns.
fn snaps(said: &str) -> Vec<Update> {
    if !said.starts_with("Name") {
        return Vec::new();
    }
    said.lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?.to_owned(), words.next()?.to_owned()))
        })
        .collect()
}
fn flatpaks(said: &str) -> Vec<Update> {
    said.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, new) = line.split_once('\t').unwrap_or((line, ""));
            (name.trim().to_owned(), new.trim().to_owned())
        })
        .collect()
}
fn firmware(said: &str) -> Vec<Update> {
    let all: Value = serde_json::from_str(said).unwrap_or_default();
    all["Devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|device| {
            let new = device["Releases"][0]["Version"].as_str()?;
            Some((device["Name"].as_str()?.to_owned(), new.to_owned()))
        })
        .collect()
}

fn found() -> Found {
    if let Some((at, found)) = FOUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        && at.elapsed() < FRESH
    {
        return found.clone();
    }
    let look = |program: &str, args: &[&str], read: fn(&str) -> Vec<Update>| {
        if has(program) {
            read(&ask(program, args).unwrap_or_default())
        } else {
            Vec::new()
        }
    };
    // At the same time: some of them ask the internet.
    let found = std::thread::scope(|all| {
        let a = all.spawn(|| look("apt-get", &["-s", "upgrade", "--with-new-pkgs"], packages));
        let b = all.spawn(|| look("snap", &["refresh", "--list"], snaps));
        let c = all.spawn(|| {
            let args = ["remote-ls", "--updates", "--columns=name,version"];
            look("flatpak", &args, flatpaks)
        });
        let d = all.spawn(|| look("fwupdmgr", &["get-updates", "--json"], firmware));
        Found {
            packages: a.join().unwrap_or_default(),
            snaps: b.join().unwrap_or_default(),
            flatpaks: c.join().unwrap_or_default(),
            firmware: d.join().unwrap_or_default(),
        }
    });
    *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), found.clone()));
    found
}

fn log(name: &str) -> PathBuf {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    folder.join(format!("glassisle-{name}.log"))
}

/// For as long as it takes, and also if this program ends meanwhile: an update
/// that is stopped halfway can leave a system that does not start.
pub fn run_on(page: &'static str, name: &str, args: &[&str], good: &'static str) -> Done {
    let log = log(page);
    let file = std::fs::File::create(&log).map_err(|error| error.to_string())?;
    let errors = file.try_clone().map_err(|error| error.to_string())?;
    let mut command = Command::new("setsid");
    command
        .arg("--wait")
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(errors);
    let read = log.clone();
    task::start(page, name, Some(log), move || {
        let end = command.status().map_err(|error| error.to_string())?;
        forget();
        if end.success() {
            return Ok(good.to_owned());
        }
        if matches!(end.code(), Some(126 | 127)) {
            return Err("That needs your password".to_owned());
        }
        let said = std::fs::read(&read).unwrap_or_default();
        let said = String::from_utf8_lossy(&said).into_owned();
        Err(task::last_line(&said).to_owned())
    })?;
    done()
}

fn list(id: &str, title: &str, all: &[Update], button: Button) -> Section {
    if all.is_empty() {
        return Section::new(title, vec![Row::info("Everything is up to date", "")]);
    }
    let count = match all.len() {
        1 => "1 update".to_owned(),
        n => format!("{n} updates"),
    };
    let mut rows = vec![Row::item(id, count, "update", "", true, vec![button])];
    rows.extend(
        all.iter()
            .take(NAMED)
            .map(|(name, new)| Row::info(name, new)),
    );
    if all.len() > NAMED {
        rows.push(Row::info(format!("and {} more", all.len() - NAMED), ""));
    }
    Section::new(title, rows)
}

fn automatic() -> bool {
    let said = std::fs::read_to_string(AUTO).unwrap_or_default();
    said.lines().any(|l| {
        l.trim()
            .starts_with("APT::Periodic::Unattended-Upgrade \"1\"")
    })
}

pub fn page() -> Result<Page, String> {
    let mut sections: Vec<Section> = task::section(PAGE).into_iter().collect();
    let live = task::runs(PAGE);
    if live {
        // What is there changes under it.
        return Ok(Page { sections, live });
    }
    let found = found();
    let mut first = Vec::new();
    if std::path::Path::new("/run/reboot-required").exists() {
        first.push(Row::info("Restart the PC", "").note("An update waits for it"));
    }
    first.push(Row::item(
        "look",
        "Look for updates",
        "search",
        "Asks the servers again",
        false,
        vec![Button::new("look", "Look").main()],
    ));
    if has("unattended-upgrade") {
        first.push(
            Row::switch("auto", "Install security updates by itself", automatic())
                .note("Once a day, in the background"),
        );
    }
    sections.push(Section::new("", first));
    let install = || Button::new("install", "Install all").main();
    if has("apt-get") {
        sections.push(list(
            "packages",
            "System and programs",
            &found.packages,
            install(),
        ));
    }
    if has("snap") {
        sections.push(list("snaps", "Snap", &found.snaps, install()));
    }
    if has("flatpak") {
        sections.push(list("flatpaks", "Flatpak", &found.flatpaks, install()));
    }
    if has("fwupdmgr") {
        let button = Button::new("install", "Install").sure(
            "Install new firmware? Keep the charger plugged in, and do not switch the PC off while it restarts.",
        );
        sections.push(list("firmware", "Firmware", &found.firmware, button));
    }
    Ok(Page { sections, live })
}

pub fn act(what: &Use) -> Done {
    const APT: [&str; 7] = [
        "pkexec",
        "env",
        "DEBIAN_FRONTEND=noninteractive",
        "LC_ALL=C.UTF-8",
        "apt-get",
        "-y",
        // A settings file that somebody has changed stays as it is.
        "-oDpkg::Options::=--force-confold",
    ];
    match what.row {
        "look" => {
            forget();
            if has("apt-get") {
                let args = ["pkexec", "apt-get", "update"];
                return run_on(
                    PAGE,
                    "Looking for updates",
                    &args,
                    "This is what is there now",
                );
            }
            done()
        }
        "auto" => {
            let to = if what.on() { "1" } else { "0" };
            let text = format!(
                "APT::Periodic::Update-Package-Lists \"{to}\";\nAPT::Periodic::Unattended-Upgrade \"{to}\";\n"
            );
            with_input("pkexec", &["tee", AUTO], Some(text.trim_end()))?;
            done()
        }
        "packages" => {
            let args = [&APT[..], &["upgrade", "--with-new-pkgs"]].concat();
            run_on(PAGE, "Installing updates", &args, "Everything is installed")
        }
        "snaps" => {
            let args = ["snap", "refresh"];
            run_on(
                PAGE,
                "Updating Snap programs",
                &args,
                "Everything is installed",
            )
        }
        "flatpaks" => {
            let args = ["flatpak", "update", "-y", "--noninteractive"];
            run_on(
                PAGE,
                "Updating Flatpak programs",
                &args,
                "Everything is installed",
            )
        }
        "firmware" => {
            let args = ["fwupdmgr", "update", "-y", "--no-reboot-check"];
            let good = "Restart the PC to finish it";
            run_on(PAGE, "Installing firmware", &args, good)
        }
        _ => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_is_understood() {
        let one = |name: &str, new: &str| vec![(name.to_owned(), new.to_owned())];
        let apt =
            "Reading…\nInst curl [8.1] (8.2 Ubuntu:27.04/x [amd64])\nConf curl (8.2 Ubuntu)\n";
        assert_eq!(packages(apt), one("curl", "8.2"));
        assert_eq!(packages("Inst new (1.0 Ubuntu [amd64])"), one("new", "1.0"));
        assert_eq!(snaps("Name Version Rev\nvlc  4.0  46\n"), one("vlc", "4.0"));
        assert!(snaps("All snaps up to date.\n").is_empty());
        assert_eq!(flatpaks("Krita\t5.3\n\n"), one("Krita", "5.3"));
        let fw = r#"{"Devices":[{"Name":"BIOS","Releases":[{"Version":"1.9"}]},{"Name":"Odd"}]}"#;
        assert_eq!(firmware(fw), one("BIOS", "1.9"));
        assert!(firmware("").is_empty());
    }
}
