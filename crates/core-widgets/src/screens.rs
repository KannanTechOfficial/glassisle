// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The connected screens, for choosing which of them get the bar.
//!
//! A screen is known by its key (see `core_system::displays`), which the
//! widgets work out in the same way.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// `DISPLAY#ACR0B4D#5&2A8C&0&UID4352`, as in the settings file.
    pub key: String,
    /// The number Windows gives it.
    pub number: u32,
    /// `EK220Q H3`; empty for the screen of a laptop.
    pub name: String,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// What bars leave free of it: left, top, width and height.
    pub work: [i32; 4],
    /// Its scale in Windows: 96 is 100 %. The size of the desktop cards depends on it.
    pub dpi: u32,
    /// Windows has a taskbar for it, whether it is to be seen now or not.
    pub taskbar: bool,
}

pub(crate) use core_system::displays::is_key;

#[cfg(windows)]
mod imp {
    use super::Screen;
    use core_system::displays;
    use windows_sys::Win32::Graphics::Gdi::{
        HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows_sys::w;

    /// The screens other than the main one that have a taskbar of Windows.
    fn second_taskbars() -> Vec<HMONITOR> {
        let mut out = Vec::new();
        let mut window = std::ptr::null_mut();
        loop {
            // SAFETY: only looks for windows by their class.
            unsafe {
                window = FindWindowExW(
                    std::ptr::null_mut(),
                    window,
                    w!("Shell_SecondaryTrayWnd"),
                    std::ptr::null(),
                );
                if window.is_null() {
                    return out;
                }
                out.push(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST));
            }
        }
    }

    pub fn list() -> Vec<Screen> {
        let taskbars = second_taskbars();
        displays::list()
            .into_iter()
            .map(|display| Screen {
                taskbar: display.primary || taskbars.contains(&(display.handle as HMONITOR)),
                key: display.key,
                number: display.number,
                name: display.name,
                primary: display.primary,
                x: display.x,
                y: display.y,
                width: display.width,
                height: display.height,
                work: display.work,
                dpi: display.dpi,
            })
            .collect()
    }
}

/// The connected screens, the main one first.
#[cfg(windows)]
pub fn list() -> Vec<Screen> {
    imp::list()
}

#[cfg(not(windows))]
pub fn list() -> Vec<Screen> {
    core_system::displays::list()
        .into_iter()
        .map(|display| Screen {
            taskbar: true,
            key: display.key,
            number: display.number,
            name: display.name,
            primary: display.primary,
            x: display.x,
            y: display.y,
            width: display.width,
            height: display.height,
            work: display.work,
            dpi: display.dpi,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_screen_comes_first() {
        let screens = list();
        println!("{screens:#?}");
        // A session without a screen has none.
        if let Some(first) = screens.first() {
            assert!(first.primary && first.taskbar && first.width > 0);
            assert!(first.work[2] > 0 && first.work[2] <= first.width);
            assert!(
                screens
                    .iter()
                    .all(|screen| (96..=960).contains(&screen.dpi))
            );
            assert!(screens.iter().all(|screen| is_key(&screen.key)));
        }
    }
}
