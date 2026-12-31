// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The internet of this PC for other devices.

use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringOperationStatus, TetheringOperationalState,
};
use windows::core::{Error, HSTRING};

use super::{Done, Use, done, unknown};
use crate::{Kind, Page, Row, Section};

fn why(error: Error) -> String {
    error.message()
}

fn manager() -> Result<NetworkOperatorTetheringManager, String> {
    let internet = NetworkInformation::GetInternetConnectionProfile()
        .map_err(|_| "This PC has no internet to share".to_owned())?;
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(&internet)
        .map_err(|_| "This PC cannot be a hotspot".to_owned())
}

/// As phones read it from a picture: what has a meaning there gets a backslash.
fn code(name: &str, password: &str) -> String {
    let safe = |text: &str| -> String {
        text.chars()
            .flat_map(|c| {
                let odd = ['\\', ';', ',', ':', '"'].contains(&c);
                odd.then_some('\\').into_iter().chain([c])
            })
            .collect()
    };
    format!("WIFI:T:WPA;S:{};P:{};;", safe(name), safe(password))
}

pub fn page() -> Result<Page, String> {
    let manager = manager()?;
    let on = manager.TetheringOperationalState().map_err(why)? == TetheringOperationalState::On;
    let point = manager.GetCurrentAccessPointConfiguration().map_err(why)?;
    let name = point.Ssid().map_err(why)?.to_string();
    let password = point.Passphrase().map_err(why)?.to_string();
    let mut first = vec![Row::switch("on", "Hotspot", on)];
    if on {
        let guests = manager.ClientCount().unwrap_or(0);
        first.push(Row::info("Devices on it", guests.to_string()));
    }
    let mut sections = vec![
        Section::new("", first),
        Section::new(
            "What others see",
            vec![
                Row::text("name", "Name", &name, ""),
                Row::text("password", "Password", &password, "At least 8 letters"),
            ],
        ),
    ];
    if on {
        let code = qrcode::QrCode::new(code(&name, &password)).map_err(|e| e.to_string())?;
        let svg = code
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(220, 220)
            .build();
        sections.push(
            Section::new("Join it", vec![Row::of("", "", Kind::Picture { svg })])
                .note("Point the camera of a phone at it"),
        );
    }
    Ok(Page { sections, live: on })
}

pub fn act(what: &Use) -> Done {
    let manager = manager()?;
    let value = what.value.trim();
    match what.row {
        "on" => {
            let wait = if what.on() {
                manager.StartTetheringAsync()
            } else {
                manager.StopTetheringAsync()
            };
            let end = wait.and_then(|wait| wait.join()).map_err(why)?;
            if end.Status().map_err(why)? != TetheringOperationStatus::Success {
                let said = end.AdditionalErrorMessage().unwrap_or_default().to_string();
                return Err(if said.is_empty() {
                    "Windows could not do that. Is Wi-Fi switched on?".to_owned()
                } else {
                    said
                });
            }
        }
        "name" | "password" => {
            let point = manager.GetCurrentAccessPointConfiguration().map_err(why)?;
            if what.row == "name" {
                if value.is_empty() || value.len() > 32 {
                    return Err("A name has 1 to 32 letters".to_owned());
                }
                point.SetSsid(&HSTRING::from(value)).map_err(why)?;
            } else {
                let good = (8..=63).contains(&value.len())
                    && value.bytes().all(|b| (32..127).contains(&b));
                if !good {
                    return Err("A password has 8 to 63 letters of the English keyboard".to_owned());
                }
                point.SetPassphrase(&HSTRING::from(value)).map_err(why)?;
            }
            manager
                .ConfigureAccessPointAsync(&point)
                .and_then(|wait| wait.join())
                .map_err(why)?;
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_can_read_the_code() {
        assert_eq!(code("My;PC", "a:b"), r"WIFI:T:WPA;S:My\;PC;P:a\:b;;");
    }
}
