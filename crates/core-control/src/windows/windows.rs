// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! How windows snap, move and come to the front.

use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETACTIVEWINDOWTRACKING, SPI_GETACTIVEWNDTRKTIMEOUT, SPI_GETDRAGFULLWINDOWS,
    SPI_GETDROPSHADOW, SPI_GETWINARRANGING, SPI_SETACTIVEWINDOWTRACKING,
    SPI_SETACTIVEWNDTRKTIMEOUT, SPI_SETDRAGFULLWINDOWS, SPI_SETDROPSHADOW, SPI_SETWINARRANGING,
};

use super::tools::{Key, parameter, set_parameter, set_parameter_as_pointer, tell};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const EXPLORER: Key = Key(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");

/// The key, how it is without a choice, and what it says. `true`: on is 0.
const SWITCHES: [(&str, bool, &str, &str, bool); 6] = [
    (
        "SnapAssist",
        true,
        "Offer other windows beside it",
        "After one was moved to a side",
        false,
    ),
    (
        "EnableSnapAssistFlyout",
        true,
        "Layouts at the button to maximise",
        "",
        false,
    ),
    (
        "EnableSnapBar",
        true,
        "Layouts at the top of the screen",
        "When a window is dragged there",
        false,
    ),
    (
        "DisallowShaking",
        false,
        "Shake a title to put the others away",
        "",
        true,
    ),
    (
        "VirtualDesktopTaskbarFilter",
        true,
        "Only windows of this desktop on the taskbar",
        "",
        false,
    ),
    (
        "VirtualDesktopAltTabFilter",
        true,
        "Only windows of this desktop with Alt + Tab",
        "",
        false,
    ),
];

fn is(s: &(&str, bool, &str, &str, bool)) -> bool {
    let usual = if s.4 { !s.1 } else { s.1 };
    match s.0 {
        // 1 is only this desktop, 0 all of them.
        "DisallowShaking" => !EXPLORER.is(s.0, !usual),
        _ => EXPLORER.is(s.0, usual),
    }
}

pub fn page() -> Result<Page, String> {
    let row = |s: &(&str, bool, &str, &str, bool)| Row::switch(s.0, s.2, is(s)).note(s.3);
    let mut snap = vec![Row::switch(
        "arrange",
        "Snap windows to the sides",
        parameter(SPI_GETWINARRANGING) != 0,
    )];
    snap.extend(SWITCHES[..4].iter().map(row));
    Ok(Page {
        sections: vec![
            Section::new("Windows", snap),
            Section::new(
                "To the front",
                vec![
                    Row::switch(
                        "follow",
                        "The window under the pointer takes the keys",
                        parameter(SPI_GETACTIVEWINDOWTRACKING) != 0,
                    ),
                    Row::slider(
                        "wait",
                        "After",
                        f64::from(parameter(SPI_GETACTIVEWNDTRKTIMEOUT).min(1000)),
                        [0.0, 1000.0, 50.0],
                        " ms",
                    ),
                ],
            ),
            Section::new(
                "Effects",
                vec![
                    Row::switch(
                        "drag",
                        "Show the window while it is moved",
                        parameter(SPI_GETDRAGFULLWINDOWS) != 0,
                    ),
                    Row::switch(
                        "shadow",
                        "Shadows under menus",
                        parameter(SPI_GETDROPSHADOW) != 0,
                    ),
                ],
            ),
            Section::new("Desktops", SWITCHES[4..].iter().map(row).collect()),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let on = u32::from(what.on());
    match what.row {
        "arrange" => set_parameter(SPI_SETWINARRANGING, on)?,
        "follow" => set_parameter_as_pointer(SPI_SETACTIVEWINDOWTRACKING, on)?,
        "wait" => set_parameter_as_pointer(
            SPI_SETACTIVEWNDTRKTIMEOUT,
            what.number()?.clamp(0.0, 1000.0) as u32,
        )?,
        "drag" => set_parameter(SPI_SETDRAGFULLWINDOWS, on)?,
        "shadow" => set_parameter_as_pointer(SPI_SETDROPSHADOW, on)?,
        id => {
            let Some(s) = SWITCHES.iter().find(|s| s.0 == id) else {
                return unknown();
            };
            EXPLORER.set_number(s.0, if s.4 { 1 - on } else { on })?;
            tell("TraySettings");
        }
    }
    done()
}
