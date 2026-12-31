// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Disks and USB sticks.

use serde_json::Value;

use super::tools::{objects, powershell};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

// Words instead of the numbers that JSON would have.
const PARTS: &str = "Get-Volume | Where-Object { $_.DriveLetter } | Sort-Object DriveLetter | ForEach-Object { [pscustomobject]@{letter=\"$($_.DriveLetter)\";name=\"$($_.FileSystemLabel)\";kind=\"$($_.DriveType)\";files=\"$($_.FileSystem)\";size=$_.Size;free=$_.SizeRemaining} }";
const DISKS: &str = "Get-PhysicalDisk | ForEach-Object { [pscustomobject]@{name=\"$($_.FriendlyName)\";media=\"$($_.MediaType)\";bus=\"$($_.BusType)\";health=\"$($_.HealthStatus)\";size=$_.Size} }";

fn size(bytes: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut n, mut at) = (bytes, 0);
    while n >= 1024.0 && at < units.len() - 1 {
        n /= 1024.0;
        at += 1;
    }
    format!("{n:.0} {}", units[at])
}

fn letter(text: &str) -> Option<char> {
    let mut letters = text.chars();
    let first = letters.next()?.to_ascii_uppercase();
    (first.is_ascii_uppercase() && letters.next().is_none()).then_some(first)
}

fn part(one: &Value) -> Option<Row> {
    let text = |key: &str| one[key].as_str().unwrap_or_default();
    let at = letter(text("letter"))?;
    let loose = matches!(text("kind"), "Removable" | "CD-ROM");
    let name = if text("name").is_empty() {
        format!("{at}:")
    } else {
        format!("{} ({at}:)", text("name"))
    };
    let (whole, free) = (
        one["size"].as_f64().unwrap_or(0.0),
        one["free"].as_f64().unwrap_or(0.0),
    );
    let state = if whole > 0.0 {
        format!("{} free of {} · {}", size(free), size(whole), text("files"))
    } else {
        "Empty".to_owned()
    };
    let mut buttons = vec![Button::new("open", "Open")];
    if loose {
        buttons.push(Button::new("eject", "Eject").main());
    }
    Some(Row::item(
        at.to_string(),
        name,
        "disk",
        state,
        whole > 0.0,
        buttons,
    ))
}

pub fn page() -> Result<Page, String> {
    let rows: Vec<Row> = objects(PARTS)?.iter().filter_map(part).collect();
    let mut sections = vec![Section::new("Drives", rows)];
    let disks: Vec<Row> = objects(DISKS)
        .unwrap_or_default()
        .iter()
        .map(|one| {
            let text = |key: &str| one[key].as_str().unwrap_or_default();
            let health = match text("health") {
                "Healthy" => "Good",
                "Warning" | "Unhealthy" => "It has a problem. Save your files elsewhere.",
                _ => "Not known",
            };
            let whole = size(one["size"].as_f64().unwrap_or(0.0));
            Row::info(text("name"), health).note(format!(
                "{} · {} · {whole}",
                text("media"),
                text("bus")
            ))
        })
        .collect();
    if !disks.is_empty() {
        sections.push(Section::new("Health", disks));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let Some(at) = letter(what.row) else {
        return unknown();
    };
    match what.action {
        "open" => {
            powershell(&format!("Start-Process '{at}:\\'"))?;
            done()
        }
        "eject" => {
            // Windows says nothing if a program still uses it, so it is looked at afterwards.
            powershell(&format!(
                "(New-Object -ComObject Shell.Application).Namespace(17).ParseName('{at}:').InvokeVerb('Eject');Start-Sleep -Seconds 3;$v=Get-Volume -DriveLetter '{at}' -ErrorAction SilentlyContinue;if($v -and $v.Size -gt 0){{throw 'A program still uses it. Close its files and try again.'}}"
            ))?;
            Ok("You can take it out now".to_owned())
        }
        _ => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_letter_reaches_the_script() {
        assert_eq!(letter("e"), Some('E'));
        for bad in ["", "EE", "'", "1", "é"] {
            assert_eq!(letter(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_stick_can_be_taken_out() {
        let one = serde_json::json!({ "letter": "E", "name": "PHOTOS", "kind": "Removable", "files": "FAT32", "size": 8e9, "free": 4e9 });
        let row = part(&one).unwrap();
        assert_eq!(row.label, "PHOTOS (E:)");
        assert!(format!("{row:?}").contains("Eject"));
    }
}
