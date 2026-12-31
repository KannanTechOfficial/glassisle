// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What the automations look at, as cheap as it can be.

use std::path::Path;

use super::tools::ask;

fn supplies() -> Vec<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}
fn said(path: &Path, name: &str) -> String {
    let text = std::fs::read_to_string(path.join(name)).unwrap_or_default();
    text.trim().to_owned()
}

/// None on a PC without a charger.
pub fn plugged() -> Option<bool> {
    let all: Vec<_> = supplies()
        .into_iter()
        .filter(|p| matches!(said(p, "type").as_str(), "Mains" | "USB"))
        .collect();
    (!all.is_empty()).then(|| all.iter().any(|p| said(p, "online") == "1"))
}

pub fn battery() -> Option<u32> {
    supplies()
        .iter()
        .find(|p| said(p, "type") == "Battery" && said(p, "scope") != "Device")
        .and_then(|p| said(p, "capacity").parse().ok())
}

/// The name of the Wi-Fi, empty without one.
pub fn wifi() -> Option<String> {
    let lines = ask(
        "nmcli",
        &["-t", "-f", "TYPE,NAME", "connection", "show", "--active"],
    )
    .ok()?;
    let name = lines
        .lines()
        .find_map(|line| line.strip_prefix("802-11-wireless:"))
        .filter(|name| *name != super::hotspot::NAME);
    Some(name.unwrap_or_default().replace("\\:", ":"))
}

pub fn runs(name: &str) -> Option<bool> {
    // The kernel keeps 15 letters of a name.
    let short: String = name.to_lowercase().chars().take(15).collect();
    let found = std::fs::read_dir("/proc").ok()?.flatten().any(|entry| {
        let own = entry.file_name();
        own.to_string_lossy().bytes().all(|b| b.is_ascii_digit())
            && said(&entry.path(), "comm").to_lowercase() == short
    });
    Some(found)
}

/// The day of the week, where Monday is 1, and the time as 07:05.
pub fn clock() -> Option<(u32, String)> {
    let text = ask("date", &["+%u %H:%M"]).ok()?;
    let (day, time) = text.trim().split_once(' ')?;
    Some((day.parse().ok()?, time.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_and_the_programs_can_be_read() {
        let (day, time) = clock().unwrap();
        assert!((1..=7).contains(&day) && time.len() == 5);
        assert_eq!(runs("no such program"), Some(false));
        let own = said(Path::new("/proc/self"), "comm");
        assert_eq!(runs(&own), Some(true));
    }
}
