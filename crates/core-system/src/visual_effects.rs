// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Windows visual effects ("System Properties > Performance Options").
//!
//! Values are read live every time - the page always shows the machine's
//! actual state, never a cached copy. What Windows has a call for goes through
//! that call (`SystemParametersInfo`), which applies and saves it; the rest are
//! registry values of Explorer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One toggle from the Performance Options dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualEffect {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub enabled: bool,
}

/// The whole page state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualEffectsState {
    /// 0 = let Windows choose, 1 = best appearance, 2 = best performance,
    /// 3 = custom (any individual toggle changed).
    pub mode: u32,
    pub effects: Vec<VisualEffect>,
    /// There is an [`Original`] to go back to. Set by the app, which keeps it.
    pub restorable: bool,
}

/// How everything was before the first change, exactly: `None` stands for a
/// registry value that didn't exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Original {
    mode: Option<u32>,
    effects: BTreeMap<String, Option<u32>>,
}

#[cfg(windows)]
/// What Windows switches itself when it is asked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    WindowAnimation,
    ClientAnimation,
    Menus,
    ComboBoxes,
    ListBoxes,
    Tooltips,
    DragFull,
    FontSmoothing,
}

#[cfg(windows)]
/// Where an effect is stored.
#[derive(Clone, Copy)]
enum Source {
    /// One of the system parameters.
    System(Setting),
    /// Explorer Advanced dword where 1 means enabled.
    Explorer { value: &'static str },
    /// Explorer Advanced dword where 1 means disabled.
    ExplorerInverted { value: &'static str },
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`.
    Personalize { value: &'static str },
    /// `HKCU\Software\Microsoft\Windows\DWM`, on unless it says 0.
    Dwm { value: &'static str },
}

#[cfg(windows)]
struct EffectDef {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    source: Source,
}

#[cfg(windows)]
const DWM: &str = r"Software\Microsoft\Windows\DWM";
#[cfg(windows)]
const EXPLORER_ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
#[cfg(windows)]
const VISUAL_EFFECTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects";
#[cfg(windows)]
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[cfg(windows)]
/// Curated set of documented Performance Options toggles.
const EFFECTS: &[EffectDef] = &[
    EffectDef {
        id: "animate-windows",
        label: "Animate windows when minimizing and maximizing",
        description: "The classic minimize/maximize animation.",
        source: Source::System(Setting::WindowAnimation),
    },
    EffectDef {
        id: "animate-controls",
        label: "Animate controls and elements inside windows",
        description: "Fades and slides inside dialogs and menus.",
        source: Source::System(Setting::ClientAnimation),
    },
    EffectDef {
        id: "fade-menus",
        label: "Fade or slide menus into view",
        description: "Menus slide or fade in instead of appearing instantly.",
        source: Source::System(Setting::Menus),
    },
    EffectDef {
        id: "slide-combo",
        label: "Slide open combo boxes",
        description: "Drop-down lists slide open.",
        source: Source::System(Setting::ComboBoxes),
    },
    EffectDef {
        id: "smooth-scroll",
        label: "Smooth-scroll list boxes",
        description: "Scrolls lists smoothly instead of jumping.",
        source: Source::System(Setting::ListBoxes),
    },
    EffectDef {
        id: "fade-tooltips",
        label: "Fade or slide ToolTips into view",
        description: "Tooltips fade in.",
        source: Source::System(Setting::Tooltips),
    },
    EffectDef {
        id: "drag-full-windows",
        label: "Show window contents while dragging",
        description: "Windows show their content while you move them.",
        source: Source::System(Setting::DragFull),
    },
    EffectDef {
        id: "font-smoothing",
        label: "Smooth edges of screen fonts",
        description: "ClearType anti-aliasing for text.",
        source: Source::System(Setting::FontSmoothing),
    },
    EffectDef {
        id: "thumbnails",
        label: "Show thumbnails instead of icons",
        description: "Files show a preview thumbnail when possible.",
        source: Source::ExplorerInverted { value: "IconsOnly" },
    },
    EffectDef {
        id: "icon-label-shadows",
        label: "Use drop shadows for icon labels on the desktop",
        description: "Desktop labels get a shadow for readability.",
        source: Source::Explorer {
            value: "ListviewShadow",
        },
    },
    EffectDef {
        id: "peek",
        label: "Enable Peek",
        description: "Preview windows by hovering the taskbar.",
        source: Source::Dwm {
            value: "EnableAeroPeek",
        },
    },
    EffectDef {
        id: "taskbar-animations",
        label: "Animations in the taskbar",
        description: "Taskbar buttons animate when they change.",
        source: Source::Explorer {
            value: "TaskbarAnimations",
        },
    },
    EffectDef {
        id: "transparency",
        label: "Transparency effects",
        description: "Acrylic and translucent surfaces across Windows.",
        source: Source::Personalize {
            value: "EnableTransparency",
        },
    },
];

/// Reads the live state from the registry.
pub fn read() -> VisualEffectsState {
    #[cfg(windows)]
    {
        registry::read()
    }
    #[cfg(not(windows))]
    {
        plasma::read()
    }
}

/// Applies a preset (`0` Windows' choice, `1` best appearance, `2` best
/// performance) or `3` custom.
pub fn set_mode(mode: u32) -> Result<VisualEffectsState, String> {
    #[cfg(windows)]
    {
        registry::set_mode(mode)?;
        Ok(read())
    }
    #[cfg(not(windows))]
    {
        plasma::set_mode(mode)?;
        Ok(read())
    }
}

/// Everything as it is now, to go back to with [`restore`].
pub fn original() -> Original {
    #[cfg(windows)]
    {
        registry::original()
    }
    #[cfg(not(windows))]
    {
        plasma::original()
    }
}

/// Puts back what [`original`] has noted.
pub fn restore(original: &Original) -> Result<VisualEffectsState, String> {
    #[cfg(windows)]
    {
        registry::restore(original)?;
        Ok(read())
    }
    #[cfg(not(windows))]
    {
        plasma::restore(original)?;
        Ok(read())
    }
}

/// Flips one effect and marks the configuration as custom.
pub fn set_effect(id: &str, enabled: bool) -> Result<VisualEffectsState, String> {
    #[cfg(windows)]
    {
        registry::set_effect(id, enabled)?;
        Ok(read())
    }
    #[cfg(not(windows))]
    {
        plasma::set_effect(id, enabled)?;
        Ok(read())
    }
}

/// The same on Plasma: the effects of KWin and the settings of KDE.
#[cfg(not(windows))]
mod plasma {
    use super::{Original, VisualEffect, VisualEffectsState};
    use crate::os::{hidden_command, plasma as get};
    use std::collections::BTreeMap;

    enum Source {
        /// Effects of KWin that are switched together, and whether they are on
        /// when nothing is set.
        Kwin(&'static [&'static str], bool),
        /// A value of `kdeglobals`, and how it is written when it is on and off.
        Kde(&'static str, &'static str, [&'static str; 2]),
    }

    /// Id, label, description and where it is.
    type Effect = (&'static str, &'static str, &'static str, Source);

    const EFFECTS: &[Effect] = &[
        (
            "animations",
            "Animate controls and elements inside windows",
            "Fades and slides inside dialogs and menus.",
            Source::Kde("KDE", "AnimationDurationFactor", ["1", "0"]),
        ),
        (
            "animate-windows",
            "Animate windows when opening and closing",
            "Windows glide or grow into view.",
            Source::Kwin(&["glide", "scale", "fade"], true),
        ),
        (
            "minimize",
            "Animate windows when minimizing",
            "Windows shrink into the bar.",
            Source::Kwin(&["magiclamp", "squash"], true),
        ),
        (
            "fade-menus",
            "Fade or slide menus into view",
            "Menus fade in instead of appearing instantly.",
            Source::Kwin(&["fadingpopups"], true),
        ),
        (
            "slide-popups",
            "Slide panels and notifications into view",
            "What belongs to an edge of the screen slides out of it.",
            Source::Kwin(&["slidingpopups", "slidingnotifications"], true),
        ),
        (
            "desktops",
            "Slide between virtual desktops",
            "Changing the desktop moves its windows.",
            Source::Kwin(&["slide"], true),
        ),
        (
            "dialogs",
            "Dim the window behind a dialog",
            "The window a dialog belongs to steps back.",
            Source::Kwin(&["dialogparent"], true),
        ),
        (
            "transparency",
            "Transparency effects",
            "Blurs what lies behind translucent surfaces.",
            Source::Kwin(&["blur"], true),
        ),
        (
            "wobbly",
            "Wobbly windows",
            "Windows bend while you move them.",
            Source::Kwin(&["wobblywindows"], false),
        ),
        (
            "translucent-moving",
            "Make windows translucent while dragging",
            "You see what lies below while you move a window.",
            Source::Kwin(&["translucency"], false),
        ),
        (
            "font-smoothing",
            "Smooth edges of screen fonts",
            "Anti-aliasing for text.",
            Source::Kde("General", "XftAntialias", ["true", "false"]),
        ),
    ];

    /// Of those effects that do the same, only one is meant to be on.
    fn usual(name: &str) -> bool {
        !matches!(
            name,
            "glide" | "fade" | "magiclamp" | "wobblywindows" | "translucency"
        )
    }

    fn kwin(name: &str) -> Option<bool> {
        get("kwinrc", &["Plugins"], &format!("{name}Enabled")).map(|value| value == "true")
    }

    fn is_on(source: &Source) -> bool {
        match source {
            Source::Kwin(names, _) => names
                .iter()
                .any(|name| kwin(name).unwrap_or_else(|| usual(name))),
            Source::Kde(group, key, [_, off]) => {
                get("kdeglobals", &[group], key).is_none_or(|value| value != *off)
            }
        }
    }

    pub fn read() -> VisualEffectsState {
        let effects: Vec<VisualEffect> = EFFECTS
            .iter()
            .map(|(id, label, description, source)| VisualEffect {
                id,
                label,
                description,
                enabled: is_on(source),
            })
            .collect();
        let is = |wanted: fn(&Source) -> bool| {
            effects
                .iter()
                .zip(EFFECTS)
                .all(|(effect, def)| effect.enabled == wanted(&def.3))
        };
        let mode = if is(|_| false) {
            2
        } else if is(standard) {
            1
        } else {
            3
        };
        VisualEffectsState {
            mode,
            effects,
            restorable: false,
        }
    }

    /// Whether it is on where nobody changed anything.
    fn standard(source: &Source) -> bool {
        match source {
            Source::Kwin(_, on) => *on,
            Source::Kde(..) => true,
        }
    }

    fn write(file: &str, group: &str, key: &str, value: Option<&str>) -> Result<(), String> {
        let mut command = hidden_command("kwriteconfig6");
        command.args(["--notify", "--file", file, "--group", group, "--key", key]);
        match value {
            Some(value) => command.arg(value),
            None => command.arg("--delete"),
        };
        match command.status() {
            Ok(status) if status.success() => Ok(()),
            Ok(_) => Err("KDE did not take the setting".to_owned()),
            Err(error) => Err(format!("The settings of KDE were not found: {error}")),
        }
    }

    /// KWin loads and unloads the effect at once.
    fn tell(name: &str, on: bool) {
        let _ = hidden_command("busctl")
            .args([
                "--user",
                "call",
                "org.kde.KWin",
                "/Effects",
                "org.kde.kwin.Effects",
                if on { "loadEffect" } else { "unloadEffect" },
                "s",
                name,
            ])
            .output();
    }

    fn put(source: &Source, on: bool) -> Result<(), String> {
        match source {
            Source::Kwin(names, _) => {
                if on == is_on(source) {
                    return Ok(());
                }
                for name in *names {
                    // On: the one that is meant to be. Off: every one of them.
                    let on = on && (usual(name) || names.len() == 1);
                    write(
                        "kwinrc",
                        "Plugins",
                        &format!("{name}Enabled"),
                        Some(if on { "true" } else { "false" }),
                    )?;
                    tell(name, on);
                }
                Ok(())
            }
            Source::Kde(group, key, [yes, no]) => {
                if on == is_on(source) {
                    return Ok(());
                }
                write("kdeglobals", group, key, Some(if on { yes } else { no }))
            }
        }
    }

    pub fn set_effect(id: &str, on: bool) -> Result<(), String> {
        let effect = EFFECTS
            .iter()
            .find(|effect| effect.0 == id)
            .ok_or_else(|| format!("unknown effect: {id}"))?;
        put(&effect.3, on)
    }

    pub fn set_mode(mode: u32) -> Result<(), String> {
        // Custom keeps everything as it is.
        if mode == 3 {
            return Ok(());
        }
        EFFECTS
            .iter()
            .try_for_each(|effect| put(&effect.3, mode != 2 && standard(&effect.3)))
    }

    /// Each value under file, group and key. A number is all that fits, so the
    /// speed of animations is kept in thousandths.
    pub fn original() -> Original {
        let mut effects = BTreeMap::new();
        for effect in EFFECTS {
            match &effect.3 {
                Source::Kwin(names, _) => {
                    for name in *names {
                        effects.insert(format!("kwin/{name}"), kwin(name).map(u32::from));
                    }
                }
                Source::Kde(group, key, _) => {
                    let value = get("kdeglobals", &[group], key).and_then(|value| match &*value {
                        "true" => Some(1),
                        "false" => Some(0),
                        number => number.parse::<f64>().ok().map(|n| (n * 1000.0) as u32),
                    });
                    effects.insert(format!("kde/{group}/{key}"), value);
                }
            }
        }
        Original {
            mode: None,
            effects,
        }
    }

    pub fn restore(original: &Original) -> Result<(), String> {
        for (place, value) in &original.effects {
            if let Some(name) = place.strip_prefix("kwin/") {
                let text = value.map(|value| if value == 0 { "false" } else { "true" });
                write("kwinrc", "Plugins", &format!("{name}Enabled"), text)?;
                tell(name, value.map_or_else(|| usual(name), |value| value != 0));
            } else if let Some((group, key)) = place
                .strip_prefix("kde/")
                .and_then(|place| place.split_once('/'))
            {
                let text = value.map(|value| match (key, value) {
                    ("XftAntialias", 0) => "false".to_owned(),
                    ("XftAntialias", _) => "true".to_owned(),
                    (_, value) => (f64::from(value) / 1000.0).to_string(),
                });
                write("kdeglobals", group, key, text.as_deref())?;
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_effect_has_its_own_name() {
            let mut ids: Vec<_> = EFFECTS.iter().map(|effect| effect.0).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), EFFECTS.len());
            // Whoever switches a group on gets something for it.
            for effect in EFFECTS {
                if let Source::Kwin(names, _) = effect.3 {
                    assert!(names.len() == 1 || names.iter().any(|name| usual(name)));
                }
            }
        }
    }
}

#[cfg(windows)]
mod registry {
    use super::{
        DWM, EFFECTS, EXPLORER_ADVANCED, EffectDef, Original, PERSONALIZE, Setting, Source,
        VISUAL_EFFECTS, VisualEffect, VisualEffectsState,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    fn user() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    fn read_dword(path: &str, name: &str) -> Option<u32> {
        user()
            .open_subkey(path)
            .ok()?
            .get_value::<u32, _>(name)
            .ok()
    }

    fn write_dword(path: &str, name: &str, value: Option<u32>) -> Result<(), String> {
        let result = match value {
            Some(value) => user()
                .create_subkey(path)
                .and_then(|(key, _)| key.set_value(name, &value)),
            None => match user().open_subkey_with_flags(path, winreg::enums::KEY_WRITE) {
                Ok(key) => key.delete_value(name),
                Err(error) => Err(error),
            },
        };
        match result {
            Err(error) if value.is_some() || error.kind() != std::io::ErrorKind::NotFound => {
                Err(error.to_string())
            }
            _ => Ok(()),
        }
    }

    // -- System parameters ----------------------------------------------------

    /// Reads a yes or no. `None` if Windows doesn't know it.
    fn ask(action: u32) -> Option<bool> {
        let mut on = 0i32;
        // SAFETY: these actions write one BOOL.
        let ok = unsafe { SystemParametersInfoW(action, 0, (&raw mut on).cast(), 0) };
        (ok != 0).then_some(on != 0)
    }

    /// Sets, applies and saves one parameter.
    fn tell(action: u32, number: u32, pointer: *mut core::ffi::c_void) -> Result<(), String> {
        // SAFETY: `pointer` is what the action asks for: a structure that
        // outlives the call, or a yes or no in the place of one.
        let ok = unsafe {
            SystemParametersInfoW(
                action,
                number,
                pointer,
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }

    fn animation(enabled: i32) -> ANIMATIONINFO {
        ANIMATIONINFO {
            cbSize: size_of::<ANIMATIONINFO>() as u32,
            iMinAnimate: enabled,
        }
    }

    fn read_setting(setting: Setting) -> Option<bool> {
        // One switch turns off all of these, whatever they say themselves.
        let shown = || ask(SPI_GETUIEFFECTS).unwrap_or(true);
        match setting {
            Setting::WindowAnimation => {
                let mut info = animation(0);
                // SAFETY: the structure has its size set and outlives the call.
                let ok = unsafe {
                    SystemParametersInfoW(SPI_GETANIMATION, info.cbSize, (&raw mut info).cast(), 0)
                };
                (ok != 0).then_some(info.iMinAnimate != 0)
            }
            Setting::DragFull => ask(SPI_GETDRAGFULLWINDOWS),
            Setting::FontSmoothing => ask(SPI_GETFONTSMOOTHING),
            Setting::ClientAnimation => ask(SPI_GETCLIENTAREAANIMATION),
            Setting::Menus => ask(SPI_GETMENUANIMATION).map(|on| on && shown()),
            Setting::ComboBoxes => ask(SPI_GETCOMBOBOXANIMATION).map(|on| on && shown()),
            Setting::ListBoxes => ask(SPI_GETLISTBOXSMOOTHSCROLLING).map(|on| on && shown()),
            Setting::Tooltips => ask(SPI_GETTOOLTIPANIMATION).map(|on| on && shown()),
        }
    }

    fn write_setting(setting: Setting, enabled: bool) -> Result<(), String> {
        let number = u32::from(enabled);
        // Newer parameters take the yes or no where others have a pointer.
        let yes = std::ptr::without_provenance_mut::<core::ffi::c_void>(number as usize);
        let effects = |actions: &[u32]| {
            if enabled && ask(SPI_GETUIEFFECTS) == Some(false) {
                // Versions before 1.5.3 switched this off by mistake.
                let on = std::ptr::without_provenance_mut(1);
                tell(SPI_SETUIEFFECTS, 0, on)?;
            }
            actions.iter().try_for_each(|action| tell(*action, 0, yes))
        };
        match setting {
            Setting::WindowAnimation => {
                let mut info = animation(number as i32);
                tell(SPI_SETANIMATION, info.cbSize, (&raw mut info).cast())
            }
            Setting::DragFull => tell(SPI_SETDRAGFULLWINDOWS, number, std::ptr::null_mut()),
            Setting::FontSmoothing => tell(SPI_SETFONTSMOOTHING, number, std::ptr::null_mut()),
            Setting::ClientAnimation => tell(SPI_SETCLIENTAREAANIMATION, 0, yes),
            Setting::Menus => effects(&[SPI_SETMENUANIMATION, SPI_SETMENUFADE]),
            Setting::ComboBoxes => effects(&[SPI_SETCOMBOBOXANIMATION]),
            Setting::ListBoxes => effects(&[SPI_SETLISTBOXSMOOTHSCROLLING]),
            Setting::Tooltips => effects(&[SPI_SETTOOLTIPANIMATION, SPI_SETTOOLTIPFADE]),
        }
    }

    // -- Effects --------------------------------------------------------------

    /// The value an effect has now, as `Original` keeps it.
    fn raw(effect: &EffectDef) -> Option<u32> {
        match effect.source {
            Source::System(setting) => read_setting(setting).map(u32::from),
            Source::Explorer { value } | Source::ExplorerInverted { value } => {
                read_dword(EXPLORER_ADVANCED, value)
            }
            Source::Personalize { value } => read_dword(PERSONALIZE, value),
            Source::Dwm { value } => read_dword(DWM, value),
        }
    }

    fn write_raw(effect: &EffectDef, value: Option<u32>) -> Result<(), String> {
        match effect.source {
            Source::System(setting) => {
                value.map_or(Ok(()), |value| write_setting(setting, value != 0))
            }
            Source::Explorer { value: name } | Source::ExplorerInverted { value: name } => {
                write_dword(EXPLORER_ADVANCED, name, value)
            }
            Source::Personalize { value: name } => write_dword(PERSONALIZE, name, value),
            Source::Dwm { value: name } => write_dword(DWM, name, value),
        }
    }

    fn is_enabled(effect: &EffectDef) -> bool {
        let raw = raw(effect);
        match effect.source {
            Source::Explorer { .. } => raw == Some(1),
            Source::ExplorerInverted { .. } => raw.unwrap_or(0) == 0,
            Source::System(_) | Source::Personalize { .. } | Source::Dwm { .. } => {
                raw.unwrap_or(1) != 0
            }
        }
    }

    fn write_effect(effect: &EffectDef, enabled: bool) -> Result<(), String> {
        let inverted = matches!(effect.source, Source::ExplorerInverted { .. });
        write_raw(effect, Some(u32::from(enabled != inverted)))
    }

    pub fn read() -> VisualEffectsState {
        VisualEffectsState {
            mode: read_dword(VISUAL_EFFECTS, "VisualFXSetting").unwrap_or(0),
            effects: EFFECTS
                .iter()
                .map(|effect| VisualEffect {
                    id: effect.id,
                    label: effect.label,
                    description: effect.description,
                    enabled: is_enabled(effect),
                })
                .collect(),
            restorable: false,
        }
    }

    pub fn original() -> Original {
        Original {
            mode: read_dword(VISUAL_EFFECTS, "VisualFXSetting"),
            effects: EFFECTS
                .iter()
                .map(|effect| (effect.id.to_owned(), raw(effect)))
                .collect(),
        }
    }

    pub fn restore(original: &Original) -> Result<(), String> {
        let result = all(|effect| match original.effects.get(effect.id) {
            Some(value) => write_raw(effect, *value),
            None => Ok(()),
        });
        write_dword(VISUAL_EFFECTS, "VisualFXSetting", original.mode)?;
        broadcast();
        result
    }

    /// Every effect gets its turn, even if one is refused; then the result
    /// says which.
    fn all(change: impl Fn(&EffectDef) -> Result<(), String>) -> Result<(), String> {
        let refused: Vec<&str> = EFFECTS
            .iter()
            .filter(|effect| change(effect).is_err())
            .map(|effect| effect.label)
            .collect();
        if refused.is_empty() {
            Ok(())
        } else {
            Err(format!("Windows refused to change: {}", refused.join(", ")))
        }
    }

    pub fn set_effect(id: &str, enabled: bool) -> Result<(), String> {
        let effect = EFFECTS
            .iter()
            .find(|effect| effect.id == id)
            .ok_or_else(|| format!("unknown visual effect: {id}"))?;
        write_effect(effect, enabled)?;
        // Like Windows: any manual change switches the preset to "Custom".
        write_dword(VISUAL_EFFECTS, "VisualFXSetting", Some(3))?;
        broadcast();
        Ok(())
    }

    pub fn set_mode(mode: u32) -> Result<(), String> {
        let result = match mode {
            // What Windows chooses on any PC of today is everything.
            0 | 1 => all(|effect| write_effect(effect, true)),
            2 => all(|effect| write_effect(effect, false)),
            _ => Ok(()),
        };
        let mode = mode.min(3);
        write_dword(VISUAL_EFFECTS, "VisualFXSetting", Some(mode))?;
        broadcast();
        result
    }

    /// Tells open windows that registry values of Explorer changed.
    fn broadcast() {
        let setting: Vec<u16> = "VisualEffects\0".encode_utf16().collect();
        let mut result = 0usize;
        // SAFETY: the text outlives the call, which waits for the answers.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                setting.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                200,
                &mut result,
            );
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_knows_every_setting() {
            for effect in EFFECTS {
                if let Source::System(setting) = effect.source {
                    assert!(read_setting(setting).is_some(), "{setting:?}");
                }
            }
        }

        #[test]
        fn what_is_noted_covers_every_effect() {
            let original = original();
            assert_eq!(original.effects.len(), EFFECTS.len());
            let text = serde_json::to_string(&original).unwrap();
            assert_eq!(serde_json::from_str::<Original>(&text).unwrap(), original);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_ids_are_unique_and_documented() {
        let mut ids = std::collections::HashSet::new();
        for effect in read().effects {
            assert!(ids.insert(effect.id));
            assert!(!effect.label.is_empty());
            assert!(!effect.description.is_empty());
        }
    }

    #[test]
    fn reading_never_panics() {
        let state = read();
        assert!(!state.effects.is_empty());
    }
}
