// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! "Start with Windows" through the per-user Run key. The installer's
//! finish-page checkbox writes the same value, so both stay in sync. The
//! edition of the Microsoft Store asks Windows instead (`package.rs`).

use std::path::Path;

/// Value name under HKCU\...\Run (shared with the installer).
pub const RUN_VALUE: &str = "WindowsAllInOneUtility";
/// Argument passed when Windows starts the app at sign-in.
pub const AUTOSTART_ARG: &str = "--autostart";

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Command line registered for sign-in: quoted exe plus the autostart flag.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

/// Whether Windows has started this process at sign-in.
pub fn by_windows() -> bool {
    std::env::args().any(|arg| arg == AUTOSTART_ARG)
        || core_model::STORE && crate::package::started_at_sign_in()
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    if core_model::STORE {
        return crate::package::starts(crate::package::APP) == Some(true);
    }
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|key| key.get_value::<String, _>(RUN_VALUE))
        .is_ok()
}

#[cfg(windows)]
pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    if core_model::STORE {
        // It is off already where Windows knows nothing of it.
        if !enabled && !is_enabled() {
            return Ok(());
        }
        return crate::package::set_starts(crate::package::APP, enabled);
    }
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let (key, _) = root
            .create_subkey(RUN_KEY)
            .map_err(|error| error.to_string())?;
        key.set_value(RUN_VALUE, &command_for(exe))
            .map_err(|error| error.to_string())
    } else {
        match root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            Ok(key) => match key.delete_value(RUN_VALUE) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(error.to_string())
                }
                _ => Ok(()),
            },
            Err(_) => Ok(()),
        }
    }
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    // `Hidden` is how the list of the desktop, and ours, switch one off.
    file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .is_some_and(|text| {
            !text
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case("Hidden=true"))
        })
}

/// What the desktop starts at sign-in lies in this folder.
#[cfg(not(windows))]
fn file() -> Option<std::path::PathBuf> {
    crate::startup::own_folder().map(|folder| folder.join("glassisle-utility.desktop"))
}

#[cfg(not(windows))]
pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    let file = file().ok_or("There is no home folder")?;
    if !enabled {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nX-KDE-autostart-phase=2\n",
        core_model::APP_NAME,
        command_for(exe)
    );
    std::fs::write(file, text).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_paths_with_spaces() {
        let command = command_for(Path::new(r"C:\Users\A B\Programs\app.exe"));
        assert_eq!(command, r#""C:\Users\A B\Programs\app.exe" --autostart"#);
    }
}
