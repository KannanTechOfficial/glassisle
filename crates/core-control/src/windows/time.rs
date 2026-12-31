// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Clock, time zone and formats.

use serde_json::Value;

use super::tools::{Key, admin, machine, objects, powershell, tell, text};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const FORMATS: Key = Key(r"Control Panel\International");

pub fn page() -> Result<Page, String> {
    let of = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let pairs = |script: &str| -> Vec<(String, String)> {
        let all = objects(script).unwrap_or_default();
        all.iter().map(|v| (of(v, "id"), of(v, "name"))).collect()
    };
    let zones = pairs(
        "[TimeZoneInfo]::GetSystemTimeZones() | ForEach-Object { @{ id = $_.Id; name = $_.DisplayName } }",
    );
    let mut cultures = pairs(
        "[Globalization.CultureInfo]::GetCultures('SpecificCultures') | Where-Object { $_.Name } | ForEach-Object { @{ id = $_.Name; name = $_.DisplayName } }",
    );
    cultures.sort_by(|a, b| a.1.cmp(&b.1));
    let now = powershell("(Get-Date).ToString('yyyy-MM-dd HH:mm')").unwrap_or_default();
    let zone = powershell("(Get-TimeZone).Id").unwrap_or_default();
    let by_itself = machine(
        r"SYSTEM\CurrentControlSet\Services\W32Time\Parameters",
        "Type",
    ) != "NoSync";
    let hours = if FORMATS.text("sShortTime").contains('H') {
        "24"
    } else {
        "12"
    };
    let first = FORMATS.text("iFirstDayOfWeek");
    Ok(Page {
        sections: vec![
            Section::new(
                "Clock",
                vec![
                    Row::switch("ntp", "Set by itself", by_itself).note("From the internet"),
                    if by_itself {
                        Row::info("Now", now)
                    } else {
                        Row::text("time", "Date and time", now, "2027-01-31 18:30")
                    },
                    Row::choice("zone", "Time zone", zone, zones),
                ],
            ),
            Section::new(
                "Region",
                vec![
                    Row::choice("culture", "Region", FORMATS.text("LocaleName"), cultures),
                    Row::choice(
                        "hours",
                        "Hours",
                        hours,
                        [("24", "18:30"), ("12", "6:30 PM")],
                    ),
                    Row::choice(
                        "first",
                        "First day of the week",
                        first,
                        [("0", "Monday"), ("5", "Saturday"), ("6", "Sunday")],
                    ),
                ],
            )
            .note("Programs take it when they are opened the next time"),
        ],
        live: false,
    })
}

/// `2027-01-31 18:30`, and nothing else.
fn is_moment(text: &str) -> bool {
    let shape = b"dddd-dd-dd dd:dd";
    text.len() == shape.len()
        && text.bytes().zip(shape).all(|(c, s)| {
            if *s == b'd' {
                c.is_ascii_digit()
            } else {
                c == *s
            }
        })
}

pub fn act(what: &Use) -> Done {
    let value = text(what.value.trim());
    match what.row {
        "ntp" => {
            let kind = if what.on() { "NTP" } else { "NoSync" };
            let more = if what.on() {
                "; Start-Service w32time; w32tm /resync | Out-Null"
            } else {
                ""
            };
            admin(&format!(
                "Set-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\W32Time\\Parameters' -Name Type -Value {kind}{more}"
            ))?;
        }
        "time" if !is_moment(what.value.trim()) => {
            return Err("It looks like 2027-01-31 18:30".to_owned());
        }
        "time" => admin(&format!(
            "Set-Date ([DateTime]::ParseExact({value}, 'yyyy-MM-dd HH:mm', [Globalization.CultureInfo]::InvariantCulture))"
        ))?,
        "zone" => drop(powershell(&format!("Set-TimeZone -Id {value}"))?),
        "culture" => drop(powershell(&format!("Set-Culture -CultureInfo {value}"))?),
        "hours" => {
            let (short, long) = if what.value == "24" {
                ("HH:mm", "HH:mm:ss")
            } else {
                ("h:mm tt", "h:mm:ss tt")
            };
            FORMATS.set_text("sShortTime", short)?;
            FORMATS.set_text("sTimeFormat", long)?;
            tell("intl");
        }
        "first" => {
            FORMATS.set_text("iFirstDayOfWeek", what.value)?;
            tell("intl");
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_has_its_shape() {
        assert!(is_moment("2027-01-31 18:30"));
        assert!(!is_moment("31.01.2027 18:30"));
        assert!(!is_moment("tomorrow"));
    }
}
