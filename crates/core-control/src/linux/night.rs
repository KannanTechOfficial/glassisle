// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use super::tools::{Bus, Object, Settings, tell_kwin};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const LIGHT: Settings = Settings("kwinrc", &["NightColor"]);
const TIMES: Settings = Settings("knighttimerc", &["General"]);
const HOURS: Settings = Settings("knighttimerc", &["Times"]);
const PLACE: Settings = Settings("knighttimerc", &["Location"]);
const NOW: Object = Object(
    Bus::User,
    "org.kde.KWin",
    "/org/kde/KWin/NightLight",
    "org.kde.KWin.NightLight",
);

/// How it is timed: `Constant`, `Location` or `Times`.
fn way() -> String {
    if LIGHT.or("Mode", "DarkLight") == "Constant" {
        return "Constant".to_owned();
    }
    TIMES.or("Source", "Location")
}

/// KWin has kelvin; people move from cool to warm.
fn warmth(kelvin: f64) -> f64 {
    ((6500.0 - kelvin) / 55.0).clamp(0.0, 100.0).round()
}
fn kelvin(warmth: f64) -> i64 {
    (6500.0 - warmth.clamp(0.0, 100.0) * 55.0).round() as i64
}

/// `18:30` as KDE writes it.
fn clock(text: &str) -> Option<String> {
    let (hour, minute) = text.trim().split_once(':')?;
    let (hour, minute): (u8, u8) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then(|| format!("{hour:02}:{minute:02}:00"))
}

pub fn page() -> Result<Page, String> {
    let on = LIGHT.is("Active", false);
    let way = way();
    let mut rows = vec![
        Row::switch("Active", "Night light", on)
            .note("Warmer colours in the evening are easier on the eyes"),
        Row::slider(
            "warmth",
            "Warmth",
            warmth(LIGHT.number("NightTemperature", 4500.0)),
            [0.0, 100.0, 1.0],
            " %",
        )
        .note("Shown for a moment when you move it"),
        Row::choice(
            "way",
            "When",
            &way,
            [
                ("Location", "Sunset to sunrise"),
                ("Times", "Fixed times"),
                ("Constant", "Always"),
            ],
        ),
    ];
    if way == "Times" {
        let time =
            |key: &str, usual: &str| HOURS.or(key, usual).chars().take(5).collect::<String>();
        rows.push(Row::text(
            "SunsetStart",
            "From",
            time("SunsetStart", "18:00"),
            "18:00",
        ));
        rows.push(Row::text(
            "SunriseStart",
            "To",
            time("SunriseStart", "06:00"),
            "06:00",
        ));
    }
    let mut sections = vec![Section::new("", rows)];
    if way == "Location" {
        let place = |key: &str| PLACE.or(key, "");
        sections.push(
            Section::new(
                "Where you are",
                vec![
                    Row::text("Latitude", "Latitude", place("Latitude"), "13.08"),
                    Row::text("Longitude", "Longitude", place("Longitude"), "80.27"),
                ],
            )
            .note("The times of sunset and sunrise are worked out from it, on this PC"),
        );
    }
    if let Some(now) = NOW.get("currentTemperature").and_then(|v| v.as_i64()) {
        sections.push(Section::new("", vec![Row::info("Now", format!("{now} K"))]));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    match what.row {
        "Active" => LIGHT.set("Active", what.value)?,
        "way" if what.value == "Constant" => LIGHT.set("Mode", "Constant")?,
        "way" if ["Location", "Times"].contains(&what.value) => {
            LIGHT.set("Mode", "DarkLight")?;
            TIMES.set("Source", what.value)?;
        }
        "warmth" => {
            let warm = kelvin(what.number()?).to_string();
            LIGHT.set("NightTemperature", &warm)?;
            tell_kwin();
            let _ = NOW.call("preview", &["u", &warm]);
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let _ = NOW.call("stopPreview", &[]);
            });
            return done();
        }
        "SunsetStart" | "SunriseStart" => {
            let time = clock(what.value).ok_or("It looks like 18:30")?;
            HOURS.set(what.row, &time)?;
        }
        "Latitude" | "Longitude" => {
            let most = if what.row == "Latitude" { 90.0 } else { 180.0 };
            let at = what.number()?;
            if at.abs() > most {
                return Err(format!("It lies between -{most} and {most}"));
            }
            PLACE.set("Automatic", "false")?;
            PLACE.set(what.row, &at.to_string())?;
        }
        _ => return unknown(),
    }
    tell_kwin();
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_warmth_are_those_of_kde() {
        assert_eq!(clock("6:45").as_deref(), Some("06:45:00"));
        assert_eq!(clock("24:00"), None);
        assert_eq!(clock("evening"), None);
        assert_eq!((kelvin(0.0), kelvin(100.0)), (6500, 1000));
        assert_eq!(kelvin(warmth(4525.0)), 4520);
    }
}
