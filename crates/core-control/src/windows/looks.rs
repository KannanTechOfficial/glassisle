// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Light and dark, glass, motion and the picture on the desktop.

use std::path::{Path, PathBuf};

use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETFONTSMOOTHING, SPI_SETCLIENTAREAANIMATION,
    SPI_SETDESKWALLPAPER, SPI_SETFONTSMOOTHING,
};

use super::tools::{Key, exchange, parameter, set_parameter, set_parameter_as_pointer, tell, wide};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const THEME: Key = Key(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const DESKTOP: Key = Key(r"Control Panel\Desktop");
const DWM: Key = Key(r"Software\Microsoft\Windows\DWM");

fn pictures() -> Vec<(String, String)> {
    let mut folders: Vec<PathBuf> = Vec::new();
    if let Ok(home) = std::env::var("USERPROFILE") {
        folders.extend(["Pictures", r"OneDrive\Pictures"].map(|p| Path::new(&home).join(p)));
    }
    if let Ok(root) = std::env::var("SystemRoot") {
        let web = Path::new(&root).join("Web");
        for part in ["Wallpaper", "4K"] {
            let inner = std::fs::read_dir(web.join(part))
                .into_iter()
                .flatten()
                .flatten();
            folders.extend(inner.map(|f| f.path()).filter(|p| p.is_dir()));
        }
    }
    let mut all: Vec<PathBuf> = folders
        .iter()
        .flat_map(std::fs::read_dir)
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| {
            let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase());
            matches!(kind.as_deref(), Some("jpg" | "jpeg" | "png" | "bmp"))
        })
        .collect();
    all.sort();
    all.dedup();
    all.truncate(400);
    all.iter()
        .map(|p| {
            let name = p.file_stem().map(|n| n.to_string_lossy().into_owned());
            (p.to_string_lossy().into_owned(), name.unwrap_or_default())
        })
        .collect()
}

pub fn page() -> Result<Page, String> {
    let mode = |name: &str| {
        if THEME.is(name, true) {
            "light"
        } else {
            "dark"
        }
    };
    let ways = [("light", "Light"), ("dark", "Dark")];
    let picture = DESKTOP.text("WallPaper");
    let mut all = pictures();
    if picture.is_empty() {
        all.insert(0, (String::new(), "Choose…".to_owned()));
    }
    Ok(Page {
        sections: vec![
            Section::new(
                "Colours",
                vec![
                    Row::choice(
                        "SystemUsesLightTheme",
                        "Windows",
                        mode("SystemUsesLightTheme"),
                        ways,
                    ),
                    Row::choice(
                        "AppsUseLightTheme",
                        "Programs",
                        mode("AppsUseLightTheme"),
                        ways,
                    ),
                    Row::switch(
                        "accent",
                        "Accent of the wallpaper",
                        DESKTOP.is("AutoColorization", false),
                    ),
                    Row::switch(
                        "titles",
                        "Accent on titles and borders",
                        DWM.is("ColorPrevalence", false),
                    ),
                    Row::switch("glass", "Glass", THEME.is("EnableTransparency", true)),
                ],
            )
            .note("GlassIsle follows them: light makes it white, dark makes it black"),
            Section::new(
                "Desktop",
                vec![
                    Row::choice("wallpaper", "Picture", picture, all),
                    Row::text("wallpaper-file", "Another picture", "", r"C:\…\picture.jpg"),
                ],
            ),
            Section::new(
                "Motion and letters",
                vec![
                    Row::switch(
                        "motion",
                        "Animations",
                        parameter(SPI_GETCLIENTAREAANIMATION) != 0,
                    ),
                    Row::switch(
                        "smooth",
                        "Smooth letters",
                        parameter(SPI_GETFONTSMOOTHING) != 0,
                    ),
                ],
            ),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let on = u32::from(what.on());
    match what.row {
        key @ ("SystemUsesLightTheme" | "AppsUseLightTheme") => {
            THEME.set_number(key, u32::from(what.value == "light"))?;
            tell("ImmersiveColorSet");
        }
        "glass" => {
            THEME.set_number("EnableTransparency", on)?;
            tell("ImmersiveColorSet");
        }
        "accent" => {
            DESKTOP.set_number("AutoColorization", on)?;
            tell("ImmersiveColorSet");
        }
        "titles" => {
            DWM.set_number("ColorPrevalence", on)?;
            tell("ImmersiveColorSet");
        }
        "wallpaper" if what.value.is_empty() => {}
        "wallpaper" | "wallpaper-file" => {
            let path = what.value.trim().trim_matches('"');
            if !Path::new(path).is_file() {
                return Err("There is no such picture".to_owned());
            }
            let mut path = wide(path);
            // SAFETY: this parameter wants a text that ends with a zero.
            unsafe { exchange(SPI_SETDESKWALLPAPER, 0, path.as_mut_ptr(), true)? };
        }
        "motion" => set_parameter_as_pointer(SPI_SETCLIENTAREAANIMATION, on)?,
        "smooth" => set_parameter(SPI_SETFONTSMOOTHING, on)?,
        _ => return unknown(),
    }
    done()
}
