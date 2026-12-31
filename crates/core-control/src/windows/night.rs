// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The night light. Windows has no way for programs to change it; what is
//! done here is what its own switch writes. A shape that is not known is left
//! alone.

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY};
use winreg::{RegKey, RegValue};

use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const STATE: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
const NEW: &str = "Windows keeps the night light in a way this version does not know";

/// Where the length of the inner part is, and what is in it when it is on.
const LENGTH: usize = 18;
const MARK: usize = 23;
const ON: [u8; 2] = [0x10, 0x00];

fn read() -> Option<Vec<u8>> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(STATE).ok()?;
    Some(key.get_raw_value("Data").ok()?.bytes.to_vec())
}

fn is_on(data: &[u8]) -> Option<bool> {
    // It begins with the letters CB and a version.
    if data.len() < 40 || data[..4] != [0x43, 0x42, 0x01, 0x00] {
        return None;
    }
    match data[LENGTH] {
        0x15 if data[MARK..MARK + 2] == ON => Some(true),
        0x13 if data[MARK..MARK + 2] != ON => Some(false),
        _ => None,
    }
}

/// The same with the other state, and one more on the counter of changes.
fn turned(data: &[u8]) -> Option<Vec<u8>> {
    let on = is_on(data)?;
    let mut new = data.to_vec();
    if on {
        new.drain(MARK..MARK + 2);
        new[LENGTH] = 0x13;
    } else {
        new.splice(MARK..MARK, ON);
        new[LENGTH] = 0x15;
    }
    let place = new[10..15].iter().position(|b| *b != 0xff)?;
    new[10 + place] += 1;
    Some(new)
}

pub fn page() -> Result<Page, String> {
    let Some(on) = read().as_deref().and_then(is_on) else {
        return Err(NEW.to_owned());
    };
    Ok(Page {
        sections: vec![
            Section::new(
                "",
                vec![
                    Row::switch("on", "Night light", on)
                        .note("Warmer colours in the evening are easier on the eyes"),
                ],
            )
            .note("How warm it is, and other colours for every monitor: Utility, Display colours"),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    if what.row != "on" {
        return unknown();
    }
    let data = read().ok_or(NEW)?;
    if is_on(&data) == Some(what.on()) {
        return done();
    }
    let bytes = turned(&data).ok_or(NEW)?;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(STATE, KEY_READ | KEY_WRITE)
        .and_then(|key| {
            key.set_raw_value(
                "Data",
                &RegValue {
                    bytes: bytes.into(),
                    vtype: REG_BINARY,
                },
            )
        })
        .map_err(|error| error.to_string())?;
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_turned_on_and_off_again() {
        let mut off = vec![
            0x43, 0x42, 0x01, 0x00, 0x0a, 0x02, 0x01, 0x00, 0x2a, 0x06, 0xff, 0x05, 0x02, 0x03,
            0x06, 0x2a, 0x2b, 0x0e, 0x13,
        ];
        off.extend([0x43, 0x42, 0x01, 0x00, 0xd0, 0x0a, 0x02, 0xc6, 0x14]);
        off.resize(41, 0);
        assert_eq!(is_on(&off), Some(false));
        let on = turned(&off).unwrap();
        assert_eq!((is_on(&on), on.len(), on[11]), (Some(true), 43, 6));
        let again = turned(&on).unwrap();
        assert_eq!((is_on(&again), again.len()), (Some(false), 41));
        // Something else is never touched.
        assert_eq!(turned(&[0; 60]), None);
        off[LENGTH] = 0x20;
        assert_eq!(turned(&off), None);
    }
}
