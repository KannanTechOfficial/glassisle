// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Shell actions for the explorer's right-click menu: open, properties,
//! rename, terminal here, and the native Windows context menu.

use std::path::{Path, PathBuf};

use crate::FileError;

fn io(path: &Path, message: impl Into<String>) -> FileError {
    FileError::Io {
        path: path.display().to_string(),
        message: message.into(),
    }
}

/// Characters Windows forbids in a file name.
#[cfg(windows)]
const FORBIDDEN: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Validates a new name for [`rename`]: a single path component that the
/// system will accept. Linux only forbids the slash.
#[cfg(not(windows))]
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("The name can't be empty.".into());
    }
    if name == "." || name == ".." {
        return Err("That name is reserved.".into());
    }
    if let Some(bad) = name.chars().find(|c| *c == '/' || c.is_control()) {
        return Err(format!("A file name can't contain {bad:?}."));
    }
    if name.len() > 255 {
        return Err("The name is too long.".into());
    }
    Ok(())
}

/// Validates a new name for [`rename`]: a single path component that
/// Windows will accept.
#[cfg(windows)]
pub fn validate_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("The name can't be empty.".into());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("That name is reserved.".into());
    }
    if let Some(bad) = trimmed
        .chars()
        .find(|c| FORBIDDEN.contains(c) || c.is_control())
    {
        return Err(format!("A file name can't contain {bad:?}."));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("A file name can't end with a dot or a space.".into());
    }
    let stem = trimmed.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    let numbered = ["COM", "LPT"];
    if reserved.contains(&stem.as_str())
        || (stem.len() == 4
            && numbered.contains(&&stem[..3])
            && stem[3..].chars().all(|c| c.is_ascii_digit()))
    {
        return Err("That name is reserved by Windows.".into());
    }
    if trimmed.len() > 255 {
        return Err("The name is too long.".into());
    }
    Ok(())
}

/// Renames `path` in place (same folder). Refuses to overwrite.
pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf, FileError> {
    validate_name(new_name).map_err(|message| io(path, message))?;
    let parent = path
        .parent()
        .ok_or_else(|| io(path, "a drive root can't be renamed"))?;
    let target = parent.join(new_name.trim());
    // Another way to write the same name is no other file, except where big and small letters differ.
    #[cfg(windows)]
    let same = target.as_os_str().eq_ignore_ascii_case(path.as_os_str());
    #[cfg(not(windows))]
    let same = target == path;
    if target.symlink_metadata().is_ok() && !same {
        return Err(io(&target, "something with that name already exists"));
    }
    std::fs::rename(path, &target).map_err(|error| io(path, error.to_string()))?;
    Ok(target)
}

/// Opens a terminal in `dir`: Windows Terminal when installed, else PowerShell.
pub fn open_terminal(dir: &Path) -> Result<(), FileError> {
    if !dir.is_dir() {
        return Err(io(dir, "not a folder"));
    }
    // Outside of the package, or what is typed there would only change its copy.
    #[cfg(windows)]
    if core_model::STORE {
        let folder = dir.display().to_string();
        // A backslash before the closing quote would make it part of the name.
        let folder = folder.trim_end_matches('\\');
        let folder = if folder.ends_with(':') {
            format!("{folder}\\.")
        } else {
            folder.to_owned()
        };
        let terminal = std::env::var_os("LOCALAPPDATA")
            .map(|local| PathBuf::from(local).join(r"Microsoft\WindowsApps\wt.exe"))
            // A link that only Windows itself can follow.
            .filter(|path| path.symlink_metadata().is_ok());
        let (program, arguments) = match terminal {
            Some(path) => (path.display().to_string(), format!("-d \"{folder}\"")),
            None => (
                "powershell.exe".to_owned(),
                format!(
                    "-NoExit -Command Set-Location -LiteralPath '{}'",
                    folder.replace('\'', "''")
                ),
            ),
        };
        return core_system::package::open_outside(&program, &arguments)
            .map_err(|error| io(dir, error));
    }
    #[cfg(not(windows))]
    {
        // The terminal chosen in the settings of KDE, then what is there.
        let chosen = std::process::Command::new("kreadconfig6")
            .args([
                "--file",
                "kdeglobals",
                "--group",
                "General",
                "--key",
                "TerminalApplication",
            ])
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default();
        let known = [
            "xdg-terminal-exec",
            "konsole",
            "gnome-terminal",
            "kitty",
            "alacritty",
            "xterm",
        ];
        for terminal in std::iter::once(chosen.as_str()).chain(known) {
            let Some(program) = terminal.split_whitespace().next() else {
                continue;
            };
            let mut command = std::process::Command::new(program);
            // Most take the folder they are started in; this one asks a copy of
            // itself that runs already.
            if program.ends_with("ghostty") {
                command.arg(format!("--working-directory={}", dir.display()));
            }
            if start(dir, command.current_dir(dir)).is_ok() {
                return Ok(());
            }
        }
        return Err(io(dir, "no terminal was found"));
    }
    #[cfg(windows)]
    terminal_of_windows(dir)
}

#[cfg(windows)]
fn terminal_of_windows(dir: &Path) -> Result<(), FileError> {
    // Arguments are passed as separate argv entries, never through a shell
    // string, so a path with quotes can't inject commands.
    if std::process::Command::new("wt.exe")
        .arg("-d")
        .arg(dir)
        .spawn()
        .is_ok()
    {
        return Ok(());
    }
    let mut command = std::process::Command::new("powershell.exe");
    command.arg("-NoExit").current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        command.creation_flags(CREATE_NEW_CONSOLE);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| io(dir, error.to_string()))
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Opens a file with its default app, or a folder in Explorer.
#[cfg(windows)]
pub fn open(path: &Path) -> Result<(), FileError> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{PCWSTR, w};

    if core_model::STORE {
        return core_system::package::open_outside(&path.display().to_string(), "")
            .map_err(|error| io(path, error));
    }
    let target = wide(path);
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute returns a value > 32 on success.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(io(
            path,
            format!("Windows could not open it (code {})", result.0 as usize),
        ))
    }
}

/// Shows the standard Windows Properties dialog for `path`.
/// Must run on a thread with a message loop (the UI thread).
#[cfg(windows)]
pub fn properties(path: &Path) -> Result<(), FileError> {
    use windows::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
    use windows::core::PCWSTR;

    let target = wide(path);
    // SAFETY: the path is NUL-terminated and outlives the call.
    let ok =
        unsafe { SHObjectProperties(None, SHOP_FILEPATH, PCWSTR(target.as_ptr()), PCWSTR::null()) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(io(path, "the Properties dialog could not be opened"))
    }
}

/// Shows the native Explorer context menu for `path` at screen position
/// (`x`, `y`) and runs the chosen command. Must run on the UI thread that
/// owns `hwnd` (it pumps the menu's modal loop).
#[cfg(windows)]
pub fn native_context_menu(hwnd: isize, path: &Path, x: i32, y: i32) -> Result<(), FileError> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        CMF_NORMAL, CMINVOKECOMMANDINFO, IContextMenu, IShellFolder, SHBindToParent,
        SHParseDisplayName,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TrackPopupMenuEx,
    };
    use windows::core::{PCSTR, PCWSTR};

    const FIRST_ID: u32 = 1;
    const LAST_ID: u32 = 0x7FFF;

    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    let target = wide(path);
    let fail = |error: windows::core::Error| io(path, error.message());

    // SAFETY: standard shell-menu sequence; every allocation is released
    // below whether or not a command was chosen.
    unsafe {
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(target.as_ptr()), None, &mut pidl, 0, None).map_err(fail)?;
        let result = (|| -> windows::core::Result<()> {
            let mut child: *mut ITEMIDLIST = std::ptr::null_mut();
            let folder: IShellFolder = SHBindToParent(pidl, Some(&mut child))?;
            let menu_handler: IContextMenu =
                folder.GetUIObjectOf(hwnd, &[child.cast_const()], None)?;
            let menu = CreatePopupMenu()?;
            let shown = (|| -> windows::core::Result<()> {
                menu_handler
                    .QueryContextMenu(menu, 0, FIRST_ID, LAST_ID, CMF_NORMAL)
                    .ok()?;
                let chosen =
                    TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None);
                let id = chosen.0 as u32;
                if id >= FIRST_ID {
                    let info = CMINVOKECOMMANDINFO {
                        cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                        hwnd,
                        // MAKEINTRESOURCE(offset): the verb is the command offset.
                        lpVerb: PCSTR((id - FIRST_ID) as usize as *const u8),
                        nShow: SW_SHOWNORMAL.0,
                        ..Default::default()
                    };
                    menu_handler.InvokeCommand(&info)?;
                }
                Ok(())
            })();
            let _ = DestroyMenu(menu);
            shown
        })();
        CoTaskMemFree(Some(pidl.cast_const().cast()));
        result.map_err(fail)
    }
}

#[cfg(not(windows))]
pub fn open(path: &Path) -> Result<(), FileError> {
    start(path, std::process::Command::new("xdg-open").arg(path))
}

/// Starts a program that lives on by itself.
#[cfg(not(windows))]
pub(crate) fn start(path: &Path, command: &mut std::process::Command) -> Result<(), FileError> {
    use std::process::Stdio;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| io(path, error.to_string()))?;
    // Somebody has to hear that it has ended, or it stays in the list.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Asks the file manager of the desktop, which every desktop has under the
/// same name.
#[cfg(not(windows))]
fn file_manager(path: &Path, what: &str) -> Result<(), FileError> {
    let done = std::process::Command::new("busctl")
        .args([
            "--user",
            "call",
            "org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1",
            what,
            "ass",
            "1",
        ])
        .arg(uri(path))
        .arg("")
        .output()
        .map_err(|error| io(path, error.to_string()))?;
    if done.status.success() {
        Ok(())
    } else {
        Err(io(path, "the file manager did not answer"))
    }
}

/// `file:///home/me/My%20file`
#[cfg(not(windows))]
fn uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut text = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            text.push(*byte as char);
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

#[cfg(not(windows))]
pub fn properties(path: &Path) -> Result<(), FileError> {
    file_manager(path, "ShowItemProperties")
}

/// Shows the file in the file manager, or the inside of a folder.
#[cfg(not(windows))]
pub fn reveal(path: &Path) -> Result<(), FileError> {
    if path.is_dir() {
        return open(path);
    }
    file_manager(path, "ShowItems").or_else(|_| open(path.parent().unwrap_or(path)))
}

/// No other program can show the menu of a file manager, so the file is shown
/// there, where a right-click opens it.
#[cfg(not(windows))]
pub fn native_context_menu(_hwnd: isize, path: &Path, _x: i32, _y: i32) -> Result<(), FileError> {
    file_manager(path, "ShowItems")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_names() {
        assert!(validate_name("").is_err());
        assert!(validate_name("a/b").is_err());
        // Only Windows minds these.
        for name in ["what?", "trailing.", "CON", "com1.txt"] {
            assert_eq!(validate_name(name).is_err(), cfg!(windows), "{name}");
        }
        assert!(validate_name("..").is_err());
    }

    #[test]
    fn accepts_normal_names() {
        assert!(validate_name("Holiday photos").is_ok());
        assert!(validate_name("report.final.pdf").is_ok());
        assert!(validate_name("console.log").is_ok());
        assert!(validate_name("COM10").is_ok());
    }

    #[test]
    fn rename_refuses_to_overwrite() {
        let root = std::env::temp_dir().join(format!(
            "aio-rename-{}-{}",
            std::process::id(),
            crate::tests_support::unique()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.txt"), b"a").unwrap();
        std::fs::write(root.join("b.txt"), b"b").unwrap();
        assert!(rename(&root.join("a.txt"), "b.txt").is_err());
        let moved = rename(&root.join("a.txt"), "c.txt").unwrap();
        assert!(moved.ends_with("c.txt"));
        assert!(root.join("c.txt").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
