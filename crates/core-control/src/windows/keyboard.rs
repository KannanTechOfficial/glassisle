// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The languages of the keyboard, and how keys behave.

use serde_json::Value;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED, SPI_SETKEYBOARDDELAY, SPI_SETKEYBOARDSPEED,
};

use super::tools::{objects, parameter, powershell, set_parameter, text};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

/// The tag, the name, and the ways to type it.
const OWN: &str = "Get-WinUserLanguageList | ForEach-Object { @{ tag = $_.LanguageTag; name = $_.LocalizedName } }";
/// Every language Windows can type.
const ALL: &str = "[Globalization.CultureInfo]::GetCultures('SpecificCultures') | Where-Object { $_.Name -match '^[a-z]{2,3}(-[A-Za-z]{4})?-[A-Z]{2}$' } | ForEach-Object { @{ tag = $_.Name; name = $_.DisplayName } }";

fn list(script: &str) -> Vec<(String, String)> {
    let of = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let all = objects(script).unwrap_or_default();
    let mut all: Vec<_> = all.iter().map(|v| (of(v, "tag"), of(v, "name"))).collect();
    all.retain(|l| !l.0.is_empty());
    all
}

pub fn page() -> Result<Page, String> {
    let own = list(OWN);
    let mut rows: Vec<Row> = own
        .iter()
        .enumerate()
        .map(|(n, (tag, name))| {
            let mut buttons = Vec::new();
            if n > 0 {
                buttons.push(Button::new("first", "Make first"));
            }
            if own.len() > 1 {
                buttons.push(Button::new("remove", "Remove"));
            }
            let state = if n == 0 { "First" } else { "" };
            Row::item(
                format!("own:{tag}"),
                name,
                "keyboard",
                state,
                n == 0,
                buttons,
            )
        })
        .collect();
    let mut offered = vec![(String::new(), "Choose…".to_owned())];
    let mut all = list(ALL);
    all.sort_by(|a, b| a.1.cmp(&b.1));
    offered.extend(all.into_iter().filter(|l| !own.iter().any(|o| o.0 == l.0)));
    rows.push(Row::choice("add", "Add a language", "", offered));
    Ok(Page {
        sections: vec![
            Section::new("Languages", rows).note("Windows + Space changes between them"),
            Section::new(
                "Keys",
                vec![
                    Row::choice(
                        "delay",
                        "Repeat a held key after",
                        parameter(SPI_GETKEYBOARDDELAY).to_string(),
                        [
                            ("0", "¼ second"),
                            ("1", "½ second"),
                            ("2", "¾ second"),
                            ("3", "1 second"),
                        ],
                    ),
                    Row::slider(
                        "rate",
                        "How fast it repeats",
                        f64::from(parameter(SPI_GETKEYBOARDSPEED)),
                        [0.0, 31.0, 1.0],
                        "",
                    ),
                ],
            ),
            Section::new(
                "",
                vec![Row::text("try", "Try it here", "", "Type something")],
            ),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    if let Some(tag) = what.row.strip_prefix("own:") {
        let tag = text(tag);
        let change = if what.action == "first" {
            "$l.Remove($x) | Out-Null; $l.Insert(0, $x)"
        } else {
            "if ($l.Count -lt 2) { throw 'One language has to stay' }; $l.Remove($x) | Out-Null"
        };
        powershell(&format!(
            "$l = Get-WinUserLanguageList; $x = $l | Where-Object {{ $_.LanguageTag -eq {tag} }} | Select-Object -First 1; {change}; Set-WinUserLanguageList $l -Force"
        ))?;
        return done();
    }
    match what.row {
        "add" if what.value.is_empty() => {}
        "add" => {
            powershell(&format!(
                "$l = Get-WinUserLanguageList; $l.Add({}); Set-WinUserLanguageList $l -Force",
                text(what.value)
            ))?;
        }
        "delay" => set_parameter(SPI_SETKEYBOARDDELAY, what.number()?.clamp(0.0, 3.0) as u32)?,
        "rate" => set_parameter(SPI_SETKEYBOARDSPEED, what.number()?.clamp(0.0, 31.0) as u32)?,
        "try" => {}
        _ => return unknown(),
    }
    done()
}
