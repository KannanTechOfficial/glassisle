// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What the automations look at, as cheap as it can be.

use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use super::tools::run;
use super::wifi::Wifi;

fn power() -> Option<SYSTEM_POWER_STATUS> {
    let mut now = SYSTEM_POWER_STATUS::default();
    // SAFETY: Windows fills in the structure.
    (unsafe { GetSystemPowerStatus(&raw mut now) } != 0).then_some(now)
}

pub fn plugged() -> Option<bool> {
    // 255 is "not known".
    let line = power()?.ACLineStatus;
    (line <= 1).then_some(line == 1)
}

pub fn battery() -> Option<u32> {
    let level = power()?.BatteryLifePercent;
    (level <= 100).then_some(u32::from(level))
}

/// The name of the Wi-Fi, empty without one.
pub fn wifi() -> Option<String> {
    let near = Wifi::open()?.near().ok()?;
    Some(
        near.into_iter()
            .find(|n| n.on)
            .map(|n| n.name)
            .unwrap_or_default(),
    )
}

fn listed(said: &str, name: &str) -> bool {
    let name = name.trim().trim_end_matches(".exe").to_lowercase();
    said.lines().any(|line| {
        let own = line.trim_start_matches('"').split('"').next().unwrap_or("");
        own.to_lowercase().trim_end_matches(".exe") == name
    })
}

pub fn runs(name: &str) -> Option<bool> {
    let said = run("tasklist.exe", &["/fo", "csv", "/nh"]).ok()?;
    Some(listed(&said, name))
}

/// The day of the week, where Monday is 1, and the time as 07:05.
pub fn clock() -> Option<(u32, String)> {
    // SAFETY: it only fills in the structure.
    let now = unsafe {
        let mut now = std::mem::zeroed();
        GetLocalTime(&raw mut now);
        now
    };
    let day = match now.wDayOfWeek {
        0 => 7,
        day => u32::from(day),
    };
    Some((day, format!("{:02}:{:02}", now.wHour, now.wMinute)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_found_by_their_name() {
        let said = "\"firefox.exe\",\"12\",\"Console\"\r\n\"Code.exe\",\"13\",\"Console\"\r\n";
        assert!(listed(said, "Firefox") && listed(said, "code.exe") && !listed(said, "fire"));
    }

    #[test]
    fn the_clock_can_be_read() {
        let (day, time) = clock().unwrap();
        assert!((1..=7).contains(&day) && time.len() == 5);
    }
}
