// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What programs may use. Those from Snap and Flatpak are kept apart from the
//! system and can be stopped; others can do whatever the user can.

use serde_json::Value;

use super::tools::{Bus, Object, ask, has};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const STORE: Object = Object(
    Bus::User,
    "org.freedesktop.impl.portal.PermissionStore",
    "/org/freedesktop/impl/portal/PermissionStore",
    "org.freedesktop.impl.portal.PermissionStore",
);
const BETWEEN: char = '\u{1f}';

/// What a program was asked about once, and what was answered.
const ASKED: [(&str, &str); 7] = [
    ("devices", "Camera and microphone"),
    ("location", "Where you are"),
    ("screencast", "Recording the screen"),
    ("remote-desktop", "Controlling the PC"),
    ("screenshot", "Pictures of the screen"),
    ("background", "Running in the background"),
    ("notifications", "Notifications"),
];
const SNAP: [(&str, &str); 7] = [
    ("camera", "Camera"),
    ("audio-record", "Microphone"),
    ("home", "Files in your folder"),
    ("removable-media", "USB drives"),
    ("network", "Internet"),
    ("location-observe", "Where you are"),
    ("bluez", "Bluetooth"),
];
/// The key in the file, its value, and how it is allowed and forbidden.
const FLATPAK: [(&str, &str, &str, &str, &str); 5] = [
    (
        "shared",
        "network",
        "Internet",
        "--share=network",
        "--unshare=network",
    ),
    (
        "devices",
        "all",
        "Camera and other devices",
        "--device=all",
        "--nodevice=all",
    ),
    (
        "sockets",
        "pulseaudio",
        "Sound and microphone",
        "--socket=pulseaudio",
        "--nosocket=pulseaudio",
    ),
    (
        "filesystems",
        "home",
        "Files in your folder",
        "--filesystem=home",
        "--nofilesystem=home",
    ),
    (
        "filesystems",
        "host",
        "All files",
        "--filesystem=host",
        "--nofilesystem=host",
    ),
];

/// Who records right now, from what PipeWire says.
fn recording(said: &str) -> Vec<(String, &'static str)> {
    let all: Vec<Value> = serde_json::from_str(said).unwrap_or_default();
    let mut found = Vec::new();
    for node in &all {
        let (info, props) = (&node["info"], &node["info"]["props"]);
        let what = match props["media.class"].as_str() {
            Some("Stream/Input/Audio") => "Microphone",
            Some("Stream/Input/Video") => "Camera or screen",
            _ => continue,
        };
        // Some only listen to what is played, to draw it.
        let own = |key: &str| match &props[key] {
            Value::Bool(yes) => *yes,
            other => other.as_str() == Some("true"),
        };
        if info["state"].as_str() != Some("running")
            || own("stream.capture.sink")
            || own("stream.monitor")
        {
            continue;
        }
        let name = ["application.name", "node.name"]
            .iter()
            .find_map(|key| props[*key].as_str())
            .unwrap_or("A program");
        let one = (name.to_owned(), what);
        if !found.contains(&one) {
            found.push(one);
        }
    }
    found
}

/// Whether the answer that was given is a yes.
fn yes(answer: &[String]) -> bool {
    !answer
        .first()
        .is_some_and(|a| a.eq_ignore_ascii_case("no") || a.eq_ignore_ascii_case("none"))
}

struct Answer {
    id: String,
    app: String,
    said: Vec<String>,
}

fn answers(table: &str) -> Vec<Answer> {
    let ids = STORE.call("List", &["s", table]).unwrap_or_default();
    let ids = ids[0].as_array().cloned().unwrap_or_default();
    let mut all = Vec::new();
    for id in ids.iter().filter_map(Value::as_str) {
        let found = STORE.call("Lookup", &["ss", table, id]).unwrap_or_default();
        for (app, said) in found[0].as_object().into_iter().flatten() {
            let said = said.as_array().into_iter().flatten();
            all.push(Answer {
                id: id.to_owned(),
                app: app.clone(),
                said: said.filter_map(|s| s.as_str().map(str::to_owned)).collect(),
            });
        }
    }
    all
}

/// The program, what it wants, and whether it has it.
fn plugs(said: &str) -> Vec<(String, String, bool)> {
    said.lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (_, plug, slot) = (words.next()?, words.next()?, words.next()?);
            let (app, wants) = plug.split_once(':')?;
            (!app.is_empty()).then(|| (app.to_owned(), wants.to_owned(), slot != "-"))
        })
        .filter(|(_, wants, _)| SNAP.iter().any(|s| s.0 == wants))
        .collect()
}
fn snap() -> Vec<(String, String, bool)> {
    if !has("snap") {
        return Vec::new();
    }
    plugs(&ask("snap", &["connections"]).unwrap_or_default())
}

fn flatpak() -> Vec<(String, String)> {
    if !has("flatpak") {
        return Vec::new();
    }
    let said = ask("flatpak", &["list", "--app", "--columns=application,name"]).unwrap_or_default();
    said.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(id, name)| (id.trim().to_owned(), name.trim().to_owned()))
        .collect()
}

/// The last word counts: what the program came with, then what the user said.
fn allowed(files: &[&str], key: &str, wanted: &str) -> bool {
    let mut so = false;
    for line in files.iter().flat_map(|text| text.lines()) {
        let Some((name, values)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        for value in values.split(';') {
            let (no, value) = value
                .strip_prefix('!')
                .map_or((false, value), |rest| (true, rest));
            if value.split(':').next() == Some(wanted) {
                so = !no;
            }
        }
    }
    so
}

fn one_snap(name: &str) -> Vec<Row> {
    snap()
        .iter()
        .filter(|s| s.0 == name)
        .filter_map(|(_, wants, on)| {
            let label = SNAP.iter().find(|s| s.0 == wants)?.1;
            Some(Row::switch(wants, label, *on))
        })
        .collect()
}
fn one_flatpak(id: &str) -> Vec<Row> {
    let came = ask("flatpak", &["info", "--show-permissions", id]).unwrap_or_default();
    let said = ask("flatpak", &["override", "--user", "--show", id]).unwrap_or_default();
    FLATPAK
        .iter()
        .map(|(key, value, label, ..)| {
            let on = allowed(&[&came, &said], key, value);
            Row::switch(format!("{key}:{value}"), *label, on)
        })
        .collect()
}

pub fn page(part: &str) -> Result<Page, String> {
    if let Some((kind, name)) = part.split_once('/') {
        let rows = match kind {
            "snap" => one_snap(name),
            _ => one_flatpak(name),
        };
        let note = "It counts when the program is started the next time";
        return Ok(Page {
            sections: vec![Section::new(name, rows).note(note)],
            live: false,
        });
    }
    let now = recording(&ask("pw-dump", &[]).unwrap_or_default());
    let now = if now.is_empty() {
        vec![Row::info("Nobody records you", "")]
    } else {
        now.into_iter()
            .map(|(name, what)| Row::info(name, what))
            .collect()
    };
    let mut sections = vec![Section::new("Right now", now)];
    for (table, title) in ASKED {
        let rows: Vec<Row> = answers(table)
            .into_iter()
            .map(|a| {
                let on = yes(&a.said);
                let turn = if on {
                    Button::new("block", "Block")
                } else {
                    Button::new("allow", "Allow")
                };
                // A recording belongs to one picture of the screen, so it can only be forgotten.
                let buttons = match table {
                    "screencast" | "remote-desktop" => vec![Button::new("forget", "Forget")],
                    _ => vec![turn, Button::new("forget", "Ask again")],
                };
                let name = if a.app.is_empty() {
                    "Programs of the system"
                } else {
                    &a.app
                };
                let state = if on { "Allowed" } else { "Blocked" };
                let state = match (table, a.id.as_str()) {
                    ("devices", "camera") => format!("Camera · {state}"),
                    ("devices", "microphone") => format!("Microphone · {state}"),
                    _ => state.to_owned(),
                };
                let id = [table, &a.id, &a.app].join(&BETWEEN.to_string());
                Row::item(id, name, "shield", state, on, buttons)
            })
            .collect();
        if !rows.is_empty() {
            sections.push(Section::new(title, rows));
        }
    }
    let mut names: Vec<String> = snap().into_iter().map(|s| s.0).collect();
    names.dedup();
    names.sort();
    names.dedup();
    let mut kept: Vec<Row> = names
        .iter()
        .map(|name| {
            Row::item(format!("snap:{name}"), name, "app", "Snap", false, vec![])
                .opens(format!("permissions/snap/{name}"))
        })
        .collect();
    kept.extend(flatpak().iter().map(|(id, name)| {
        Row::item(
            format!("flatpak:{id}"),
            name,
            "app",
            "Flatpak",
            false,
            vec![],
        )
        .opens(format!("permissions/flatpak/{id}"))
    }));
    if !kept.is_empty() {
        sections.push(Section::new("What each program may use", kept).note(
            "Only programs from Snap and Flatpak can be limited. Others can do whatever you can.",
        ));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(part: &str, what: &Use) -> Done {
    if let Some((kind, name)) = part.split_once('/') {
        if kind == "snap" {
            if !snap().iter().any(|s| s.0 == name && s.1 == what.row) {
                return unknown();
            }
            let verb = if what.on() { "connect" } else { "disconnect" };
            ask("snap", &[verb, &format!("{name}:{}", what.row)])?;
            return done();
        }
        let way = FLATPAK
            .iter()
            .find(|(key, value, ..)| what.row == format!("{key}:{value}"));
        let (Some(way), true) = (way, flatpak().iter().any(|f| f.0 == name)) else {
            return unknown();
        };
        let to = if what.on() { way.3 } else { way.4 };
        ask("flatpak", &["override", "--user", to, name])?;
        return done();
    }
    let mut parts = what.row.splitn(3, BETWEEN);
    let (Some(table), Some(id), Some(app)) = (parts.next(), parts.next(), parts.next()) else {
        return unknown();
    };
    if !ASKED.iter().any(|a| a.0 == table) {
        return unknown();
    }
    let to: &[&str] = match (what.action, table) {
        ("forget", _) => {
            STORE.call("DeletePermission", &["sss", table, id, app])?;
            return done();
        }
        // How exactly, and when it was used last.
        ("allow", "location") => &["2", "EXACT", "0"],
        ("block", "location") => &["2", "NONE", "0"],
        ("allow", _) => &["1", "yes"],
        ("block", _) => &["1", "no"],
        _ => return unknown(),
    };
    let args = [&["sbssas", table, "false", id, app], to].concat();
    STORE.call("SetPermission", &args)?;
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_only_draws_the_music_does_not_record() {
        let node = |class: &str, state: &str, name: &str, sink: bool| serde_json::json!({ "info": { "state": state, "props": { "media.class": class, "application.name": name, "stream.capture.sink": sink } } });
        let all = serde_json::json!([
            node("Stream/Input/Audio", "running", "Call", false),
            node("Stream/Input/Audio", "running", "Bars", true),
            node("Stream/Input/Audio", "idle", "Old", false),
            node("Stream/Input/Video", "running", "Call", false),
            node("Audio/Sink", "running", "Speaker", false),
        ]);
        let found = recording(&all.to_string());
        assert_eq!(
            found,
            [
                ("Call".to_owned(), "Microphone"),
                ("Call".to_owned(), "Camera or screen")
            ]
        );
        assert!(recording("").is_empty());
    }

    #[test]
    fn answers_are_yes_or_no() {
        let said = |text: &str| yes(&[text.to_owned()]);
        assert!(said("yes") && said("EXACT") && !said("no") && !said("NONE"));
    }

    #[test]
    fn plugs_of_snap_are_read() {
        let said = "Interface Plug Slot Notes\ncamera vlc:camera :camera -\nhome vlc:home - -\nx11 vlc:x11 :x11 -\ncontent :gtk - -\n";
        let all = plugs(said);
        assert_eq!(all.len(), 2);
        assert!(all[0].2 && !all[1].2);
    }

    #[test]
    fn what_the_user_said_counts_last() {
        let came = "[Context]\nshared=network;ipc;\nfilesystems=home:ro;\n";
        assert!(allowed(&[came], "shared", "network") && allowed(&[came], "filesystems", "home"));
        assert!(!allowed(&[came, "shared=!network;\n"], "shared", "network"));
        assert!(!allowed(&[came], "devices", "all"));
    }
}
