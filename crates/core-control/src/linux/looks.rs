// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Colours, icons, pointer, letters and the picture on the desktop.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::tools::{Bus, Object, Settings, ask, data_dirs, entry, home};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const GENERAL: Settings = Settings("kdeglobals", &["General"]);
const KDE: Settings = Settings("kdeglobals", &["KDE"]);
const ICONS: Settings = Settings("kdeglobals", &["Icons"]);
const POINTER: Settings = Settings("kcminputrc", &["Mouse"]);
const CHANGE_ICONS: &str = "/usr/lib/x86_64-linux-gnu/libexec/plasma-changeicons";

const ACCENTS: [(&str, &str); 10] = [
    ("", "Of the colours"),
    ("wallpaper", "Of the wallpaper"),
    ("#3daee9", "Blue"),
    ("#1abc9c", "Teal"),
    ("#2ecc71", "Green"),
    ("#f1c40f", "Yellow"),
    ("#e67e22", "Orange"),
    ("#e74c3c", "Red"),
    ("#e84393", "Pink"),
    ("#9b59b6", "Purple"),
];

/// Folders with a theme file, by their name.
fn themes(pointers: bool) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    let mut roots = vec![home().join(".icons")];
    roots.extend(data_dirs().iter().map(|d| d.join("icons")));
    for dir in roots.iter().flat_map(std::fs::read_dir).flatten().flatten() {
        let path = dir.path();
        let id = dir.file_name().to_string_lossy().into_owned();
        let Ok(text) = std::fs::read_to_string(path.join("index.theme")) else {
            continue;
        };
        let get = |key: &str| entry(&text, "Icon Theme", key);
        if get("Hidden").as_deref() == Some("true") || id == "hicolor" || id == "default" {
            continue;
        }
        let fits = if pointers {
            path.join("cursors").is_dir()
        } else {
            get("Directories").is_some_and(|d| !d.is_empty())
        };
        if fits {
            all.entry(id.clone())
                .or_insert_with(|| get("Name").unwrap_or(id));
        }
    }
    all
}

fn schemes() -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for dir in data_dirs() {
        for file in std::fs::read_dir(dir.join("color-schemes"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = file.path();
            let (Some(id), Ok(text)) = (path.file_stem(), std::fs::read_to_string(&path)) else {
                continue;
            };
            let id = id.to_string_lossy().into_owned();
            let name = entry(&text, "General", "Name").unwrap_or_else(|| id.clone());
            all.entry(id).or_insert(name);
        }
    }
    all
}

fn pictures() -> Vec<(String, String)> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut folders = vec![home().join("Pictures"), home().join("Pictures/Wallpapers")];
    folders.extend(data_dirs().iter().map(|d| d.join("wallpapers")));
    for path in folders
        .iter()
        .flat_map(std::fs::read_dir)
        .flatten()
        .flatten()
        .map(|f| f.path())
    {
        let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let picture = matches!(
            kind.as_deref(),
            Some("jpg" | "jpeg" | "png" | "webp" | "avif" | "jxl")
        );
        if picture || path.join("contents/images").is_dir() {
            all.push(path);
        }
    }
    all.sort();
    all.dedup();
    all.truncate(400);
    let name = |p: &PathBuf| {
        p.file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    all.iter()
        .map(|p| (p.to_string_lossy().into_owned(), name(p)))
        .collect()
}

fn wallpaper() -> String {
    let script = "const d = desktops().filter(d => d.screen >= 0)[0] || desktops()[0]; d.currentConfigGroup = ['Wallpaper', d.wallpaperPlugin, 'General']; print(d.readConfig('Image'));";
    let said = Object(
        Bus::User,
        "org.kde.plasmashell",
        "/PlasmaShell",
        "org.kde.PlasmaShell",
    )
    .call("evaluateScript", &["s", script])
    .unwrap_or_default();
    let path = said
        .get(0)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    path.strip_prefix("file://")
        .unwrap_or(path)
        .trim_end_matches('/')
        .to_owned()
}

/// `Noto Sans,10,-1,5,…`: the name and the size.
fn font(said: &str) -> (String, f64) {
    let mut parts = said.split(',');
    let name = parts.next().unwrap_or_default().to_owned();
    (
        name,
        parts.next().and_then(|s| s.parse().ok()).unwrap_or(10.0),
    )
}
fn with_font(said: &str, name: &str, size: f64) -> String {
    let rest: Vec<&str> = said.split(',').skip(2).collect();
    let rest = if rest.is_empty() {
        "-1,5,400,0,0,0,0,0,0,0,0,0,0,1".to_owned()
    } else {
        rest.join(",")
    };
    format!("{name},{size},{rest}")
}
const USUAL_FONT: &str = "Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";
/// Every kind of letter that goes along with the usual one.
const FONTS: [&str; 3] = ["font", "menuFont", "toolBarFont"];

fn families() -> Vec<String> {
    let said = ask("fc-list", &[":lang=en", "-f", "%{family[0]}\n"]).unwrap_or_default();
    let mut all: Vec<String> = said.lines().map(str::to_owned).collect();
    all.sort();
    all.dedup();
    all
}

pub fn page() -> Result<Page, String> {
    let accent = if GENERAL.is("accentColorFromWallpaper", false) {
        "wallpaper".to_owned()
    } else {
        GENERAL
            .get("AccentColor")
            .and_then(|c| hex(&c))
            .unwrap_or_default()
    };
    let (family, size) = font(&GENERAL.or("font", USUAL_FONT));
    let speed = KDE.number("AnimationDurationFactor", 1.0);
    let mut pictures = pictures();
    let picture = wallpaper();
    if picture.is_empty() {
        pictures.insert(0, (String::new(), "Choose…".to_owned()));
    }
    Ok(Page {
        sections: vec![
            Section::new(
                "Colours",
                vec![
                    Row::choice(
                        "scheme",
                        "Colours",
                        GENERAL.or("ColorScheme", "BreezeLight"),
                        schemes(),
                    ),
                    Row::choice("accent", "Accent", accent, ACCENTS),
                ],
            )
            .note("GlassIsle follows them: a light one makes it white, a dark one black"),
            Section::new(
                "Desktop",
                vec![
                    Row::choice("wallpaper", "Picture", picture, pictures),
                    Row::text(
                        "wallpaper-file",
                        "Another picture",
                        "",
                        "/home/…/picture.jpg",
                    ),
                ],
            ),
            Section::new(
                "Icons and pointer",
                vec![
                    Row::choice("icons", "Icons", ICONS.or("Theme", "breeze"), themes(false)),
                    Row::choice(
                        "pointer",
                        "Pointer",
                        POINTER.or("cursorTheme", "breeze_cursors"),
                        themes(true),
                    ),
                    Row::choice(
                        "pointer-size",
                        "Size of the pointer",
                        POINTER.or("cursorSize", "24"),
                        [
                            ("24", "Usual"),
                            ("32", "Large"),
                            ("48", "Very large"),
                            ("64", "Huge"),
                        ],
                    ),
                ],
            ),
            Section::new(
                "Letters",
                vec![
                    Row::choice(
                        "font",
                        "Font",
                        family,
                        families().into_iter().map(|f| (f.clone(), f)),
                    ),
                    Row::slider("font-size", "Size", size, [7.0, 20.0, 1.0], ""),
                ],
            )
            .note("Programs take it when they are opened the next time"),
            Section::new(
                "Motion",
                vec![Row::choice(
                    "motion",
                    "Animations",
                    speed.to_string(),
                    [
                        ("0", "Off"),
                        ("0.25", "Very fast"),
                        ("0.5", "Fast"),
                        ("0.75", "A little faster"),
                        ("1", "Usual"),
                        ("2", "Slow"),
                    ],
                )],
            ),
        ],
        live: false,
    })
}

/// `61,174,233` or `#3daee9`.
fn hex(color: &str) -> Option<String> {
    if color.starts_with('#') {
        return Some(color.to_lowercase());
    }
    let parts: Vec<u8> = color
        .split(',')
        .take(3)
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [r, g, b] = parts.as_slice() else {
        return None;
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

pub fn act(what: &Use) -> Done {
    let fonts = |name: Option<&str>, size: Option<f64>| -> Result<(), String> {
        for key in FONTS {
            let was = GENERAL.or(key, &GENERAL.or("font", USUAL_FONT));
            let (family, points) = font(&was);
            GENERAL.set(
                key,
                &with_font(&was, name.unwrap_or(&family), size.unwrap_or(points)),
            )?;
        }
        Ok(())
    };
    match what.row {
        "scheme" => drop(ask("plasma-apply-colorscheme", &[what.value])?),
        "accent" => match what.value {
            "wallpaper" => {
                GENERAL.set("accentColorFromWallpaper", "true")?;
                // Plasma works it out when the picture is set.
                let picture = wallpaper();
                if !picture.is_empty() {
                    ask("plasma-apply-wallpaperimage", &[&picture])?;
                }
            }
            "" => {
                GENERAL.set("accentColorFromWallpaper", "false")?;
                GENERAL.remove("AccentColor")?;
                ask(
                    "plasma-apply-colorscheme",
                    &[&GENERAL.or("ColorScheme", "BreezeLight")],
                )?;
            }
            color => {
                GENERAL.set("accentColorFromWallpaper", "false")?;
                ask("plasma-apply-colorscheme", &["--accent-color", color])?;
            }
        },
        "wallpaper" if what.value.is_empty() => {}
        "wallpaper" | "wallpaper-file" => {
            let path = what.value.trim();
            if !std::path::Path::new(path).exists() {
                return Err("There is no such picture".to_owned());
            }
            ask("plasma-apply-wallpaperimage", &[path])?;
        }
        "icons" => drop(ask(CHANGE_ICONS, &[what.value])?),
        "pointer" => drop(ask("plasma-apply-cursortheme", &[what.value])?),
        "pointer-size" => {
            let theme = POINTER.or("cursorTheme", "breeze_cursors");
            ask("plasma-apply-cursortheme", &["--size", what.value, &theme])?;
        }
        "font" => fonts(Some(what.value), None)?,
        "font-size" => fonts(None, Some(what.number()?.round()))?,
        "motion" => KDE.set("AnimationDurationFactor", what.value)?,
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_keeps_everything_else() {
        let was = "Noto Sans,10,-1,5,700,0";
        assert_eq!(font(was), ("Noto Sans".to_owned(), 10.0));
        assert_eq!(with_font(was, "Inter", 12.0), "Inter,12,-1,5,700,0");
    }

    #[test]
    fn colours_are_read_both_ways() {
        assert_eq!(hex("61,174,233").as_deref(), Some("#3daee9"));
        assert_eq!(hex("#3DAEE9").as_deref(), Some("#3daee9"));
        assert_eq!(hex("blue"), None);
    }
}
