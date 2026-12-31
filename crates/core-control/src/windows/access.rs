// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Help with seeing, hearing and typing.

use windows_sys::Win32::UI::Accessibility::{FILTERKEYS, MOUSEKEYS, STICKYKEYS, TOGGLEKEYS};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETFILTERKEYS, SPI_GETMOUSEKEYS, SPI_GETMOUSESONAR, SPI_GETSTICKYKEYS, SPI_GETTOGGLEKEYS,
    SPI_SETFILTERKEYS, SPI_SETMOUSEKEYS, SPI_SETMOUSESONAR, SPI_SETSTICKYKEYS, SPI_SETTOGGLEKEYS,
};

use super::tools::{Key, exchange, parameter, powershell, set_parameter_as_pointer};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const FILTER: Key = Key(r"Software\Microsoft\ColorFiltering");
/// The first bit of all four structures: it is on.
const ON: u32 = 1;

/// Reads or writes the flags of one of the helpers; they all begin with their
/// size and the flags.
macro_rules! helper {
    ($of:ident, $get:ident, $set:ident) => {
        |on: Option<bool>| -> Result<bool, String> {
            let size = size_of::<$of>() as u32;
            let mut now = $of {
                cbSize: size,
                ..Default::default()
            };
            // SAFETY: the structure belongs to the parameter and knows its size.
            unsafe { exchange($get, size, &raw mut now, false)? };
            if let Some(on) = on {
                now.dwFlags = if on {
                    now.dwFlags | ON
                } else {
                    now.dwFlags & !ON
                };
                // SAFETY: as above.
                unsafe { exchange($set, size, &raw mut now, true)? };
            }
            Ok(now.dwFlags & ON != 0)
        }
    };
}

type Helper = fn(Option<bool>) -> Result<bool, String>;

fn helpers() -> [(&'static str, &'static str, &'static str, Helper); 4] {
    [
        (
            "sticky",
            "Sticky keys",
            "Shift, Ctrl and Alt stay down until the next key",
            helper!(STICKYKEYS, SPI_GETSTICKYKEYS, SPI_SETSTICKYKEYS),
        ),
        (
            "beep",
            "Sound for Caps Lock",
            "",
            helper!(TOGGLEKEYS, SPI_GETTOGGLEKEYS, SPI_SETTOGGLEKEYS),
        ),
        (
            "filter",
            "Leave out short and repeated keys",
            "For hands that shake",
            helper!(FILTERKEYS, SPI_GETFILTERKEYS, SPI_SETFILTERKEYS),
        ),
        (
            "mouse-keys",
            "Move the pointer with the number keys",
            "",
            helper!(MOUSEKEYS, SPI_GETMOUSEKEYS, SPI_SETMOUSEKEYS),
        ),
    ]
}

/// What Windows has as programs of its own.
const PROGRAMS: [(&str, &str, &str); 3] = [
    ("Magnify", "Magnify the screen", "Windows and + or -"),
    ("Narrator", "Screen reader", "Reads what is on the screen"),
    ("osk", "Keyboard on the screen", ""),
];

pub fn page() -> Result<Page, String> {
    let mut see = vec![
        Row::switch(
            "sonar",
            "Find the pointer with Ctrl",
            parameter(SPI_GETMOUSESONAR) != 0,
        ),
        Row::choice(
            "blind",
            "Colour blindness",
            if FILTER.is("Active", false) {
                FILTER.number("FilterType").unwrap_or(0).to_string()
            } else {
                String::new()
            },
            [
                ("", "Off"),
                ("3", "Green (deuteranopia)"),
                ("4", "Red (protanopia)"),
                ("5", "Blue (tritanopia)"),
                ("0", "Shades of grey"),
                ("1", "Turned around"),
            ],
        )
        .note("Counts from the next sign-in, or at once with Windows + Ctrl + C"),
    ];
    see.extend(PROGRAMS.map(|(id, label, note)| {
        Row::item(
            format!("program:{id}"),
            label,
            "screen",
            note,
            false,
            vec![Button::new("start", "Open"), Button::new("stop", "Close")],
        )
    }));
    let typing = helpers()
        .iter()
        .map(|(id, label, note, of)| {
            Row::switch(*id, *label, of(None).unwrap_or(false)).note(*note)
        })
        .collect();
    Ok(Page {
        sections: vec![
            Section::new("Seeing", see),
            Section::new("Typing and pointing", typing),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    if let Some(program) = what.row.strip_prefix("program:") {
        if !PROGRAMS.iter().any(|p| p.0 == program) {
            return unknown();
        }
        powershell(&match what.action {
            "stop" => format!("Stop-Process -Name {program} -Force"),
            _ => format!("Start-Process {program}.exe"),
        })?;
        return done();
    }
    match what.row {
        "sonar" => set_parameter_as_pointer(SPI_SETMOUSESONAR, u32::from(what.on()))?,
        "blind" => {
            if let Ok(kind) = what.value.parse() {
                FILTER.set_number("FilterType", kind)?;
            }
            FILTER.set_number("Active", u32::from(!what.value.is_empty()))?;
        }
        id => {
            let all = helpers();
            let Some(helper) = all.iter().find(|h| h.0 == id) else {
                return unknown();
            };
            helper.3(Some(what.on()))?;
        }
    }
    done()
}
