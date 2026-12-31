// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETSCREENSAVETIMEOUT, SPI_SETSCREENSAVEACTIVE, SPI_SETSCREENSAVESECURE,
    SPI_SETSCREENSAVETIMEOUT,
};

use super::tools::{Key, parameter, set_parameter};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const DESKTOP: Key = Key(r"Control Panel\Desktop");
const LOGON: Key = Key(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
/// The screen saver that shows nothing.
const BLANK: &str = r"%SystemRoot%\System32\scrnsave.scr";

/// Windows locks after a while with its screen saver.
fn after() -> u32 {
    let there = !DESKTOP.text("SCRNSAVE.EXE").is_empty();
    if there
        && DESKTOP.text("ScreenSaveActive") == "1"
        && DESKTOP.text("ScreenSaverIsSecure") == "1"
    {
        parameter(SPI_GETSCREENSAVETIMEOUT)
    } else {
        0
    }
}

pub fn page() -> Result<Page, String> {
    Ok(Page {
        sections: vec![Section::new(
            "Lock screen",
            vec![
                Row::choice(
                    "after",
                    "Lock after",
                    after().to_string(),
                    [
                        ("60", "1 minute"),
                        ("120", "2 minutes"),
                        ("300", "5 minutes"),
                        ("600", "10 minutes"),
                        ("900", "15 minutes"),
                        ("1800", "30 minutes"),
                        ("3600", "1 hour"),
                        ("0", "Never"),
                    ],
                ),
                Row::switch(
                    "phone",
                    "Lock when the phone goes away",
                    LOGON.is("EnableGoodbye", false),
                )
                .note("One that is connected with Bluetooth"),
                Row::item(
                    "now",
                    "Lock now",
                    "lock",
                    "",
                    false,
                    vec![Button::new("lock", "Lock").main()],
                ),
            ],
        )],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    match what.row {
        "after" => {
            let seconds = what.number()?.max(0.0) as u32;
            if seconds > 0 {
                if DESKTOP.text("SCRNSAVE.EXE").is_empty() {
                    let root =
                        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
                    DESKTOP.set_text("SCRNSAVE.EXE", &BLANK.replace("%SystemRoot%", &root))?;
                }
                set_parameter(SPI_SETSCREENSAVETIMEOUT, seconds)?;
                set_parameter(SPI_SETSCREENSAVEACTIVE, 1)?;
            }
            set_parameter(SPI_SETSCREENSAVESECURE, u32::from(seconds > 0))?;
            DESKTOP.set_text("ScreenSaverIsSecure", if seconds > 0 { "1" } else { "0" })?;
        }
        "phone" => LOGON.set_number("EnableGoodbye", u32::from(what.on()))?,
        "now" => {
            // SAFETY: it takes nothing.
            if unsafe { LockWorkStation() } == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
        }
        _ => return unknown(),
    }
    done()
}
