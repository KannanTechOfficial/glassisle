// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What programs may use, as Windows keeps it for each of them.

use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
/// Programs that did not come from the Store share one answer.
const DESKTOP: &str = "NonPackaged";
const KINDS: [(&str, &str); 7] = [
    ("webcam", "Camera"),
    ("microphone", "Microphone"),
    ("location", "Where you are"),
    ("graphicsCaptureProgrammatic", "Recording the screen"),
    ("broadFileSystemAccess", "All files"),
    ("contacts", "Contacts"),
    ("appointments", "Calendar"),
];

fn open(path: &str) -> Option<RegKey> {
    let store = RegKey::predef(HKEY_CURRENT_USER).open_subkey(STORE).ok()?;
    store.open_subkey(path).ok()
}
fn allowed(path: &str) -> Option<bool> {
    let value: String = open(path)?.get_value("Value").ok()?;
    Some(value == "Allow")
}
fn below(path: &str) -> Vec<String> {
    open(path).map_or_else(Vec::new, |key| key.enum_keys().flatten().collect())
}

/// `Microsoft.WindowsCamera_8wekyb3d8bbwe` or `C:#Program Files#Call#call.exe`.
fn name(id: &str) -> &str {
    if let Some((_, end)) = id.rsplit_once('#') {
        return end;
    }
    id.split('_').next().unwrap_or(id)
}

/// It began and has not ended.
fn uses_it(path: &str) -> bool {
    let time = |key: &RegKey, name: &str| key.get_value::<u64, _>(name).ok();
    open(path).is_some_and(|key| {
        time(&key, "LastUsedTimeStart").is_some_and(|t| t > 0)
            && time(&key, "LastUsedTimeStop") == Some(0)
    })
}

/// Each program that was ever asked about it, with its place in the store.
fn programs(kind: &str) -> Vec<(String, String)> {
    let desktop = format!(r"{kind}\{DESKTOP}");
    let own = below(kind)
        .into_iter()
        .filter(|id| id != DESKTOP)
        .map(|id| (format!(r"{kind}\{id}"), name(&id).to_owned()));
    own.chain(
        below(&desktop)
            .into_iter()
            .map(|id| (format!(r"{desktop}\{id}"), name(&id).to_owned())),
    )
    .collect()
}

pub fn page(part: &str) -> Result<Page, String> {
    if let Some((_, title)) = KINDS.iter().find(|k| k.0 == part) {
        let mut rows = vec![
            Row::switch("all", *title, allowed(part).unwrap_or(true))
                .note("Off: no program may use it"),
            Row::switch(
                DESKTOP,
                "Desktop programs",
                allowed(&format!(r"{part}\{DESKTOP}")).unwrap_or(true),
            )
            .note("Those that are not from the Store, all together"),
        ];
        rows.extend(
            below(part)
                .iter()
                .filter(|id| *id != DESKTOP)
                .filter_map(|id| {
                    Some(Row::switch(
                        id,
                        name(id),
                        allowed(&format!(r"{part}\{id}"))?,
                    ))
                }),
        );
        return Ok(Page {
            sections: vec![Section::new("", rows)],
            live: false,
        });
    }
    let mut now = Vec::new();
    for (kind, title) in &KINDS[..3] {
        for (path, name) in programs(kind) {
            if uses_it(&path) {
                now.push(Row::info(name, *title));
            }
        }
    }
    if now.is_empty() {
        now.push(Row::info("Nobody records you", ""));
    }
    let rows = KINDS
        .iter()
        .map(|(kind, title)| {
            let on = allowed(kind).unwrap_or(true);
            let state = if on { "Allowed" } else { "Blocked for all" };
            Row::item(*kind, *title, "shield", state, on, vec![])
                .opens(format!("permissions/{kind}"))
        })
        .collect();
    Ok(Page {
        sections: vec![
            Section::new("Right now", now),
            Section::new("What programs may use", rows),
        ],
        live: false,
    })
}

pub fn act(part: &str, what: &Use) -> Done {
    if !KINDS.iter().any(|k| k.0 == part) {
        return unknown();
    }
    let path = match what.row {
        "all" => format!(r"{STORE}\{part}"),
        id if id == DESKTOP || below(part).iter().any(|own| own == id) => {
            format!(r"{STORE}\{part}\{id}")
        }
        _ => return unknown(),
    };
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(path)
        .map_err(|error| error.to_string())?;
    let to = if what.on() { "Allow" } else { "Deny" };
    key.set_value("Value", &to)
        .map_err(|error| error.to_string())?;
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_a_name_one_can_read() {
        assert_eq!(
            name("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            "Microsoft.WindowsCamera"
        );
        assert_eq!(name("C:#Program Files#Call#call.exe"), "call.exe");
    }
}
