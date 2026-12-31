// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Which program opens what.

use std::collections::BTreeMap;

use super::tools::{Settings, ask, data_dirs, entry};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

/// What it is for, and the types that belong to it. The first decides who can be chosen.
const KINDS: [(&str, &str, &[&str]); 11] = [
    (
        "browser",
        "Web pages",
        &[
            "x-scheme-handler/https",
            "x-scheme-handler/http",
            "text/html",
        ],
    ),
    ("mail", "E-mail", &["x-scheme-handler/mailto"]),
    ("files", "Folders", &["inode/directory"]),
    (
        "music",
        "Music",
        &[
            "audio/mpeg",
            "audio/flac",
            "audio/ogg",
            "audio/x-wav",
            "audio/mp4",
            "audio/x-vorbis+ogg",
        ],
    ),
    (
        "video",
        "Videos",
        &[
            "video/mp4",
            "video/x-matroska",
            "video/webm",
            "video/x-msvideo",
            "video/quicktime",
        ],
    ),
    (
        "pictures",
        "Pictures",
        &[
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/gif",
            "image/avif",
        ],
    ),
    ("pdf", "PDF", &["application/pdf"]),
    ("text", "Text", &["text/plain", "text/markdown"]),
    (
        "archives",
        "Archives",
        &[
            "application/zip",
            "application/x-7z-compressed",
            "application/x-tar",
            "application/vnd.rar",
        ],
    ),
    ("calendar", "Calendar", &["text/calendar"]),
    ("phone", "Phone numbers", &["x-scheme-handler/tel"]),
];

struct App {
    name: String,
    types: Vec<String>,
    terminal: bool,
}

/// By their file, the first folder counts.
fn apps() -> BTreeMap<String, App> {
    let mut all = BTreeMap::new();
    for file in data_dirs()
        .iter()
        .flat_map(|d| std::fs::read_dir(d.join("applications")))
        .flatten()
        .flatten()
    {
        let id = file.file_name().to_string_lossy().into_owned();
        if !id.ends_with(".desktop") || all.contains_key(&id) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(file.path()) else {
            continue;
        };
        let get = |key: &str| entry(&text, "Desktop Entry", key).unwrap_or_default();
        if get("Hidden") == "true" || get("Type") != "Application" {
            continue;
        }
        let types = get("MimeType")
            .split(';')
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect();
        let terminal = get("Categories")
            .split(';')
            .any(|c| c == "TerminalEmulator");
        all.insert(
            id,
            App {
                name: get("Name"),
                types,
                terminal,
            },
        );
    }
    all
}

pub fn page() -> Result<Page, String> {
    let apps = apps();
    let mut rows = Vec::new();
    for (id, label, types) in KINDS {
        let able: Vec<_> = apps
            .iter()
            .filter(|(_, a)| a.types.iter().any(|t| t == types[0]))
            .map(|(id, a)| (id.clone(), a.name.clone()))
            .collect();
        if able.is_empty() {
            continue;
        }
        let now = ask("xdg-mime", &["query", "default", types[0]]).unwrap_or_default();
        let now = now.trim();
        let mut row = Row::choice(id, label, now, able);
        if let crate::Kind::Choice { options, value } = &mut row.kind {
            if value.is_empty() {
                options.insert(
                    0,
                    crate::Choice {
                        value: String::new(),
                        label: "Choose…".to_owned(),
                    },
                );
            }
            for option in options.iter_mut().filter(|o| o.value == o.label) {
                option.label = apps
                    .get(&option.value)
                    .map_or_else(|| option.value.clone(), |a| a.name.clone());
            }
        }
        rows.push(row);
    }
    let terminals: Vec<_> = apps
        .iter()
        .filter(|(_, a)| a.terminal)
        .map(|(id, a)| (id.clone(), a.name.clone()))
        .collect();
    if !terminals.is_empty() {
        let now =
            Settings("kdeglobals", &["General"]).or("TerminalService", "org.kde.konsole.desktop");
        rows.push(Row::choice("terminal", "Terminal", now, terminals));
    }
    Ok(Page {
        sections: vec![Section::new("Open with", rows)],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    if what.value.is_empty() {
        return done();
    }
    let apps = apps();
    let Some(app) = apps.get(what.value) else {
        return unknown();
    };
    if what.row == "terminal" {
        let general = Settings("kdeglobals", &["General"]);
        general.set("TerminalService", what.value)?;
        let program = what
            .value
            .trim_end_matches(".desktop")
            .rsplit('.')
            .next()
            .unwrap_or_default();
        general.set("TerminalApplication", program)?;
        return done();
    }
    let Some((_, _, types)) = KINDS.iter().find(|k| k.0 == what.row) else {
        return unknown();
    };
    // Only what the program says it can open.
    let able: Vec<&str> = types
        .iter()
        .copied()
        .filter(|t| app.types.iter().any(|own| own == t))
        .collect();
    let mut all = vec!["default", what.value];
    all.extend(able);
    ask("xdg-mime", &all)?;
    done()
}
