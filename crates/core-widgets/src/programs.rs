// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The programs that have a window open now, or had one while the app ran, for
//! choosing which of them get the glass of the widgets.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    /// File name in small letters, as the widgets compare it.
    pub file: String,
    pub name: String,
}

/// A program to show, open or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub program: Program,
    pub running: bool,
}

/// More than anyone has. The oldest go first.
const MOST: usize = 400;

/// Adds the open programs to those known. True when there is something to save.
pub fn remember(known: &mut Vec<Program>, open: &[Program]) -> bool {
    let mut changed = false;
    for program in open {
        match known.iter_mut().find(|old| old.file == program.file) {
            Some(old) if old == program => {}
            Some(old) => {
                old.clone_from(program);
                changed = true;
            }
            None => {
                known.push(program.clone());
                changed = true;
            }
        }
    }
    if known.len() > MOST {
        known.drain(..known.len() - MOST);
    }
    changed
}

/// All known programs, those that are open first.
pub fn list(known: &[Program], open: &[Program]) -> Vec<Listed> {
    let mut all: Vec<Listed> = known
        .iter()
        .map(|program| Listed {
            program: program.clone(),
            running: open.iter().any(|other| other.file == program.file),
        })
        .collect();
    all.sort_by_key(|one| (!one.running, one.program.name.to_lowercase()));
    all
}

/// Have a switch of their own, have glass already, or are the desktop.
const NAMED: &[&str] = &[
    "explorer.exe",
    "systemsettings.exe",
    "notepad.exe",
    "calculatorapp.exe",
    "windowsterminal.exe",
    "applicationframehost.exe",
    "windows-all-in-one-utility.exe",
    "utility-widgets.exe",
    "utility-updater.exe",
];

/// Folders of shops for games. The widgets leave games alone, so they are not
/// offered here.
const GAME_FOLDERS: &[&str] = &[
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\ea games\",
    r"\origin games\",
    r"\ubisoft game launcher\games\",
    r"\gog games\",
    r"\gog galaxy\games\",
    r"\xboxgames\",
];

/// The file name to show for a program at `path`, unless it is not offered.
fn offered(path: &str) -> Option<String> {
    let path = path.to_lowercase();
    let file = path
        .rsplit('\\')
        .next()
        .filter(|file| file.ends_with(".exe"))?;
    let named = NAMED.contains(&file);
    // The shop itself is not a game.
    let shop =
        path.contains(r"\epic games\launcher\") || path.contains(r"\riot games\riot client\");
    let game = !shop && GAME_FOLDERS.iter().any(|folder| path.contains(folder));
    (!named && !game).then(|| file.to_owned())
}

/// Open programs by name, each once.
pub fn open() -> Vec<Program> {
    let mut all: Vec<Program> = Vec::new();
    for path in imp::paths() {
        let Some(file) = offered(&path) else { continue };
        if all.iter().any(|program| program.file == file) {
            continue;
        }
        let name = core_system::startup::describe(std::path::Path::new(&path))
            .unwrap_or_else(|| file.trim_end_matches(".exe").to_owned());
        all.push(Program { file, name });
    }
    all.sort_by_key(|program| program.name.to_lowercase());
    all
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindow,
        GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible, WS_CAPTION, WS_EX_TOOLWINDOW,
        WS_THICKFRAME,
    };

    /// A window people know: on the taskbar, with a frame.
    unsafe fn is_main(window: HWND) -> bool {
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
            let extended = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            IsWindowVisible(window) != 0
                && cloaked == 0
                && (style & WS_CAPTION == WS_CAPTION || style & WS_THICKFRAME != 0)
                && extended & WS_EX_TOOLWINDOW == 0
                && GetWindow(window, GW_OWNER).is_null()
        }
    }

    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> i32 {
        unsafe {
            if is_main(window) {
                let mut name = [0u16; 64];
                let length = GetClassNameW(window, name.as_mut_ptr(), 64).max(0) as usize;
                let class = String::from_utf16_lossy(&name[..length]);
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                if class == "ApplicationFrameWindow" {
                    // The frame of a store app belongs to Windows; the app is inside.
                    let inner = FindWindowExW(
                        window,
                        std::ptr::null_mut(),
                        windows_sys::w!("Windows.UI.Core.CoreWindow"),
                        std::ptr::null(),
                    );
                    if !inner.is_null() {
                        GetWindowThreadProcessId(inner, &mut pid);
                    }
                }
                // Consoles have a switch of their own.
                if class != "ConsoleWindowClass" {
                    (*(list as *mut Vec<u32>)).push(pid);
                }
            }
        }
        1
    }

    pub fn paths() -> Vec<String> {
        let mut pids: Vec<u32> = Vec::new();
        // The list outlives the call, which runs on this thread.
        unsafe { EnumWindows(Some(add), (&raw mut pids) as LPARAM) };
        pids.sort_unstable();
        pids.dedup();
        pids.into_iter()
            .filter_map(crate::desktop::program_of)
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }
}

#[cfg(not(windows))]
mod imp {
    /// The programs of this user that have a file of their own to start them:
    /// everything with a window, and few without.
    pub fn paths() -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                std::fs::read(entry.path().join("cgroup"))
                    .is_ok_and(|text| String::from_utf8_lossy(&text).contains("/app-"))
            })
            .filter_map(|entry| std::fs::read_link(entry.path().join("exe")).ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        all.sort();
        all.dedup();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_seen_once_stays_in_the_list() {
        let program = |file: &str, name: &str| Program {
            file: file.to_owned(),
            name: name.to_owned(),
        };
        let mut known = Vec::new();
        let both = [program("a.exe", "Zebra"), program("b.exe", "Bee")];
        assert!(remember(&mut known, &both));
        assert!(!remember(&mut known, &both[..1]), "nothing new");
        let all = list(&known, &both[..1]);
        let shown: Vec<_> = all
            .iter()
            .map(|one| (one.program.name.as_str(), one.running))
            .collect();
        assert_eq!(shown, [("Zebra", true), ("Bee", false)]);
        assert!(remember(&mut known, &[program("b.exe", "Bee 2")]));
        assert_eq!((known.len(), known[1].name.as_str()), (2, "Bee 2"));
    }

    #[test]
    fn offers_programs_but_no_games_and_nothing_twice() {
        let discord = r"C:\Users\Ada\AppData\Local\Discord\app-1\Discord.exe";
        assert_eq!(offered(discord).as_deref(), Some("discord.exe"));
        assert_eq!(offered(r"C:\Windows\explorer.exe"), None);
        assert_eq!(
            offered(r"E:\SteamLibrary\steamapps\common\Rivals\Marvel.exe"),
            None
        );
        assert_eq!(
            offered(r"C:\Program Files\Epic Games\Fortnite\Game.exe"),
            None
        );
        assert_eq!(
            offered(r"C:\Program Files (x86)\Epic Games\Launcher\Portal\EpicGamesLauncher.exe")
                .as_deref(),
            Some("epicgameslauncher.exe"),
            "the shop is a program like others"
        );
        assert_eq!(offered(""), None);
        let open = open();
        let mut files: Vec<_> = open.iter().map(|program| &program.file).collect();
        files.sort();
        files.dedup();
        assert_eq!(files.len(), open.len());
    }
}
