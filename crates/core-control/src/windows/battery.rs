// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The battery, and what the PC does when nobody uses it.

use std::ptr::null_mut;

use windows_sys::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
    PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex, SYSTEM_POWER_STATUS,
};
use windows_sys::core::GUID;

use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const BUTTONS: GUID = GUID::from_u128(0x4f971e89_eebd_4455_a8de_9e59040e7347);
const BATTERY: GUID = GUID::from_u128(0xe73a048d_bf27_4f12_9731_8b2076e8891f);

/// The row, its group and its number in Windows, and what can be chosen.
const TIMES: [(&str, &str, GUID, GUID); 3] = [
    (
        "off",
        "Screen off after",
        VIDEO,
        GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e),
    ),
    (
        "sleep",
        "Sleep after",
        SLEEP,
        GUID::from_u128(0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da),
    ),
    (
        "hibernate",
        "Hibernate after",
        SLEEP,
        GUID::from_u128(0x9d7815a6_7ee4_497e_8888_515a05f02364),
    ),
];
const DEEDS: [(&str, &str, GUID, GUID); 3] = [
    (
        "lid",
        "Closing the lid",
        BUTTONS,
        GUID::from_u128(0x5ca83367_6e45_459f_a27b_476b1d01c936),
    ),
    (
        "button",
        "Power button",
        BUTTONS,
        GUID::from_u128(0x7648efa3_dd9c_4e3e_b566_50f929386280),
    ),
    (
        "sleep-button",
        "Sleep button",
        BUTTONS,
        GUID::from_u128(0x96996bc0_ad50_47ec_923b_6f41874dd9eb),
    ),
];
const LEVELS: [(&str, &str, GUID, GUID); 2] = [
    (
        "low",
        "Warn below",
        BATTERY,
        GUID::from_u128(0x8183ba9a_e910_48da_8769_14ae6dc1170a),
    ),
    (
        "critical",
        "Act below",
        BATTERY,
        GUID::from_u128(0x9a66d8d7_4ff7_4ef9_b5a2_5a326ca2a469),
    ),
];
const CRITICAL: (GUID, GUID) = (
    BATTERY,
    GUID::from_u128(0x637ea02f_bbcb_4015_8e2c_a1c7b9c0b546),
);

const WHAT: [(&str, &str); 4] = [
    ("0", "Nothing"),
    ("1", "Sleep"),
    ("2", "Hibernate"),
    ("3", "Shut down"),
];
const SPANS: [(&str, &str); 12] = [
    ("60", "1 minute"),
    ("120", "2 minutes"),
    ("180", "3 minutes"),
    ("300", "5 minutes"),
    ("600", "10 minutes"),
    ("900", "15 minutes"),
    ("1200", "20 minutes"),
    ("1800", "30 minutes"),
    ("3600", "1 hour"),
    ("7200", "2 hours"),
    ("10800", "3 hours"),
    ("0", "Never"),
];

/// The power plan that counts now.
fn plan() -> Result<GUID, String> {
    let mut found: *mut GUID = null_mut();
    // SAFETY: Windows gives a pointer to memory that we have to free.
    unsafe {
        if PowerGetActiveScheme(null_mut(), &raw mut found) != 0 || found.is_null() {
            return Err("Windows does not say which power plan is used".to_owned());
        }
        let plan = *found;
        windows_sys::Win32::Foundation::LocalFree(found.cast());
        Ok(plan)
    }
}
fn read(plan: &GUID, plugged: bool, group: &GUID, setting: &GUID) -> Option<u32> {
    let mut value = 0;
    // SAFETY: all of them live longer than the call.
    let error = unsafe {
        if plugged {
            PowerReadACValueIndex(null_mut(), plan, group, setting, &raw mut value)
        } else {
            PowerReadDCValueIndex(null_mut(), plan, group, setting, &raw mut value)
        }
    };
    (error == 0).then_some(value)
}
fn write(
    plan: &GUID,
    plugged: bool,
    group: &GUID,
    setting: &GUID,
    value: u32,
) -> Result<(), String> {
    // SAFETY: as above. Setting the plan again makes the change count.
    let error = unsafe {
        let error = if plugged {
            PowerWriteACValueIndex(null_mut(), plan, group, setting, value)
        } else {
            PowerWriteDCValueIndex(null_mut(), plan, group, setting, value)
        };
        if error == 0 {
            PowerSetActiveScheme(null_mut(), plan)
        } else {
            error
        }
    };
    if error == 0 {
        return Ok(());
    }
    Err(std::io::Error::from_raw_os_error(error.cast_signed()).to_string())
}

fn status() -> SYSTEM_POWER_STATUS {
    let mut now = SYSTEM_POWER_STATUS::default();
    // SAFETY: it is filled by the call.
    unsafe { GetSystemPowerStatus(&raw mut now) };
    now
}

pub fn page() -> Result<Page, String> {
    let (plan, now) = (plan()?, status());
    // 128: there is no battery; 255: nobody knows.
    let own = now.BatteryFlag & 128 == 0 && now.BatteryFlag != 255;
    let mut sections = Vec::new();
    if own {
        let mut rows = vec![Row::info("Charge", format!("{} %", now.BatteryLifePercent))];
        for (id, label, group, setting) in LEVELS {
            if let Some(value) = read(&plan, false, &group, &setting) {
                rows.push(Row::slider(
                    id,
                    label,
                    f64::from(value),
                    [1.0, 50.0, 1.0],
                    " %",
                ));
            }
        }
        if let Some(value) = read(&plan, false, &CRITICAL.0, &CRITICAL.1) {
            rows.push(Row::choice(
                "critical-deed",
                "Then",
                value.to_string(),
                WHAT,
            ));
        }
        sections.push(Section::new("Battery", rows));
    }
    for (state, title, plugged) in [("AC", "Plugged in", true), ("Battery", "On battery", false)] {
        if !plugged && !own {
            continue;
        }
        let row = |list: &[(&str, &str, GUID, GUID)], options: &[(&'static str, &'static str)]| {
            list.iter()
                .filter_map(|(id, label, group, setting)| {
                    let value = read(&plan, plugged, group, setting)?;
                    Some(Row::choice(
                        format!("{id}:{state}"),
                        *label,
                        value.to_string(),
                        options.iter().copied(),
                    ))
                })
                .collect::<Vec<_>>()
        };
        let mut rows = row(&TIMES, &SPANS);
        rows.extend(row(&DEEDS, &WHAT));
        sections.push(Section::new(title, rows));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let (row, state) = what.row.split_once(':').unwrap_or((what.row, "Battery"));
    let plan = plan()?;
    let value = what.number()?.max(0.0) as u32;
    let mut all = TIMES.iter().chain(&DEEDS).chain(&LEVELS);
    let (group, setting) = match all.find(|s| s.0 == row) {
        Some((_, _, group, setting)) => (*group, *setting),
        None if row == "critical-deed" => CRITICAL,
        None => return unknown(),
    };
    write(&plan, state == "AC", &group, &setting, value)?;
    done()
}
