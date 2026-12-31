// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Mice and touchpads. KWin applies a change at once and remembers it.

use serde_json::Value;

use super::tools::{Bus, Object, Settings};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const SERVICE: &str = "org.kde.KWin";
const FACE: &str = "org.kde.KWin.InputDevice";

/// The switches: what KWin calls them, whether the device can do it, and ours.
const SWITCHES: [(&str, &str, &str, &str); 7] = [
    ("tapToClick", "tapFingerCount", "Tap to click", ""),
    ("tapAndDrag", "tapFingerCount", "Tap and drag", ""),
    (
        "naturalScroll",
        "supportsNaturalScroll",
        "Natural scrolling",
        "The page follows your fingers",
    ),
    (
        "disableWhileTyping",
        "supportsDisableWhileTyping",
        "Off while you type",
        "",
    ),
    (
        "middleEmulation",
        "supportsMiddleEmulation",
        "Both buttons are the middle one",
        "",
    ),
    (
        "leftHanded",
        "supportsLeftHanded",
        "Left-handed",
        "Swaps the buttons",
    ),
    (
        "disableEventsOnExternalMouse",
        "supportsDisableEventsOnExternalMouse",
        "Off while a mouse is connected",
        "",
    ),
];

fn devices() -> Vec<(String, Value)> {
    let all = Object(
        Bus::User,
        SERVICE,
        "/org/kde/KWin/InputDevice",
        "org.kde.KWin.InputDeviceManager",
    )
    .get("devicesSysNames")
    .unwrap_or_default();
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|name| {
            let path = format!("/org/kde/KWin/InputDevice/{}", name.as_str()?);
            let said = Object(Bus::User, SERVICE, &path, "org.freedesktop.DBus.Properties")
                .call("GetAll", &["s", FACE])
                .ok()?;
            Some((name.as_str()?.to_owned(), said.get(0)?.clone()))
        })
        .filter(|(_, of)| is(of, "pointer") || is(of, "touchpad"))
        .collect()
}
fn data<'a>(of: &'a Value, key: &str) -> &'a Value {
    &of[key]["data"]
}
fn is(of: &Value, key: &str) -> bool {
    data(of, key).as_bool() == Some(true)
}
fn can(of: &Value, key: &str) -> bool {
    is(of, key) || data(of, key).as_i64().unwrap_or(0) > 0
}

pub fn page() -> Result<Page, String> {
    let mut all = devices();
    all.sort_by_key(|(_, of)| !is(of, "touchpad"));
    // Some keyboards say that they are a mouse as well, without its buttons.
    all.retain(|(_, of)| is(of, "touchpad") || !is(of, "alphaNumericKeyboard"));
    let mut sections: Vec<Section> = all.iter().map(|(id, of)| section(id, of)).collect();
    let clicks = Settings("kdeglobals", &["KDE"]);
    sections.push(Section::new(
        "Clicks",
        vec![
            Row::choice(
                "single",
                "Open files with",
                clicks.is("SingleClick", false).to_string(),
                [("false", "Two clicks"), ("true", "One click")],
            ),
            Row::slider(
                "double",
                "Time between two clicks",
                clicks.number("DoubleClickInterval", 400.0),
                [150.0, 1000.0, 50.0],
                " ms",
            ),
        ],
    ));
    Ok(Page {
        sections,
        live: false,
    })
}

fn section(id: &str, of: &Value) -> Section {
    let row = |what: &str| format!("{id}:{what}");
    let mut rows = Vec::new();
    if is(of, "supportsDisableEvents") {
        rows.push(Row::switch(row("enabled"), "On", is(of, "enabled")));
    }
    if is(of, "supportsPointerAcceleration") {
        let speed = data(of, "pointerAcceleration").as_f64().unwrap_or(0.0);
        rows.push(Row::slider(
            row("pointerAcceleration"),
            "Speed",
            (speed * 100.0).round(),
            [-100.0, 100.0, 5.0],
            "",
        ));
    }
    if is(of, "supportsPointerAccelerationProfileFlat") {
        rows.push(
            Row::switch(
                row("pointerAccelerationProfileAdaptive"),
                "Faster when moved faster",
                is(of, "pointerAccelerationProfileAdaptive"),
            )
            .note("Off is steadier for games"),
        );
    }
    let scroll = data(of, "scrollFactor").as_f64().unwrap_or(1.0);
    rows.push(Row::slider(
        row("scrollFactor"),
        "Scrolling speed",
        (scroll * 100.0).round(),
        [10.0, 400.0, 10.0],
        " %",
    ));
    for (key, needs, label, note) in SWITCHES {
        if can(of, needs) {
            rows.push(Row::switch(row(key), label, is(of, key)).note(note));
        }
    }
    if is(of, "supportsClickMethodClickfinger") && is(of, "supportsClickMethodAreas") {
        let fingers = is(of, "clickMethodClickfinger");
        rows.push(Row::choice(
            row("clickMethodClickfinger"),
            "Right click",
            fingers.to_string(),
            [
                ("true", "Press with two fingers"),
                ("false", "Press at the bottom right"),
            ],
        ));
    }
    let name = data(of, "name").as_str().unwrap_or("Mouse");
    let title = if is(of, "touchpad") {
        format!("Touchpad · {name}")
    } else {
        name.to_owned()
    };
    Section::new(&title, rows)
}

pub fn act(what: &Use) -> Done {
    let clicks = Settings("kdeglobals", &["KDE"]);
    match what.row {
        "single" => clicks.set("SingleClick", what.value)?,
        "double" => clicks.set("DoubleClickInterval", &format!("{:.0}", what.number()?))?,
        row => {
            let Some((id, key)) = row.split_once(':') else {
                return unknown();
            };
            if !id.starts_with("event") || !id[5..].bytes().all(|b| b.is_ascii_digit()) {
                return unknown();
            }
            let path = format!("/org/kde/KWin/InputDevice/{id}");
            let device = Object(Bus::User, SERVICE, &path, FACE);
            match key {
                "pointerAcceleration" | "scrollFactor" => {
                    device.set(key, "d", &(what.number()? / 100.0).to_string())?;
                }
                // Each way has a switch of its own, and only turning one on counts.
                "pointerAccelerationProfileAdaptive" if !what.on() => {
                    device.set("pointerAccelerationProfileFlat", "b", "true")?;
                }
                "clickMethodClickfinger" if !what.on() => {
                    device.set("clickMethodAreas", "b", "true")?;
                }
                "enabled" | "pointerAccelerationProfileAdaptive" | "clickMethodClickfinger" => {
                    device.set(key, "b", what.value)?;
                }
                _ if SWITCHES.iter().any(|s| s.0 == key) => device.set(key, "b", what.value)?,
                _ => return unknown(),
            }
        }
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    #[test]
    fn a_device_shows_only_what_it_can() {
        let of = serde_json::json!({
            "name": { "data": "Pad" }, "touchpad": { "data": true }, "tapFingerCount": { "data": 3 }, "tapToClick": { "data": true },
            "supportsPointerAcceleration": { "data": true }, "pointerAcceleration": { "data": 0.5 }, "scrollFactor": { "data": 1.0 },
        });
        let s = section("event4", &of);
        let ids: Vec<&str> = s.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "event4:pointerAcceleration",
                "event4:scrollFactor",
                "event4:tapToClick",
                "event4:tapAndDrag"
            ]
        );
        assert!(matches!(s.rows[0].kind, Kind::Slider { value: 50.0, .. }));
    }
}
