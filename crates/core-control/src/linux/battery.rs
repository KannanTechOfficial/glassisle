// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The battery, and what the PC does when nobody uses it.

use super::tools::{Bus, Object, Settings, ask, spans};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

/// How warm and how loud the PC may get, as its maker offers it.
const HEAT: &str = "/sys/firmware/acpi/platform_profile";
const HEATS: [(&str, &str); 7] = [
    ("low-power", "Save power"),
    ("cool", "Cool"),
    ("quiet", "Quiet"),
    ("balanced", "Balanced"),
    ("balanced-performance", "Lively"),
    ("performance", "Fast"),
    ("custom", "Custom"),
];
const CHARGES: [(&str, &str); 6] = [
    ("Trickle", "Gently, for one that is always plugged in"),
    ("Long Life", "Gently, for a long life"),
    ("Standard", "Full"),
    ("Adaptive", "By how you use it"),
    ("Fast", "Fast"),
    ("Custom", "Between the two limits"),
];

fn cell_file(name: &str) -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(name))
        .find(|path| path.is_file())
}
fn said(path: &std::path::Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.trim().to_owned()
}

/// `Trickle Fast [Custom]`: what there is, and what is set.
fn ways(said: &str) -> (Vec<String>, String) {
    // Two names have a space in them.
    let said = said.replace("Long Life", "Long_Life");
    let clean = |word: &str| word.trim_matches(['[', ']']).replace('_', " ");
    let now = said.split_whitespace().find(|w| w.starts_with('['));
    (
        said.split_whitespace().map(clean).collect(),
        now.map(clean).unwrap_or_default(),
    )
}

fn named(all: &[String], names: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|id| {
            let name = names
                .iter()
                .find(|n| n.0 == id)
                .map_or(id.as_str(), |n| n.1);
            (id.clone(), name.to_owned())
        })
        .collect()
}

/// Only what the file itself offers gets there.
fn write(path: &std::path::Path, value: &str) -> Result<(), String> {
    let path = path.to_string_lossy();
    let script = "printf %s \"$1\" > \"$2\"";
    ask("pkexec", &["sh", "-c", script, "sh", value, &path]).map(drop)
}

/// The two limits after one was moved: they stay at least five apart.
fn limits(from: f64, to: f64, moved_from: bool) -> (f64, f64) {
    if moved_from {
        let from = from.clamp(50.0, 95.0);
        (from, to.clamp(from + 5.0, 100.0))
    } else {
        let to = to.clamp(55.0, 100.0);
        (from.clamp(50.0, to - 5.0), to)
    }
}

const FILE: &str = "powerdevilrc";
const POWER: Object = Object(
    Bus::User,
    "org.kde.Solid.PowerManagement",
    "/org/kde/Solid/PowerManagement",
    "org.kde.Solid.PowerManagement",
);

/// What a button or the lid does, by the numbers of Plasma.
const DEEDS: [(&str, &str); 7] = [
    ("0", "Nothing"),
    ("1", "Sleep"),
    ("2", "Hibernate"),
    ("8", "Shut down"),
    ("16", "Ask what to do"),
    ("32", "Lock the screen"),
    ("64", "Switch the screen off"),
];

fn battery() -> Option<String> {
    let said = ask("upower", &["-e"]).ok()?;
    said.lines()
        .find(|line| line.contains("/battery_BAT") || line.contains("/battery_CMB"))
        .map(str::to_owned)
}
fn cell(path: &str) -> Object<'_> {
    Object(
        Bus::System,
        "org.freedesktop.UPower",
        path,
        "org.freedesktop.UPower.Device",
    )
}

pub fn page() -> Result<Page, String> {
    let mut sections = Vec::new();
    let own = battery();
    if let Some(path) = &own {
        let of = cell(path);
        let number = |key: &str| of.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let mut rows = vec![Row::info(
            "Charge",
            format!("{:.0} %", number("Percentage")),
        )];
        if number("Capacity") > 0.0 {
            rows.push(
                Row::info("Health", format!("{:.0} %", number("Capacity")))
                    .note("How much it holds, compared with when it was new"),
            );
        }
        let cycles = number("ChargeCycles");
        if cycles > 0.0 {
            rows.push(Row::info("Times charged", format!("{cycles:.0}")));
        }
        if of.is("ChargeThresholdSupported") {
            let (from, to) = (number("ChargeStartThreshold"), number("ChargeEndThreshold"));
            let note = if (1.0..=100.0).contains(&to) && (1.0..=100.0).contains(&from) {
                format!("Charges from {from:.0} % to {to:.0} %, so the battery lasts more years")
            } else {
                "Does not charge it fully, so the battery lasts more years".to_owned()
            };
            rows.push(
                Row::switch(
                    "limit",
                    "Protect the battery",
                    of.is("ChargeThresholdEnabled"),
                )
                .note(note),
            );
        }
        if let Some(file) = cell_file("charge_types") {
            let (all, now) = ways(&said(&file));
            if all.len() > 1 {
                let named = named(&all, &CHARGES);
                rows.push(
                    Row::choice("charge", "Charge it", now, named)
                        .note("The PC itself remembers it. Needs your password."),
                );
            }
        }
        if let (Some(from), Some(to)) = (
            cell_file("charge_control_start_threshold"),
            cell_file("charge_control_end_threshold"),
        ) {
            let level = |path| said(path).parse::<f64>().unwrap_or(0.0);
            rows.push(Row::slider(
                "charge-from",
                "Start charging below",
                level(&from),
                [50.0, 95.0, 1.0],
                " %",
            ));
            rows.push(Row::slider(
                "charge-to",
                "Stop charging at",
                level(&to),
                [55.0, 100.0, 1.0],
                " %",
            ));
        }
        let low = Settings(FILE, &["BatteryManagement"]);
        rows.push(Row::slider(
            "low",
            "Warn below",
            low.number("BatteryLowLevel", 10.0),
            [5.0, 50.0, 1.0],
            " %",
        ));
        rows.push(Row::slider(
            "critical",
            "Act below",
            low.number("BatteryCriticalLevel", 5.0),
            [1.0, 20.0, 1.0],
            " %",
        ));
        rows.push(Row::choice(
            "critical-deed",
            "Then",
            low.or("BatteryCriticalAction", "1"),
            [
                ("0", "Nothing"),
                ("1", "Sleep"),
                ("2", "Hibernate"),
                ("8", "Shut down"),
            ],
        ));
        sections.push(Section::new("Battery", rows));
    }
    if let Some(now) = ask("powerprofilesctl", &["get"]).ok() {
        let ways = [
            ("power-saver", "Save power"),
            ("balanced", "Balanced"),
            ("performance", "Fast"),
        ];
        sections.push(Section::new(
            "",
            vec![Row::choice("profile", "Speed", now.trim(), ways)],
        ));
    }
    let heats = ways(&std::fs::read_to_string(format!("{HEAT}_choices")).unwrap_or_default()).0;
    if heats.len() > 1 {
        let row = Row::choice(
            "heat",
            "Fans and heat",
            said(std::path::Path::new(HEAT)),
            named(&heats, &HEATS),
        )
        .note("Speed changes it as well. Needs your password.");
        sections.push(Section::new("", vec![row]));
    }
    let states = [("AC", "Plugged in"), ("Battery", "On battery")];
    for (state, title) in states {
        if state == "Battery" && own.is_none() {
            continue;
        }
        let (show, sleep) = ([state, "Display"], [state, "SuspendAndShutdown"]);
        let (show, sleep) = (Settings(FILE, &show), Settings(FILE, &sleep));
        let after = |of: Settings, is: &str, time: &str, usual: &str| {
            if of.is(is, true) {
                of.or(time, usual)
            } else {
                "-1".to_owned()
            }
        };
        let id = |what: &str| format!("{what}:{state}");
        let asleep = if sleep.or("AutoSuspendAction", "1") == "0" {
            "-1".to_owned()
        } else {
            sleep.or("AutoSuspendIdleTimeoutSec", "900")
        };
        sections.push(Section::new(
            title,
            vec![
                Row::choice(
                    id("dim"),
                    "Darker after",
                    after(
                        show,
                        "DimDisplayWhenIdle",
                        "DimDisplayIdleTimeoutSec",
                        "300",
                    ),
                    spans(),
                ),
                Row::choice(
                    id("off"),
                    "Screen off after",
                    after(
                        show,
                        "TurnOffDisplayWhenIdle",
                        "TurnOffDisplayIdleTimeoutSec",
                        "600",
                    ),
                    spans(),
                ),
                Row::choice(id("sleep"), "Sleep after", asleep, spans()),
                Row::choice(
                    id("lid"),
                    "Closing the lid",
                    sleep.or("LidAction", "1"),
                    DEEDS,
                ),
                Row::choice(
                    id("button"),
                    "Power button",
                    sleep.or("PowerButtonAction", "16"),
                    DEEDS,
                ),
            ],
        ));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let (row, state) = what.row.split_once(':').unwrap_or((what.row, ""));
    let (show, sleep) = ([state, "Display"], [state, "SuspendAndShutdown"]);
    let (show, sleep) = (Settings(FILE, &show), Settings(FILE, &sleep));
    let low = Settings(FILE, &["BatteryManagement"]);
    let level = || what.number().map(|n| format!("{n:.0}"));
    let never = what.value == "-1";
    match row {
        "limit" => {
            let path = battery().ok_or("There is no battery")?;
            cell(&path).call("EnableChargeThreshold", &["b", what.value])?;
            return done();
        }
        "heat" => {
            let all = std::fs::read_to_string(format!("{HEAT}_choices")).unwrap_or_default();
            if !ways(&all).0.iter().any(|w| w == what.value) {
                return unknown();
            }
            write(std::path::Path::new(HEAT), what.value)?;
            return done();
        }
        "charge" => {
            let file = cell_file("charge_types").ok_or("There is no battery")?;
            if !ways(&said(&file)).0.iter().any(|w| w == what.value) {
                return unknown();
            }
            write(&file, what.value)?;
            return done();
        }
        "charge-from" | "charge-to" => {
            let none = "This battery has no limits";
            let from = cell_file("charge_control_start_threshold").ok_or(none)?;
            let to = cell_file("charge_control_end_threshold").ok_or(none)?;
            let old = |path| said(path).parse::<f64>().unwrap_or(80.0);
            let first = row == "charge-from";
            let (low, high) = if first {
                limits(what.number()?, old(&to), true)
            } else {
                limits(old(&from), what.number()?, false)
            };
            // The one that makes room goes first, or the battery refuses the other.
            let mut both = [(&from, low), (&to, high)];
            if low > old(&from) {
                both.reverse();
            }
            let script = "printf %s \"$1\" > \"$2\" && printf %s \"$3\" > \"$4\"";
            let [a, b] = both.map(|(path, n)| (format!("{n:.0}"), path.to_string_lossy()));
            ask(
                "pkexec",
                &["sh", "-c", script, "sh", &a.0, &a.1, &b.0, &b.1],
            )?;
            return done();
        }
        "profile" => {
            ask("powerprofilesctl", &["set", what.value])?;
            return done();
        }
        "low" => low.set("BatteryLowLevel", &level()?)?,
        "critical" => low.set("BatteryCriticalLevel", &level()?)?,
        "critical-deed" => low.set("BatteryCriticalAction", what.value)?,
        "dim" | "off" => {
            let (is, time) = if row == "dim" {
                ("DimDisplayWhenIdle", "DimDisplayIdleTimeoutSec")
            } else {
                ("TurnOffDisplayWhenIdle", "TurnOffDisplayIdleTimeoutSec")
            };
            show.set(is, if never { "false" } else { "true" })?;
            show.set(time, what.value)?;
        }
        "sleep" => {
            sleep.set("AutoSuspendAction", if never { "0" } else { "1" })?;
            if !never {
                sleep.set("AutoSuspendIdleTimeoutSec", what.value)?;
            }
        }
        "lid" => sleep.set("LidAction", what.value)?,
        "button" => sleep.set("PowerButtonAction", what.value)?,
        _ => return unknown(),
    }
    let _ = POWER.call("reparseConfiguration", &[]);
    let _ = POWER.call("refreshStatus", &[]);
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_has_brackets() {
        let (all, now) = ways("Trickle Fast Long Life [Custom]\n");
        assert_eq!(all, ["Trickle", "Fast", "Long Life", "Custom"]);
        assert_eq!(now, "Custom");
        assert_eq!(ways("cool quiet").1, "");
    }

    #[test]
    fn the_limits_stay_apart() {
        assert_eq!(limits(90.0, 85.0, true), (90.0, 95.0));
        assert_eq!(limits(80.0, 60.0, false), (55.0, 60.0));
        assert_eq!(limits(80.0, 85.0, false), (80.0, 85.0));
        assert_eq!(limits(100.0, 100.0, true), (95.0, 100.0));
    }
}
