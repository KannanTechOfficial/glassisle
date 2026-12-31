// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_SWAPBUTTON, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETMOUSETRAILS,
    SPI_GETSNAPTODEFBUTTON, SPI_GETWHEELSCROLLLINES, SPI_SETDOUBLECLICKTIME, SPI_SETMOUSE,
    SPI_SETMOUSEBUTTONSWAP, SPI_SETMOUSESPEED, SPI_SETMOUSETRAILS, SPI_SETSNAPTODEFBUTTON,
    SPI_SETWHEELSCROLLLINES,
};

use super::tools::{Key, exchange, parameter, set_parameter, set_parameter_as_pointer};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const PAD: Key = Key(r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad");
/// The switches of a touchpad, and what they say.
const TAPS: [(&str, &str); 4] = [
    ("TapsEnabled", "Tap to click"),
    ("TapAndDrag", "Tap and drag"),
    ("TwoFingerTapEnabled", "Right click with two fingers"),
    ("RightClickZoneEnabled", "Right click at the bottom right"),
];

/// Two limits and whether it gets faster when moved faster.
fn acceleration() -> [i32; 3] {
    let mut now = [0i32; 3];
    // SAFETY: this parameter has three numbers.
    let _ = unsafe { exchange(SPI_GETMOUSE, 0, now.as_mut_ptr(), false) };
    now
}

pub fn page() -> Result<Page, String> {
    let lines = parameter(SPI_GETWHEELSCROLLLINES);
    // SAFETY: neither of them takes memory.
    let (swapped, double) = unsafe { (GetSystemMetrics(SM_SWAPBUTTON) != 0, GetDoubleClickTime()) };
    let mut sections = vec![Section::new(
        "Mouse",
        vec![
            Row::slider(
                "speed",
                "Speed",
                f64::from(parameter(SPI_GETMOUSESPEED)),
                [1.0, 20.0, 1.0],
                "",
            ),
            Row::switch("faster", "Faster when moved faster", acceleration()[2] != 0)
                .note("Off is steadier for games"),
            Row::slider(
                "lines",
                "Lines for one turn of the wheel",
                f64::from(lines.min(20)),
                [1.0, 20.0, 1.0],
                "",
            ),
            Row::switch("left", "Left-handed", swapped).note("Swaps the buttons"),
            Row::slider(
                "double",
                "Time between two clicks",
                f64::from(double),
                [200.0, 900.0, 50.0],
                " ms",
            ),
            Row::switch(
                "snap",
                "Jump to the button of a question",
                parameter(SPI_GETSNAPTODEFBUTTON) != 0,
            ),
            Row::switch(
                "trails",
                "A trail behind the pointer",
                parameter(SPI_GETMOUSETRAILS) > 1,
            ),
        ],
    )];
    // Only there if the PC has such a touchpad.
    if PAD.number("TapsEnabled").is_some() || PAD.number("ScrollDirection").is_some() {
        let mut rows = vec![
            Row::switch(
                "pad:ScrollDirection",
                "Natural scrolling",
                !PAD.is("ScrollDirection", false),
            )
            .note("The page follows your fingers"),
        ];
        rows.extend(
            TAPS.map(|(id, label)| Row::switch(format!("pad:{id}"), label, PAD.is(id, true))),
        );
        sections
            .push(Section::new("Touchpad", rows).note("Some of it counts from the next sign-in"));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let number = || what.number().map(|n| n.max(0.0).round() as u32);
    let on = u32::from(what.on());
    match what.row {
        "speed" => set_parameter_as_pointer(SPI_SETMOUSESPEED, number()?.clamp(1, 20))?,
        "faster" => {
            // What Windows itself writes for on and off.
            let mut wish = if what.on() { [6, 10, 1] } else { [0, 0, 0] };
            // SAFETY: this parameter has three numbers.
            unsafe { exchange(SPI_SETMOUSE, 0, wish.as_mut_ptr(), true)? };
        }
        "lines" => set_parameter(SPI_SETWHEELSCROLLLINES, number()?.clamp(1, 100))?,
        "left" => set_parameter(SPI_SETMOUSEBUTTONSWAP, on)?,
        "double" => set_parameter(SPI_SETDOUBLECLICKTIME, number()?.clamp(200, 900))?,
        "snap" => set_parameter(SPI_SETSNAPTODEFBUTTON, on)?,
        "trails" => set_parameter(SPI_SETMOUSETRAILS, if what.on() { 7 } else { 0 })?,
        row => match row.strip_prefix("pad:") {
            // Down moves the page down only with all bits set.
            Some("ScrollDirection") => {
                PAD.set_number("ScrollDirection", if what.on() { 0 } else { u32::MAX })?
            }
            Some(id) if TAPS.iter().any(|t| t.0 == id) => {
                PAD.set_number(id, if what.on() { u32::MAX } else { 0 })?
            }
            _ => return unknown(),
        },
    }
    done()
}
