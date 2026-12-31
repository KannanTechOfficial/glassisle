// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The languages of the keyboard, and how keys behave.

use super::tools::{Settings, ask};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const LAYOUT: Settings = Settings("kxkbrc", &["Layout"]);
const KEYS: Settings = Settings("kcminputrc", &["Keyboard"]);
const RULES: &str = "/usr/share/X11/xkb/rules/evdev.lst";

/// `us` or `in(tam)`, and what people call it.
fn read(rules: &str) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut part = "";
    for line in rules.lines() {
        if let Some(name) = line.strip_prefix("! ") {
            part = name.trim();
            continue;
        }
        let Some((id, name)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        match part {
            "layout" if id != "custom" => all.push((id.to_owned(), name.to_owned())),
            "variant" => {
                if let Some((layout, name)) = name.split_once(':') {
                    all.push((format!("{layout}({id})"), name.trim().to_owned()));
                }
            }
            _ => {}
        }
    }
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

fn split(list: &str) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    list.split(',').map(str::to_owned).collect()
}

fn chosen() -> Vec<String> {
    let (layouts, variants) = (
        split(&LAYOUT.or("LayoutList", "")),
        split(&LAYOUT.or("VariantList", "")),
    );
    let all: Vec<String> = layouts
        .iter()
        .enumerate()
        .map(|(n, layout)| match variants.get(n) {
            Some(variant) if !variant.is_empty() => format!("{layout}({variant})"),
            _ => layout.clone(),
        })
        .collect();
    if !all.is_empty() {
        return all;
    }
    // Nothing chosen in Plasma: that of the system counts.
    let said = ask("localectl", &["status"]).unwrap_or_default();
    let system = said
        .lines()
        .find_map(|l| l.trim().strip_prefix("X11 Layout:"));
    vec![
        system
            .map_or("us", |l| l.split(',').next().unwrap_or("us").trim())
            .to_owned(),
    ]
}

fn write(all: &[String]) -> Result<(), String> {
    let part = |id: &String| -> (String, String) {
        let (layout, variant) = id.split_once('(').unwrap_or((id, ""));
        (layout.to_owned(), variant.trim_end_matches(')').to_owned())
    };
    let (layouts, variants): (Vec<_>, Vec<_>) = all.iter().map(part).unzip();
    LAYOUT.set("LayoutList", &layouts.join(","))?;
    LAYOUT.set("VariantList", &variants.join(","))?;
    // The short names in the tray would no longer fit.
    LAYOUT.set("DisplayNames", &vec![""; all.len()].join(","))?;
    LAYOUT.set("Use", "true")?;
    reload();
    Ok(())
}

fn reload() {
    let _ = ask(
        "busctl",
        &[
            "--user",
            "emit",
            "/Layouts",
            "org.kde.keyboard",
            "reloadConfig",
        ],
    );
}

const SWITCH: [(&str, &str); 6] = [
    ("", "Only by a click"),
    ("grp:alt_shift_toggle", "Alt + Shift"),
    ("grp:ctrl_shift_toggle", "Ctrl + Shift"),
    ("grp:win_space_toggle", "Meta + Space"),
    ("grp:caps_toggle", "Caps Lock"),
    ("grp:toggle", "Right Alt"),
];
const CAPS: [(&str, &str); 5] = [
    ("", "Caps Lock"),
    ("caps:escape", "Escape"),
    ("caps:ctrl_modifier", "Ctrl"),
    ("caps:backspace", "Backspace"),
    ("caps:none", "Nothing"),
];

/// One of these options is used, or none.
fn option_of(options: &[String], of: &[(&str, &str)]) -> String {
    let known = |o: &&String| of.iter().any(|(id, _)| !id.is_empty() && id == o);
    options.iter().find(known).cloned().unwrap_or_default()
}

pub fn page() -> Result<Page, String> {
    let known = read(&std::fs::read_to_string(RULES).unwrap_or_default());
    let name = |id: &str| {
        known
            .iter()
            .find(|k| k.0 == id)
            .map_or(id, |k| &k.1)
            .to_owned()
    };
    let own = chosen();
    let mut rows: Vec<Row> = own
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let mut buttons = Vec::new();
            if n > 0 {
                buttons.push(Button::new("first", "Make first"));
            }
            if own.len() > 1 {
                buttons.push(Button::new("remove", "Remove"));
            }
            Row::item(
                format!("own:{id}"),
                name(id),
                "keyboard",
                if n == 0 { "First" } else { "" },
                n == 0,
                buttons,
            )
        })
        .collect();
    let mut offered = vec![(String::new(), "Choose…".to_owned())];
    offered.extend(known.iter().filter(|k| !own.contains(&k.0)).cloned());
    rows.push(Row::choice("add", "Add a language", "", offered));
    let options = split(&LAYOUT.or("Options", ""));
    if own.len() > 1 {
        rows.push(Row::choice(
            "switch",
            "Change with",
            option_of(&options, &SWITCH),
            SWITCH,
        ));
    }
    let repeat = KEYS.or("KeyRepeat", "repeat") != "nothing";
    let mut keys = vec![Row::switch("repeat", "Repeat a key that is held", repeat)];
    if repeat {
        keys.push(Row::slider(
            "delay",
            "Begin after",
            KEYS.number("RepeatDelay", 600.0),
            [150.0, 1500.0, 50.0],
            " ms",
        ));
        keys.push(Row::slider(
            "rate",
            "Per second",
            KEYS.number("RepeatRate", 25.0),
            [5.0, 60.0, 1.0],
            "",
        ));
    }
    keys.push(Row::choice(
        "NumLock",
        "Num Lock at sign-in",
        KEYS.or("NumLock", "2"),
        [("0", "On"), ("1", "Off"), ("2", "As it was")],
    ));
    keys.push(Row::choice(
        "caps",
        "Caps Lock works as",
        option_of(&options, &CAPS),
        CAPS,
    ));
    Ok(Page {
        sections: vec![
            Section::new("Languages", rows),
            Section::new("Keys", keys),
            Section::new(
                "",
                vec![Row::text("try", "Try it here", "", "Type something")],
            ),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let mut own = chosen();
    if let Some(id) = what.row.strip_prefix("own:") {
        let Some(at) = own.iter().position(|o| o == id) else {
            return unknown();
        };
        let this = own.remove(at);
        if what.action == "first" {
            own.insert(0, this);
        }
        if own.is_empty() {
            return Err("One language has to stay".to_owned());
        }
        write(&own)?;
        return done();
    }
    match what.row {
        "add" if what.value.is_empty() => {}
        // The keyboard has room for four at a time.
        "add" if own.len() >= 4 => return Err("There is room for four".to_owned()),
        "add" => {
            own.push(what.value.to_owned());
            write(&own)?;
        }
        "switch" | "caps" => {
            let of: &[(&str, &str)] = if what.row == "switch" { &SWITCH } else { &CAPS };
            let mut options = split(&LAYOUT.or("Options", ""));
            options.retain(|o| !of.iter().any(|(id, _)| id == o));
            if !what.value.is_empty() {
                options.push(what.value.to_owned());
            }
            LAYOUT.set("ResetOldOptions", "true")?;
            LAYOUT.set("Options", &options.join(","))?;
            // Without a list of its own, Plasma does not look at the options.
            write(&own)?;
        }
        "repeat" => KEYS.set("KeyRepeat", if what.on() { "repeat" } else { "nothing" })?,
        "delay" => KEYS.set("RepeatDelay", &format!("{:.0}", what.number()?))?,
        "rate" => KEYS.set("RepeatRate", &format!("{:.0}", what.number()?))?,
        "NumLock" => KEYS.set("NumLock", what.value)?,
        "try" => {}
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_their_variants() {
        let rules = "! model\n  pc105 Generic\n\n! layout\n  us English (US)\n  in Indian\n! variant\n  tam in: Tamil (TamilNet '99)\n! option\n  grp Switching\n";
        let all = read(rules);
        assert_eq!(all.len(), 3);
        assert!(all.contains(&("in(tam)".to_owned(), "Tamil (TamilNet '99)".to_owned())));
    }

    #[test]
    fn an_option_of_a_kind_is_found() {
        let options = split("caps:escape,grp:toggle,compose:ralt");
        assert_eq!(option_of(&options, &SWITCH), "grp:toggle");
        assert_eq!(option_of(&options, &CAPS), "caps:escape");
        assert_eq!(option_of(&[], &CAPS), "");
    }
}
