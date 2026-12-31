// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! How windows behave, the virtual desktops, and the corners of the screen.

use super::tools::{Bus, Object, Settings, tell_kwin};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const WINDOWS: Settings = Settings("kwinrc", &["Windows"]);
const PLUGINS: Settings = Settings("kwinrc", &["Plugins"]);
const EDGES: Settings = Settings("kwinrc", &["ElectricBorders"]);
const DESKTOPS: Object = Object(
    Bus::User,
    "org.kde.KWin",
    "/VirtualDesktopManager",
    "org.kde.KWin.VirtualDesktopManager",
);

/// Corners that open an effect have it written with the effect, the others with the corner.
const CORNERS: [(&str, &str, &str); 4] = [
    ("TopLeft", "Top left", "7"),
    ("TopRight", "Top right", "1"),
    ("BottomLeft", "Bottom left", "5"),
    ("BottomRight", "Bottom right", "3"),
];
const DEEDS: [(&str, &str); 6] = [
    ("None", "Nothing"),
    ("Overview", "All windows"),
    ("Grid", "All desktops"),
    ("ShowDesktop", "Show the desktop"),
    ("LockScreen", "Lock the screen"),
    ("KRunner", "Search"),
];
const OVERVIEW: Settings = Settings("kwinrc", &["Effect-overview"]);

fn desktops() -> Vec<(String, String)> {
    let all = DESKTOPS.get("desktops").unwrap_or_default();
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some((
                d.get(1)?.as_str()?.to_owned(),
                d.get(2)?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn has(list: &str, number: &str) -> bool {
    list.split(',').any(|n| n.trim() == number)
}
fn corner(key: &str, number: &str) -> String {
    // KWin opens the overview at the top left if nothing is said about it.
    if has(&OVERVIEW.or("BorderActivate", "7"), number) {
        return "Overview".to_owned();
    }
    if has(&OVERVIEW.or("GridBorderActivate", ""), number) {
        return "Grid".to_owned();
    }
    let deed = EDGES.or(key, "None");
    if deed == "Overview" {
        "None".to_owned()
    } else {
        deed
    }
}

pub fn page() -> Result<Page, String> {
    let all = desktops();
    let mut rows: Vec<Row> = all
        .iter()
        .map(|(id, name)| {
            let mut buttons = vec![Button::new("rename", "Rename").ask("Name", false)];
            if all.len() > 1 {
                buttons.push(Button::new("remove", "Remove"));
            }
            Row::item(format!("desktop:{id}"), name, "desktop", "", false, buttons)
        })
        .collect();
    rows.push(Row::item(
        "new",
        "Another desktop",
        "add",
        "",
        false,
        vec![Button::new("add", "Add").main()],
    ));
    let corners = CORNERS
        .iter()
        .map(|(key, label, number)| {
            Row::choice(format!("corner:{key}"), *label, corner(key, number), DEEDS)
        })
        .collect();
    Ok(Page {
        sections: vec![
            Section::new(
                "Windows",
                vec![
                    Row::choice(
                        "FocusPolicy",
                        "A window comes to the front",
                        WINDOWS.or("FocusPolicy", "ClickToFocus"),
                        [
                            ("ClickToFocus", "By a click"),
                            ("FocusFollowsMouse", "Under the pointer"),
                        ],
                    ),
                    Row::choice(
                        "Placement",
                        "New windows open",
                        WINDOWS.or("Placement", "Centered"),
                        [
                            ("Centered", "In the middle"),
                            ("Smart", "Where there is room"),
                            ("UnderMouse", "Under the pointer"),
                            ("Maximizing", "As large as the screen"),
                        ],
                    ),
                    Row::choice(
                        "TitlebarDoubleClickCommand",
                        "Two clicks on the title",
                        WINDOWS.or("TitlebarDoubleClickCommand", "Maximize"),
                        [
                            ("Maximize", "Maximise"),
                            ("Minimize", "Minimise"),
                            ("Shade", "Roll up"),
                            ("Nothing", "Nothing"),
                        ],
                    ),
                    Row::switch(
                        "ElectricBorderTiling",
                        "Half the screen when dragged to the side",
                        WINDOWS.is("ElectricBorderTiling", true),
                    ),
                    Row::switch(
                        "ElectricBorderMaximize",
                        "Maximise when dragged to the top",
                        WINDOWS.is("ElectricBorderMaximize", true),
                    ),
                ],
            ),
            Section::new(
                "Effects",
                vec![
                    Row::switch(
                        "plugin:blurEnabled",
                        "Blur behind glass",
                        PLUGINS.is("blurEnabled", true),
                    ),
                    Row::switch(
                        "plugin:wobblywindowsEnabled",
                        "Wobbly windows",
                        PLUGINS.is("wobblywindowsEnabled", false),
                    ),
                    Row::switch(
                        "plugin:diminactiveEnabled",
                        "Darken windows behind",
                        PLUGINS.is("diminactiveEnabled", false),
                    ),
                    Row::switch(
                        "plugin:translucencyEnabled",
                        "See through a window that is moved",
                        PLUGINS.is("translucencyEnabled", false),
                    ),
                ],
            ),
            Section::new("Desktops", rows),
            Section::new("Corners of the screen", corners)
                .note("When the pointer is pushed into one"),
        ],
        live: false,
    })
}

/// The list with that number, or without it.
fn list(was: &str, number: &str, with: bool) -> String {
    // 9 is no corner: an empty list would mean the usual one.
    let mut all: Vec<&str> = was
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty() && *n != number && *n != "9")
        .collect();
    if with {
        all.push(number);
    }
    if all.is_empty() {
        "9".to_owned()
    } else {
        all.join(",")
    }
}

pub fn act(what: &Use) -> Done {
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("new", _) => {
            let count = desktops().len();
            DESKTOPS.call(
                "createDesktop",
                &["us", &count.to_string(), &format!("Desktop {}", count + 1)],
            )?;
            return done();
        }
        ("desktop", id) => {
            if what.action == "remove" {
                DESKTOPS.call("removeDesktop", &["s", id])?;
            } else {
                DESKTOPS.call("setDesktopName", &["ss", id, what.value.trim()])?;
            }
            return done();
        }
        ("corner", key) => {
            let Some((_, _, number)) = CORNERS.iter().find(|c| c.0 == key) else {
                return unknown();
            };
            let effect = |key: &str, usual: &str, deed: &str| {
                OVERVIEW.set(
                    key,
                    &list(&OVERVIEW.or(key, usual), number, what.value == deed),
                )
            };
            effect("BorderActivate", "7", "Overview")?;
            effect("GridBorderActivate", "", "Grid")?;
            let own = if ["Overview", "Grid"].contains(&what.value) {
                "None"
            } else {
                what.value
            };
            EDGES.set(key, own)?;
        }
        ("plugin", key)
            if [
                "blurEnabled",
                "wobblywindowsEnabled",
                "diminactiveEnabled",
                "translucencyEnabled",
            ]
            .contains(&key) =>
        {
            PLUGINS.set(key, what.value)?;
        }
        (
            key @ ("FocusPolicy"
            | "Placement"
            | "TitlebarDoubleClickCommand"
            | "ElectricBorderTiling"
            | "ElectricBorderMaximize"),
            _,
        ) => {
            WINDOWS.set(key, what.value)?;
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
    fn a_corner_is_taken_and_left() {
        assert_eq!(list("7", "3", true), "7,3");
        assert_eq!(list("7,3", "7", false), "3");
        assert_eq!(list("7", "7", false), "9");
        assert_eq!(list("9", "1", true), "1");
        assert!(has("7, 3", "3") && !has("13", "3"));
    }
}
