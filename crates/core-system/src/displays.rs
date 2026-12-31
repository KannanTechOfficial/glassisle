// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The connected monitors.
//!
//! A monitor is known by its model and where it is plugged in (its key), which
//! the widgets work out in the same way: its display number can change with
//! every start of Windows.

/// One picture on the desktop. Monitors that show the same one count once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    /// `DISPLAY#ACR0B4D#5&2A8C&0&UID4352`.
    pub key: String,
    /// `\\.\DISPLAY2`, the name GDI and the graphics drivers use.
    pub device: String,
    /// The number Windows gives it.
    pub number: u32,
    /// `EK220Q H3`; empty for the screen of a laptop.
    pub name: String,
    /// `NVIDIA GeForce RTX 2060`, the card that drives it.
    pub adapter: String,
    pub primary: bool,
    /// HDR or Windows' automatic colour management is on.
    pub advanced_color: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// What bars leave free of it: left, top, width and height.
    pub work: [i32; 4],
    /// Its scale in Windows: 96 is 100 %, 144 is 150 %.
    pub dpi: u32,
    /// The `HMONITOR`, for this moment only.
    pub handle: isize,
}

/// Cut out of `\\?\DISPLAY#ACR0B4D#5&2a8c&0&UID4352#{e6f0...}`.
#[cfg_attr(not(windows), allow(dead_code))]
fn key_of(path: &str) -> String {
    path.trim_start_matches(r"\\?\")
        .split("#{")
        .next()
        .unwrap_or(path)
        .to_uppercase()
}

/// Whether a text can be the key of a monitor.
pub fn is_key(text: &str) -> bool {
    text.len() <= 300
        && text.starts_with("DISPLAY#")
        && text
            .chars()
            .all(|letter| letter.is_ascii_graphic() && !"\"'\\".contains(letter))
}

/// `\\.\DISPLAY2` is number 2.
#[cfg_attr(not(windows), allow(dead_code))]
fn number_of(device: &str) -> u32 {
    device
        .trim_start_matches(|letter: char| !letter.is_ascii_digit())
        .parse()
        .unwrap_or(0)
}

#[cfg(windows)]
mod imp {
    use super::{Display, key_of, number_of};
    use windows_sys::Win32::Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
        QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    };
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
        MONITORINFO, MONITORINFOEXW,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    fn dpi_of(monitor: HMONITOR) -> u32 {
        let (mut across, mut down) = (96, 96);
        // SAFETY: both numbers live during the call. On failure they stay.
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down) };
        across.max(96)
    }

    fn text(units: &[u16]) -> String {
        let end = units.iter().position(|unit| *unit == 0);
        String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
    }

    unsafe extern "system" fn note(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector `monitors` passes, alive during the call.
        unsafe { (*(list as *mut Vec<HMONITOR>)).push(monitor) };
        1
    }

    /// Handle, device name, rectangle, the free part of it, and whether it is the main one.
    fn monitors() -> Vec<(HMONITOR, String, RECT, RECT, bool)> {
        let mut handles: Vec<HMONITOR> = Vec::new();
        // SAFETY: the callback only runs during this call.
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(note),
                &raw mut handles as LPARAM,
            );
        }
        handles
            .into_iter()
            .filter_map(|handle| {
                // SAFETY: plain data for which zeroes are valid.
                let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
                info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                // SAFETY: the size says that it is the longer structure.
                let ok = unsafe { GetMonitorInfoW(handle, (&raw mut info).cast::<MONITORINFO>()) };
                (ok != 0).then(|| {
                    let main = info.monitorInfo.dwFlags & 1 != 0;
                    (
                        handle,
                        text(&info.szDevice),
                        info.monitorInfo.rcMonitor,
                        info.monitorInfo.rcWork,
                        main,
                    )
                })
            })
            .collect()
    }

    /// What `QueryDisplayConfig` knows about one monitor.
    struct Named {
        device: String,
        key: String,
        model: String,
        advanced_color: bool,
    }

    fn names() -> Vec<Named> {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: the buffers have the sizes Windows asked for, and all
        // structures are plain data for which zeroes are valid.
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
                != 0
            {
                return Vec::new();
            }
            let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> =
                vec![std::mem::zeroed(); path_count as usize];
            let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> =
                vec![std::mem::zeroed(); mode_count as usize];
            let result = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            );
            if result != 0 {
                return Vec::new();
            }
            paths.truncate(path_count as usize);
            let mut out: Vec<Named> = Vec::new();
            for path in &paths {
                let mut source: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
                source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of_val(&source) as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                };
                let mut target: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
                target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of_val(&target) as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                };
                if DisplayConfigGetDeviceInfo(&mut source.header) != 0
                    || DisplayConfigGetDeviceInfo(&mut target.header) != 0
                {
                    continue;
                }
                let device = text(&source.viewGdiDeviceName);
                // Two that show the same picture are one.
                if out.iter().any(|known| known.device == device) {
                    continue;
                }
                let mut color: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = std::mem::zeroed();
                color.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                    size: size_of_val(&color) as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                };
                // Bit 1: advanced colour is on. Older Windows has no answer.
                let advanced_color = DisplayConfigGetDeviceInfo(&mut color.header) == 0
                    && color.Anonymous.value & 2 != 0;
                out.push(Named {
                    device,
                    key: key_of(&text(&target.monitorDevicePath)),
                    model: text(&target.monitorFriendlyDeviceName),
                    advanced_color,
                });
            }
            out
        }
    }

    /// The name of the card behind each device name.
    fn adapters() -> Vec<(String, String)> {
        let mut out = Vec::new();
        for index in 0..64 {
            // SAFETY: plain data for which zeroes are valid.
            let mut found: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            found.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            // SAFETY: the structure says its own size.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut found, 0) } == 0 {
                break;
            }
            out.push((text(&found.DeviceName), text(&found.DeviceString)));
        }
        out
    }

    pub fn list() -> Vec<Display> {
        let names = names();
        let adapters = adapters();
        let mut displays: Vec<Display> = monitors()
            .into_iter()
            .filter_map(|(handle, device, place, work, primary)| {
                let named = names.iter().find(|known| known.device == device)?;
                Some(Display {
                    key: named.key.clone(),
                    number: number_of(&device),
                    name: named.model.clone(),
                    adapter: adapters
                        .iter()
                        .find(|(known, _)| *known == device)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default(),
                    primary,
                    advanced_color: named.advanced_color,
                    x: place.left,
                    y: place.top,
                    width: place.right - place.left,
                    height: place.bottom - place.top,
                    work: [
                        work.left,
                        work.top,
                        work.right - work.left,
                        work.bottom - work.top,
                    ],
                    dpi: dpi_of(handle),
                    handle: handle as isize,
                    device,
                })
            })
            .collect();
        displays.sort_by_key(|display| (!display.primary, display.x, display.y));
        displays
    }
}

/// The connected monitors, the main one first.
#[cfg(windows)]
pub fn list() -> Vec<Display> {
    imp::list()
}

/// What KScreen says of the screens that are on.
#[cfg(not(windows))]
pub fn list() -> Vec<Display> {
    // Without a session it waits for one for ever.
    if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|name| name.is_empty())
        && std::env::var_os("DISPLAY").is_none_or(|name| name.is_empty())
    {
        return Vec::new();
    }
    let Ok(output) = crate::os::hidden_command("timeout")
        .args(["5", "kscreen-doctor", "-j"])
        .output()
    else {
        return Vec::new();
    };
    serde_json::from_slice(&output.stdout)
        .map(|value| of_kscreen(&value))
        .unwrap_or_default()
}

#[cfg(not(windows))]
fn of_kscreen(value: &serde_json::Value) -> Vec<Display> {
    let whole = |value: &serde_json::Value| value.as_f64().unwrap_or(0.0).round() as i32;
    let mut all: Vec<(i64, Display)> = value["outputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|output| output["connected"] == true && output["enabled"] == true)
        .map(|output| {
            let device = output["name"].as_str().unwrap_or_default().to_owned();
            let mode = output["modes"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|mode| mode["id"] == output["currentModeId"]);
            // Before it is scaled, as Windows counts it for a program that
            // knows about scales.
            let (mut width, mut height) = mode.map_or((0, 0), |mode| {
                (
                    whole(&mode["size"]["width"]),
                    whole(&mode["size"]["height"]),
                )
            });
            if matches!(output["rotation"].as_i64(), Some(2 | 8)) {
                std::mem::swap(&mut width, &mut height);
            }
            let scale = output["scale"]
                .as_f64()
                .filter(|scale| *scale > 0.0)
                .unwrap_or(1.0);
            let (x, y) = (whole(&output["pos"]["x"]), whole(&output["pos"]["y"]));
            let inside = ["eDP", "LVDS", "DSI"].iter().any(|p| device.starts_with(p));
            let number = output["id"].as_u64().unwrap_or(0) as u32;
            let display = Display {
                key: format!("DISPLAY#{}", device.to_uppercase()),
                name: if inside {
                    String::new()
                } else {
                    device.clone()
                },
                number,
                adapter: String::new(),
                primary: false,
                advanced_color: output["hdr"] == true,
                x,
                y,
                width,
                height,
                work: [x, y, width, height],
                dpi: (96.0 * scale).round() as u32,
                handle: number as isize,
                device,
            };
            (output["priority"].as_i64().unwrap_or(i64::MAX), display)
        })
        .collect();
    all.sort_by_key(|(priority, display)| (*priority, display.number));
    if let Some((_, first)) = all.first_mut() {
        first.primary = true;
    }
    all.into_iter().map(|(_, display)| display).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_those_the_widgets_use() {
        let path = r"\\?\DISPLAY#ACR0B4D#5&2a8c&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        let key = key_of(path);
        assert_eq!(key, "DISPLAY#ACR0B4D#5&2A8C&0&UID4352");
        assert!(is_key(&key));
        for wrong in ["", "ACR0B4D", "DISPLAY#a b", "DISPLAY#a\"b", "DISPLAY#a\\b"] {
            assert!(!is_key(wrong), "{wrong}");
        }
        assert_eq!(number_of(r"\\.\DISPLAY12"), 12);
        // The widgets have code of their own for it; the example is the same.
        let theirs = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../vendor/smooth/crates/platform/src/util.rs"
        );
        assert!(std::fs::read_to_string(theirs).unwrap().contains(&key));
    }

    #[test]
    fn reading_them_gives_keys() {
        // A session without a screen has none.
        let displays = list();
        assert!(displays.iter().all(|display| is_key(&display.key)));
        assert!(
            displays
                .first()
                .is_none_or(|first| first.primary && first.width > 0)
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn reads_the_screens_of_kscreen() {
        let value = serde_json::json!({"outputs": [
            {"connected": true, "enabled": true, "id": 2, "name": "HDMI-A-1", "priority": 2, "scale": 1.5, "rotation": 2,
             "currentModeId": "a", "pos": {"x": 1920, "y": 0}, "modes": [{"id": "a", "size": {"width": 3840, "height": 2160}}]},
            {"connected": true, "enabled": true, "id": 1, "name": "eDP-1", "priority": 1, "scale": 1.0, "rotation": 1,
             "currentModeId": "1", "pos": {"x": 0, "y": 0}, "modes": [{"id": "1", "size": {"width": 1920, "height": 1080}}]},
            {"connected": false, "enabled": false, "id": 3, "name": "DP-1"},
        ]});
        let all = of_kscreen(&value);
        assert_eq!(all.len(), 2);
        assert!(all[0].primary && all[0].name.is_empty() && is_key(&all[0].key));
        assert_eq!((all[1].width, all[1].height, all[1].dpi), (2160, 3840, 144));
        assert_eq!((all[1].x, all[1].name.as_str()), (1920, "HDMI-A-1"));
    }
}
