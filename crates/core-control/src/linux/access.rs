// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Help with seeing, hearing and typing.

use super::tools::{Settings, tell_kwin};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const KWIN: Settings = Settings("kwinrc", &["Plugins"]);
const BLIND: Settings = Settings("kwinrc", &["Effect-colorblindnesscorrection"]);
const KEYS: Settings = Settings("kaccessrc", &["Keyboard"]);
const MOUSE: Settings = Settings("kaccessrc", &["Mouse"]);
const READER: Settings = Settings("kaccessrc", &["ScreenReader"]);

/// The row, its file, the key, how it is without a choice, and what it says.
const SWITCHES: [(&str, Settings, &str, bool, &str, &str); 9] = [
    (
        "zoom",
        KWIN,
        "zoomEnabled",
        true,
        "Magnify the screen",
        "Meta and + or -",
    ),
    (
        "magnifier",
        KWIN,
        "magnifierEnabled",
        false,
        "Magnifying glass",
        "Around the pointer, with Meta and + or -",
    ),
    (
        "invert",
        KWIN,
        "invertEnabled",
        false,
        "Turn colours around",
        "With Meta + Ctrl + I",
    ),
    (
        "shake",
        KWIN,
        "shakecursorEnabled",
        true,
        "Shake to find the pointer",
        "It grows when you shake the mouse",
    ),
    (
        "click",
        KWIN,
        "mouseclickEnabled",
        false,
        "Show clicks",
        "With Meta + *",
    ),
    (
        "reader",
        READER,
        "Enabled",
        false,
        "Screen reader",
        "Orca reads what is on the screen",
    ),
    (
        "sticky",
        KEYS,
        "StickyKeys",
        false,
        "Sticky keys",
        "Shift, Ctrl and Alt stay down until the next key",
    ),
    (
        "beep",
        KEYS,
        "ToggleKeysBeep",
        false,
        "Sound for Caps Lock",
        "",
    ),
    (
        "mouse-keys",
        MOUSE,
        "MouseKeys",
        false,
        "Move the pointer with the number keys",
        "",
    ),
];

pub fn page() -> Result<Page, String> {
    let row = |s: &(&str, Settings, &str, bool, &str, &str)| {
        Row::switch(s.0, s.4, s.1.is(s.2, s.3)).note(s.5)
    };
    let mut see: Vec<Row> = SWITCHES[..6].iter().map(row).collect();
    let help = if KWIN.is("colorblindnesscorrectionEnabled", false) {
        BLIND.or("Mode", "0")
    } else {
        String::new()
    };
    see.push(Row::choice(
        "blind",
        "Colour blindness",
        help,
        [
            ("", "Off"),
            ("0", "Red (protanopia)"),
            ("1", "Green (deuteranopia)"),
            ("2", "Blue (tritanopia)"),
            ("3", "Shades of grey"),
        ],
    ));
    Ok(Page {
        sections: vec![
            Section::new("Seeing", see),
            Section::new(
                "Typing and pointing",
                SWITCHES[6..].iter().map(row).collect(),
            ),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    if what.row == "blind" {
        if !what.value.is_empty() {
            BLIND.set("Mode", what.value)?;
        }
        KWIN.set(
            "colorblindnesscorrectionEnabled",
            if what.value.is_empty() {
                "false"
            } else {
                "true"
            },
        )?;
    } else {
        let Some(s) = SWITCHES.iter().find(|s| s.0 == what.row) else {
            return unknown();
        };
        s.1.set(s.2, what.value)?;
        // Both of them answer to the same keys.
        if what.on()
            && let Some(other) = [("zoom", "magnifierEnabled"), ("magnifier", "zoomEnabled")]
                .iter()
                .find(|o| o.0 == what.row)
        {
            KWIN.set(other.1, "false")?;
        }
    }
    tell_kwin();
    done()
}
