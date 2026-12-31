// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Startup entries from the Run keys and the per-user Startup folder.
//!
//! Disabling an entry does not delete it: the value is moved to a
//! `...Disabled` key (or the file is renamed) under a backup folder, and
//! can be re-enabled from the same screen. HKLM entries are listed but
//! only changed by the elevated helper.

use core_model::StartupEntry;
#[cfg(windows)]
use core_model::StartupLocation;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StartupError {
    #[error("registry error: {0}")]
    Registry(#[from] std::io::Error),
    #[error("unknown startup entry: {0}")]
    Unknown(String),
    #[error("this entry requires administrator rights")]
    NeedsAdmin,
    #[error("{0}")]
    Invalid(String),
}

/// An entry that was removed, exactly as it was. Give it back to
/// [`StartupManager::restore`] from memory only: read from a file that anyone
/// can change, it would let them write machine-wide entries.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedEntry {
    pub id: String,
    pub values: Vec<RemovedValue>,
}

/// One registry value of a removed entry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedValue {
    machine: bool,
    key: String,
    name: String,
    kind: u32,
    bytes: Vec<u8>,
}

/// Lists and toggles startup entries.
pub struct StartupManager;

impl StartupManager {
    pub fn new() -> Self {
        Self
    }

    /// Lists Run-key and Startup-folder entries for the current user and machine.
    pub fn list(&self) -> Result<Vec<StartupEntry>, StartupError> {
        #[cfg(windows)]
        {
            registry::list()
        }
        #[cfg(not(windows))]
        {
            Ok(linux::list())
        }
    }

    /// Whether the current user's Run entry `name` is on; `None` without one.
    pub fn user_entry_enabled(&self, name: &str) -> Option<bool> {
        #[cfg(windows)]
        {
            registry::user_entry_enabled(name)
        }
        #[cfg(not(windows))]
        {
            linux::entry(name).map(|entry| entry.enabled)
        }
    }

    /// The command of the current user's Run entry `name`.
    pub fn user_entry_command(&self, name: &str) -> Option<String> {
        #[cfg(windows)]
        {
            registry::user_entry_command(name)
        }
        #[cfg(not(windows))]
        {
            linux::entry(name).map(|entry| entry.command)
        }
    }

    /// Changes the command of a Run entry and leaves it on or off as it is.
    pub fn set_user_entry_command(&self, name: &str, command: &str) -> Result<(), StartupError> {
        #[cfg(windows)]
        {
            registry::set_user_entry_command(name, command)
        }
        #[cfg(not(windows))]
        {
            linux::set_command(name, command)
        }
    }

    /// Enables or disables an entry, keeping it recoverable.
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), StartupError> {
        #[cfg(windows)]
        {
            registry::set_enabled(id, enabled)
        }
        #[cfg(not(windows))]
        {
            linux::set_enabled(id, enabled)
        }
    }

    /// Removes an entry and returns what it takes to put it back.
    pub fn delete(&self, id: &str) -> Result<RemovedEntry, StartupError> {
        #[cfg(windows)]
        {
            registry::delete(id)
        }
        #[cfg(not(windows))]
        {
            linux::delete(id)
        }
    }

    /// Puts back what [`delete`](Self::delete) removed.
    pub fn restore(&self, removed: &RemovedEntry) -> Result<(), StartupError> {
        #[cfg(windows)]
        {
            registry::restore(removed)
        }
        #[cfg(not(windows))]
        {
            linux::restore(removed)
        }
    }

    /// Registers a new per-user startup entry.
    pub fn add(&self, name: &str, command: &str) -> Result<StartupEntry, StartupError> {
        #[cfg(windows)]
        {
            registry::add(name, command)
        }
        #[cfg(not(windows))]
        {
            linux::add(name, command)
        }
    }

    /// Opens the entry's program (or Startup folder) in File Explorer.
    pub fn reveal(&self, id: &str) -> Result<(), StartupError> {
        #[cfg(windows)]
        {
            registry::reveal(id)
        }
        #[cfg(not(windows))]
        {
            linux::reveal(id)
        }
    }
}

impl Default for StartupManager {
    fn default() -> Self {
        Self::new()
    }
}

/// What a program calls itself: the description in its file.
pub fn describe(exe: &std::path::Path) -> Option<String> {
    #[cfg(windows)]
    return registry::file_description(exe);
    #[cfg(not(windows))]
    {
        let _ = exe;
        None
    }
}

/// Where the desktop looks for what the user wants to have started.
#[cfg(not(windows))]
pub(crate) fn own_folder() -> Option<std::path::PathBuf> {
    let set = std::env::var_os("XDG_CONFIG_HOME").filter(|folder| !folder.is_empty());
    set.map(std::path::PathBuf::from)
        .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config")))
        .map(|config| config.join("autostart"))
}

/// The `.desktop` files of the autostart folders. One of the user takes the
/// place of the one with the same name for all, so also those can be switched
/// off without an administrator.
#[cfg(not(windows))]
mod linux {
    use super::{RemovedEntry, RemovedValue, StartupError, own_folder};
    use core_model::{StartupEntry, StartupLocation};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    const FOR_ALL: &str = "/etc/xdg/autostart";
    const OWN: &str = "autostart:";
    const SHARED: &str = "autostart-all:";

    fn values(text: &str) -> BTreeMap<String, String> {
        let mut inside = false;
        let mut all = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[Desktop Entry]";
            } else if inside && let Some((key, value)) = line.split_once('=') {
                all.entry(key.trim().to_owned())
                    .or_insert_with(|| value.trim().to_owned());
            }
        }
        all
    }

    /// Whether it is meant for the desktop that runs.
    fn is_for_this_desktop(values: &BTreeMap<String, String>, desktop: &str) -> bool {
        let named = |key: &str| {
            values.get(key).map(|list| {
                list.split(';').any(|one| {
                    !one.is_empty() && desktop.split(':').any(|d| d.eq_ignore_ascii_case(one))
                })
            })
        };
        named("OnlyShowIn") != Some(false) && named("NotShowIn") != Some(true)
    }

    fn enabled(values: &BTreeMap<String, String>) -> bool {
        let is = |key: &str, what: &str| {
            values
                .get(key)
                .is_some_and(|value| value.eq_ignore_ascii_case(what))
        };
        !is("Hidden", "true") && !is("X-GNOME-Autostart-enabled", "false")
    }

    fn files(folder: &Path) -> Vec<(String, String)> {
        let Ok(all) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut found: Vec<_> = all
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let text = std::fs::read_to_string(entry.path()).ok()?;
                name.ends_with(".desktop").then_some((name, text))
            })
            .collect();
        found.sort();
        found
    }

    pub(super) fn read(own: &Path, shared: &Path, desktop: &str) -> Vec<StartupEntry> {
        let mine = files(own);
        let for_all = files(shared);
        let entry = |file: &str, text: &str, values: BTreeMap<String, String>| {
            let is_shared = for_all.iter().any(|(name, _)| name == file);
            // One that only switches off that for all says no more than that.
            let fallback = for_all
                .iter()
                .find(|(name, _)| name == file)
                .map(|(_, text)| self::values(text))
                .unwrap_or_default();
            let value = |key: &str| {
                values
                    .get(key)
                    .or_else(|| fallback.get(key))
                    .filter(|value| !value.is_empty())
                    .cloned()
            };
            let _ = text;
            StartupEntry {
                id: format!("{}{file}", if is_shared { SHARED } else { OWN }),
                name: value("Name").unwrap_or_else(|| file.trim_end_matches(".desktop").to_owned()),
                command: value("Exec").unwrap_or_default(),
                location: if is_shared {
                    StartupLocation::MachineRun
                } else {
                    StartupLocation::CurrentUserRun
                },
                enabled: enabled(&values),
                requires_admin: false,
            }
        };
        let mut all = Vec::new();
        for (file, text) in &mine {
            let values = values(text);
            if is_for_this_desktop(&values, desktop) {
                all.push(entry(file, text, values));
            }
        }
        for (file, text) in &for_all {
            let values = values(text);
            // Parts of the desktop itself start in a phase of their own, and
            // switching those off would leave it without them.
            let part = values.contains_key("X-KDE-autostart-phase")
                || values.contains_key("X-systemd-skip")
                || values.get("NoDisplay").is_some_and(|value| value == "true");
            if !part
                && is_for_this_desktop(&values, desktop)
                && !mine.iter().any(|(name, _)| name == file)
            {
                all.push(entry(file, text, values));
            }
        }
        all.sort_by_key(|entry| entry.name.to_lowercase());
        all
    }

    fn own() -> Result<PathBuf, StartupError> {
        own_folder().ok_or_else(|| StartupError::Invalid("There is no home folder".to_owned()))
    }

    pub fn list() -> Vec<StartupEntry> {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "KDE".to_owned());
        own_folder()
            .map(|own| read(&own, Path::new(FOR_ALL), &desktop))
            .unwrap_or_default()
    }

    pub fn entry(name: &str) -> Option<StartupEntry> {
        let file = file_name(name);
        list()
            .into_iter()
            .find(|entry| entry.id.strip_prefix(OWN) == Some(file.as_str()) || entry.name == name)
    }

    /// The name of the file, and whether there is one for all.
    fn parse(id: &str) -> Result<(String, bool), StartupError> {
        let (file, shared) = match id.strip_prefix(SHARED) {
            Some(file) => (file, true),
            None => (
                id.strip_prefix(OWN)
                    .ok_or_else(|| StartupError::Unknown(id.to_owned()))?,
                false,
            ),
        };
        if file.contains('/') || !file.ends_with(".desktop") {
            return Err(StartupError::Unknown(id.to_owned()));
        }
        Ok((file.to_owned(), shared))
    }

    fn file_name(name: &str) -> String {
        let plain: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "-_.".contains(c) {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        format!("{}.desktop", plain.trim_matches(['-', '.']))
    }

    /// The text with `key` set, or without it.
    pub(super) fn with(text: &str, key: &str, value: Option<&str>) -> String {
        let mut lines = Vec::new();
        let mut inside = false;
        for line in text.lines() {
            if line.trim_start().starts_with('[') {
                inside = line.trim() == "[Desktop Entry]";
                lines.push(line.to_owned());
                if inside && let Some(value) = value {
                    lines.push(format!("{key}={value}"));
                }
                continue;
            }
            let is_key = line.split_once('=').is_some_and(|(k, _)| k.trim() == key);
            if !(inside && is_key) {
                lines.push(line.to_owned());
            }
        }
        lines.join("\n") + "\n"
    }

    fn write(file: &Path, text: &str) -> Result<(), StartupError> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // In one step, so that nobody ever reads half of it.
        let new = file.with_extension("desktop.new");
        std::fs::write(&new, text)?;
        Ok(std::fs::rename(new, file)?)
    }

    pub fn set_enabled(id: &str, on: bool) -> Result<(), StartupError> {
        let (file, shared) = parse(id)?;
        let mine = own()?.join(&file);
        let text = match std::fs::read_to_string(&mine) {
            Ok(text) => text,
            Err(_) if shared => std::fs::read_to_string(Path::new(FOR_ALL).join(&file))?,
            Err(error) => return Err(error.into()),
        };
        let text = with(&text, "X-GNOME-Autostart-enabled", None);
        write(&mine, &with(&text, "Hidden", (!on).then_some("true")))
    }

    pub fn delete(id: &str) -> Result<RemovedEntry, StartupError> {
        let (file, shared) = parse(id)?;
        if shared {
            return Err(StartupError::Invalid(
                "This entry belongs to an installed program. Switch it off instead.".to_owned(),
            ));
        }
        let path = own()?.join(&file);
        let bytes = std::fs::read(&path)?;
        std::fs::remove_file(&path)?;
        Ok(RemovedEntry {
            id: id.to_owned(),
            values: vec![RemovedValue {
                machine: false,
                key: String::new(),
                name: file,
                kind: 0,
                bytes,
            }],
        })
    }

    pub fn restore(removed: &RemovedEntry) -> Result<(), StartupError> {
        for value in &removed.values {
            let (file, _) = parse(&format!("{OWN}{}", value.name))?;
            write(&own()?.join(file), &String::from_utf8_lossy(&value.bytes))?;
        }
        Ok(())
    }

    fn checked(command: &str) -> Result<&str, StartupError> {
        let command = command.trim();
        if command.is_empty() || command.contains(['\n', '\r']) {
            return Err(StartupError::Invalid("The command is not valid".to_owned()));
        }
        Ok(command)
    }

    pub fn set_command(name: &str, command: &str) -> Result<(), StartupError> {
        let command = checked(command)?;
        let path = own()?.join(file_name(name));
        let text =
            std::fs::read_to_string(&path).map_err(|_| StartupError::Unknown(name.to_owned()))?;
        write(&path, &with(&text, "Exec", Some(command)))
    }

    pub fn add(name: &str, command: &str) -> Result<StartupEntry, StartupError> {
        let command = checked(command)?;
        let name = name.trim();
        let file = file_name(name);
        if name.is_empty() || name.contains(['\n', '\r']) || file == ".desktop" {
            return Err(StartupError::Invalid("The name is not valid".to_owned()));
        }
        let path = own()?.join(&file);
        if path.exists() {
            return Err(StartupError::Invalid(format!("{name} is there already")));
        }
        write(
            &path,
            &format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command}\n"),
        )?;
        Ok(StartupEntry {
            id: format!("{OWN}{file}"),
            name: name.to_owned(),
            command: command.to_owned(),
            location: StartupLocation::CurrentUserRun,
            enabled: true,
            requires_admin: false,
        })
    }

    /// The program of a command, without what it is told.
    pub(super) fn program(command: &str) -> Option<PathBuf> {
        let command = command.trim();
        let first = match command.strip_prefix('"') {
            Some(rest) => rest.split('"').next()?,
            None => command.split_whitespace().next()?,
        };
        if first.starts_with('/') {
            return Some(PathBuf::from(first));
        }
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|folder| folder.join(first))
            .find(|path| path.is_file())
    }

    pub fn reveal(id: &str) -> Result<(), StartupError> {
        let entry = list()
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
        let path = program(&entry.command)
            .ok_or_else(|| StartupError::Invalid("The program was not found".to_owned()))?;
        crate::os::show_in_files(&path).map_err(StartupError::Invalid)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn own_entries_take_the_place_of_those_for_all() {
            let base = std::env::temp_dir().join(format!("autostart-test-{}", std::process::id()));
            let (own, shared) = (base.join("own"), base.join("all"));
            std::fs::create_dir_all(&own).unwrap();
            std::fs::create_dir_all(&shared).unwrap();
            let entry = "[Desktop Entry]\nName=Chat\nExec=/usr/bin/chat --quiet\n[Desktop Action new]\nExec=/no\n";
            std::fs::write(shared.join("chat.desktop"), entry).unwrap();
            std::fs::write(
                shared.join("part.desktop"),
                "[Desktop Entry]\nExec=p\nX-KDE-autostart-phase=1\n",
            )
            .unwrap();
            std::fs::write(
                shared.join("other.desktop"),
                "[Desktop Entry]\nExec=o\nOnlyShowIn=GNOME;\n",
            )
            .unwrap();
            let all = read(&own, &shared, "KDE");
            assert_eq!(all.len(), 1);
            assert!(all[0].enabled && all[0].command == "/usr/bin/chat --quiet");
            let off = with(entry, "Hidden", Some("true"));
            std::fs::write(own.join("chat.desktop"), &off).unwrap();
            let all = read(&own, &shared, "KDE");
            assert_eq!((all.len(), all[0].enabled), (1, false));
            assert_eq!(all[0].id, "autostart-all:chat.desktop");
            assert_eq!(with(&off, "Hidden", None), entry);
            std::fs::remove_dir_all(base).unwrap();
        }

        #[test]
        fn ids_and_commands_are_checked() {
            assert!(parse("autostart:../x.desktop").is_err());
            assert!(parse("hkcu-run:x").is_err());
            assert!(add("x", "a\nHidden=true").is_err());
            assert_eq!(
                program("\"/opt/My App/run\" --x"),
                Some(PathBuf::from("/opt/My App/run"))
            );
            assert_eq!(file_name("My App/../x"), "My-App-..-x.desktop");
        }
    }
}

#[cfg(windows)]
mod registry {
    use super::{RemovedEntry, RemovedValue};
    use super::{StartupEntry, StartupError, StartupLocation};
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_DISABLED: &str = r"Software\Microsoft\Windows\CurrentVersion\RunDisabled";
    const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    /// Task Manager's per-entry enabled flag lives here, as REG_BINARY.
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

    /// Friendly display name for a Run entry: the executable's version-info
    /// description ("Microsoft Edge") instead of the raw value name
    /// ("MicrosoftEdgeAutoLaunch_5EFC...").
    fn display_name(raw: &str, command: &str) -> String {
        executable_from_command(command)
            .and_then(|exe| file_description(&exe))
            .unwrap_or_else(|| raw.to_owned())
    }

    /// Best-effort executable path from a Run command line.
    fn executable_from_command(command: &str) -> Option<std::path::PathBuf> {
        let command = command.trim();
        if let Some(rest) = command.strip_prefix('"') {
            let (path, _) = rest.split_once('"')?;
            return Some(std::path::PathBuf::from(path));
        }
        // Unquoted commands may still contain spaces ("C:\Program Files\...").
        let lower = command.to_ascii_lowercase();
        if let Some(index) = lower.find(".exe") {
            Some(std::path::PathBuf::from(&command[..index + 4]))
        } else {
            command
                .split_whitespace()
                .next()
                .map(std::path::PathBuf::from)
        }
    }

    /// `FileDescription` (then `ProductName`) from an executable's version
    /// resource, if it has one.
    pub(super) fn file_description(exe: &std::path::Path) -> Option<String> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
        };

        if !exe.is_file() {
            return None;
        }
        let wide: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
                return None;
            }
            let translation_query: Vec<u16> =
                "\\VarFileInfo\\Translation\0".encode_utf16().collect();
            let mut translation_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut translation_len = 0u32;
            if VerQueryValueW(
                data.as_ptr().cast(),
                translation_query.as_ptr(),
                &mut translation_ptr,
                &mut translation_len,
            ) == 0
                || translation_ptr.is_null()
                || translation_len < 4
            {
                return None;
            }
            let translations = std::slice::from_raw_parts(
                translation_ptr as *const u16,
                translation_len as usize / 2,
            );
            let language = *translations.first()?;
            let codepage = *translations.get(1)?;
            for field in ["FileDescription", "ProductName"] {
                let query: Vec<u16> =
                    format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\{field}\0")
                        .encode_utf16()
                        .collect();
                let mut value_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
                let mut value_len = 0u32;
                if VerQueryValueW(
                    data.as_ptr().cast(),
                    query.as_ptr(),
                    &mut value_ptr,
                    &mut value_len,
                ) != 0
                    && !value_ptr.is_null()
                    && value_len > 1
                {
                    let text =
                        std::slice::from_raw_parts(value_ptr as *const u16, value_len as usize);
                    let text = String::from_utf16_lossy(text);
                    let text = text.trim_end_matches('\0').trim();
                    if !text.is_empty() {
                        return Some(text.to_owned());
                    }
                }
            }
            None
        }
    }

    fn id_for(location: StartupLocation, name: &str) -> String {
        let prefix = match location {
            StartupLocation::CurrentUserRun => "hkcu-run",
            StartupLocation::MachineRun => "hklm-run",
            StartupLocation::UserStartupFolder => "startup-folder",
        };
        format!("{prefix}:{name}")
    }

    /// Splits an entry id back into its location and value name.
    fn parse_id(id: &str) -> Option<(StartupLocation, String)> {
        if let Some(name) = id.strip_prefix("hkcu-run:") {
            Some((StartupLocation::CurrentUserRun, name.to_owned()))
        } else if let Some(name) = id.strip_prefix("hklm-run:") {
            Some((StartupLocation::MachineRun, name.to_owned()))
        } else {
            id.strip_prefix("startup-folder:")
                .map(|name| (StartupLocation::UserStartupFolder, name.to_owned()))
        }
    }

    /// StartupApproved flag for an entry: `None` when Windows has no record,
    /// otherwise `Some(enabled)`. The first byte is even when enabled.
    fn approved_state(root: winreg::HKEY, subkey: &str, name: &str) -> Option<bool> {
        let key = RegKey::predef(root)
            .open_subkey_with_flags(format!(r"{APPROVED}\{subkey}"), KEY_READ)
            .ok()?;
        let raw = key.get_raw_value(name).ok()?;
        Some(raw.bytes.first().map(|byte| byte & 1 == 0).unwrap_or(true))
    }

    /// The REG_BINARY payload Task Manager writes for an entry.
    fn approved_bytes(enabled: bool) -> Vec<u8> {
        let mut data = vec![0u8; 12];
        data[0] = if enabled { 0x02 } else { 0x03 };
        if !enabled {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis() as u64)
                .unwrap_or(0);
            data[4..12].copy_from_slice(&stamp.to_le_bytes());
        }
        data
    }

    /// Writes the StartupApproved flag, creating the key when needed.
    fn write_approved(
        root: winreg::HKEY,
        subkey: &str,
        name: &str,
        enabled: bool,
    ) -> Result<(), StartupError> {
        use winreg::RegValue;
        use winreg::enums::REG_BINARY;

        let root = RegKey::predef(root);
        let (key, _) =
            root.create_subkey_with_flags(format!(r"{APPROVED}\{subkey}"), KEY_READ | KEY_WRITE)?;
        key.set_raw_value(
            name,
            &RegValue {
                bytes: approved_bytes(enabled).into(),
                vtype: REG_BINARY,
            },
        )?;
        Ok(())
    }

    /// Best effort: forget the StartupApproved flag for a removed entry.
    fn clear_approved(root: winreg::HKEY, subkey: &str, name: &str) {
        if let Ok(key) =
            RegKey::predef(root).open_subkey_with_flags(format!(r"{APPROVED}\{subkey}"), KEY_WRITE)
        {
            let _ = key.delete_value(name);
        }
    }

    pub fn user_entry_enabled(name: &str) -> Option<bool> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ)
            .ok()?
            .get_raw_value(name)
            .ok()?;
        Some(approved_state(HKEY_CURRENT_USER, "Run", name).unwrap_or(true))
    }

    pub fn user_entry_command(name: &str) -> Option<String> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ)
            .ok()?
            .get_value(name)
            .ok()
    }

    pub fn set_user_entry_command(name: &str, command: &str) -> Result<(), StartupError> {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_WRITE)?
            .set_value(name, &command)?;
        Ok(())
    }

    pub fn list() -> Result<Vec<StartupEntry>, StartupError> {
        let mut entries = Vec::new();

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let user_run = hkcu.open_subkey_with_flags(RUN, KEY_READ)?;
        for (name, command) in user_run.enum_values().flatten() {
            let command = command.to_string();
            let enabled = approved_state(HKEY_CURRENT_USER, "Run", &name).unwrap_or(true);
            entries.push(StartupEntry {
                id: id_for(StartupLocation::CurrentUserRun, &name),
                name: display_name(&name, &command),
                command,
                location: StartupLocation::CurrentUserRun,
                enabled,
                requires_admin: false,
            });
        }

        // Disabled entries live in a sibling key we create.
        if let Ok(disabled) = hkcu.open_subkey_with_flags(RUN_DISABLED, KEY_READ) {
            for (name, command) in disabled.enum_values().flatten() {
                entries.push(StartupEntry {
                    id: id_for(StartupLocation::CurrentUserRun, &name),
                    name,
                    command: command.to_string(),
                    location: StartupLocation::CurrentUserRun,
                    enabled: false,
                    requires_admin: false,
                });
            }
        }

        // HKLM is listed read-only for awareness.
        if let Ok(machine_run) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(RUN, KEY_READ)
        {
            for (name, command) in machine_run.enum_values().flatten() {
                let enabled = approved_state(HKEY_LOCAL_MACHINE, "Run", &name).unwrap_or(true);
                let command = command.to_string();
                entries.push(StartupEntry {
                    id: id_for(StartupLocation::MachineRun, &name),
                    name: display_name(&name, &command),
                    command,
                    location: StartupLocation::MachineRun,
                    enabled,
                    requires_admin: true,
                });
            }
        }

        // RunOnce entries are one-shot; show them so nothing is hidden.
        if let Ok(once) = hkcu.open_subkey_with_flags(RUN_ONCE, KEY_READ) {
            for (name, command) in once.enum_values().flatten() {
                let command = command.to_string();
                let mut entry = StartupEntry {
                    id: id_for(StartupLocation::CurrentUserRun, &format!("RunOnce:{name}")),
                    name: format!("RunOnce: {}", display_name(&name, &command)),
                    command,
                    location: StartupLocation::CurrentUserRun,
                    enabled: true,
                    requires_admin: false,
                };
                entry.enabled = true;
                entries.push(entry);
            }
        }

        if let Some(folder) = startup_folder() {
            for (dir, enabled) in [(&folder, true), (&folder.join(".disabled"), false)] {
                let Ok(items) = std::fs::read_dir(dir) else {
                    continue;
                };
                for item in items.flatten() {
                    if item.path().is_dir() {
                        continue;
                    }
                    let name = item.file_name().to_string_lossy().to_string();
                    // Task Manager also stores the enabled flag for shortcuts.
                    let enabled = enabled
                        && approved_state(HKEY_CURRENT_USER, "StartupFolder", &name)
                            .unwrap_or(true);
                    entries.push(StartupEntry {
                        id: id_for(StartupLocation::UserStartupFolder, &name),
                        name,
                        command: item.path().to_string_lossy().to_string(),
                        location: StartupLocation::UserStartupFolder,
                        enabled,
                        requires_admin: false,
                    });
                }
            }
        }

        entries.sort_by_key(|entry| entry.name.to_lowercase());
        Ok(entries)
    }

    pub fn set_enabled(id: &str, enabled: bool) -> Result<(), StartupError> {
        let (location, name) = parse_id(id).ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
        if name.starts_with("RunOnce:") {
            return Err(StartupError::Unknown(id.to_owned()));
        }
        match location {
            StartupLocation::CurrentUserRun => {
                let hkcu = RegKey::predef(HKEY_CURRENT_USER);
                // Entries parked by older versions in RunDisabled move back.
                if enabled
                    && let Ok(disabled) =
                        hkcu.open_subkey_with_flags(RUN_DISABLED, KEY_READ | KEY_WRITE)
                    && let Ok(value) = disabled.get_value::<String, _>(&name)
                {
                    let (run, _) = hkcu.create_subkey_with_flags(RUN, KEY_READ | KEY_WRITE)?;
                    run.set_value(&name, &value)?;
                    disabled.delete_value(&name)?;
                }
                write_approved(HKEY_CURRENT_USER, "Run", &name, enabled)
            }
            // HKLM needs an elevated process; the write fails without it.
            StartupLocation::MachineRun => {
                write_approved(HKEY_LOCAL_MACHINE, "Run", &name, enabled).map_err(|error| {
                    match error {
                        StartupError::Registry(_) => StartupError::NeedsAdmin,
                        other => other,
                    }
                })
            }
            StartupLocation::UserStartupFolder => {
                if enabled {
                    let _ = toggle_folder_entry(id, true);
                }
                write_approved(HKEY_CURRENT_USER, "StartupFolder", &name, enabled)
            }
        }
    }

    /// Every value `name` below these keys, as it is.
    fn values_of(root: winreg::HKEY, keys: &[&str], name: &str) -> Vec<RemovedValue> {
        keys.iter()
            .filter_map(|key| {
                let raw = RegKey::predef(root)
                    .open_subkey_with_flags(key, KEY_READ)
                    .ok()?
                    .get_raw_value(name)
                    .ok()?;
                Some(RemovedValue {
                    machine: root == HKEY_LOCAL_MACHINE,
                    key: (*key).to_owned(),
                    name: name.to_owned(),
                    kind: raw.vtype.clone() as u32,
                    bytes: raw.bytes.to_vec(),
                })
            })
            .collect()
    }

    /// Deletes an entry and returns all there is to put it back. Startup
    /// shortcuts are moved to a `.deleted` folder.
    pub fn delete(id: &str) -> Result<RemovedEntry, StartupError> {
        let (location, name) = parse_id(id).ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
        let (root, keys, name) = match location {
            StartupLocation::CurrentUserRun => match name.strip_prefix("RunOnce:") {
                Some(once) => (HKEY_CURRENT_USER, vec![RUN_ONCE], once.to_owned()),
                None => (HKEY_CURRENT_USER, vec![RUN, RUN_DISABLED], name),
            },
            StartupLocation::MachineRun => (HKEY_LOCAL_MACHINE, vec![RUN], name),
            StartupLocation::UserStartupFolder => return delete_shortcut(id, &name),
        };
        let mut values = values_of(root, &keys, &name);
        if values.is_empty() {
            return Err(StartupError::Unknown(id.to_owned()));
        }
        for value in &values {
            RegKey::predef(root)
                .open_subkey_with_flags(&value.key, KEY_WRITE)
                .and_then(|key| key.delete_value(&name))
                .map_err(|error| match error.kind() {
                    std::io::ErrorKind::PermissionDenied => StartupError::NeedsAdmin,
                    _ => StartupError::Registry(error),
                })?;
        }
        if !keys.contains(&RUN_ONCE) {
            let approved = format!(r"{APPROVED}\Run");
            values.extend(values_of(root, &[&approved], &name));
            clear_approved(root, "Run", &name);
        }
        Ok(RemovedEntry {
            id: id.to_owned(),
            values,
        })
    }

    fn delete_shortcut(id: &str, name: &str) -> Result<RemovedEntry, StartupError> {
        let unknown = || StartupError::Unknown(id.to_owned());
        if !is_plain_file_name(name) {
            return Err(unknown());
        }
        let folder = startup_folder().ok_or_else(unknown)?;
        let source = [folder.join(name), folder.join(".disabled").join(name)]
            .into_iter()
            .find(|path| path.exists())
            .ok_or_else(unknown)?;
        let deleted = folder.join(".deleted");
        std::fs::create_dir_all(&deleted)?;
        std::fs::rename(source, deleted.join(name))?;
        let approved = format!(r"{APPROVED}\StartupFolder");
        let values = values_of(HKEY_CURRENT_USER, &[&approved], name);
        clear_approved(HKEY_CURRENT_USER, "StartupFolder", name);
        Ok(RemovedEntry {
            id: id.to_owned(),
            values,
        })
    }

    /// Puts back what `delete` took away.
    pub fn restore(removed: &RemovedEntry) -> Result<(), StartupError> {
        let id = &removed.id;
        let (location, name) = parse_id(id).ok_or_else(|| StartupError::Unknown(id.clone()))?;
        if location == StartupLocation::UserStartupFolder {
            let folder = startup_folder()
                .filter(|_| is_plain_file_name(&name))
                .ok_or_else(|| StartupError::Unknown(id.clone()))?;
            let target = folder.join(&name);
            if !target.exists() {
                std::fs::rename(folder.join(".deleted").join(&name), target)?;
            }
        }
        for value in &removed.values {
            let root = if value.machine {
                HKEY_LOCAL_MACHINE
            } else {
                HKEY_CURRENT_USER
            };
            let known = [RUN, RUN_DISABLED, RUN_ONCE].contains(&value.key.as_str())
                || value.key.starts_with(APPROVED);
            if !known {
                return Err(StartupError::Unknown(id.clone()));
            }
            let (key, _) = RegKey::predef(root)
                .create_subkey_with_flags(&value.key, KEY_WRITE)
                .map_err(|_| StartupError::NeedsAdmin)?;
            key.set_raw_value(
                &value.name,
                &winreg::RegValue {
                    bytes: value.bytes.clone().into(),
                    vtype: match value.kind {
                        2 => winreg::enums::RegType::REG_EXPAND_SZ,
                        3 => winreg::enums::RegType::REG_BINARY,
                        _ => winreg::enums::RegType::REG_SZ,
                    },
                },
            )?;
        }
        Ok(())
    }

    /// Registers a new per-user startup entry.
    pub fn add(name: &str, command: &str) -> Result<StartupEntry, StartupError> {
        let name = name.trim();
        let command = command.trim();
        if name.is_empty() || command.is_empty() || name.chars().any(char::is_control) {
            return Err(StartupError::Invalid(
                "a name and a command are required".to_owned(),
            ));
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run, _) = hkcu.create_subkey_with_flags(RUN, KEY_READ | KEY_WRITE)?;
        run.set_value(name, &command)?;
        // A fresh entry starts enabled even if a stale flag exists.
        let _ = write_approved(HKEY_CURRENT_USER, "Run", name, true);
        Ok(StartupEntry {
            id: id_for(StartupLocation::CurrentUserRun, name),
            name: name.to_owned(),
            command: command.to_owned(),
            location: StartupLocation::CurrentUserRun,
            enabled: true,
            requires_admin: false,
        })
    }

    /// Opens the entry's program (or its Startup folder) in File Explorer.
    pub fn reveal(id: &str) -> Result<(), StartupError> {
        let (location, name) = parse_id(id).ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
        match location {
            StartupLocation::UserStartupFolder => {
                let folder =
                    startup_folder().ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
                let folder = if folder.join(&name).exists()
                    || !folder.join(".disabled").join(&name).exists()
                {
                    folder
                } else {
                    folder.join(".disabled")
                };
                open_explorer(&folder.to_string_lossy(), false);
                Ok(())
            }
            _ => {
                let root = if location == StartupLocation::MachineRun {
                    HKEY_LOCAL_MACHINE
                } else {
                    HKEY_CURRENT_USER
                };
                let key = RegKey::predef(root).open_subkey_with_flags(RUN, KEY_READ)?;
                let command: String = key
                    .get_value(&name)
                    .or_else(|_| {
                        RegKey::predef(root)
                            .open_subkey_with_flags(RUN_DISABLED, KEY_READ)
                            .and_then(|disabled| disabled.get_value(&name))
                    })
                    .map_err(|_| StartupError::Unknown(id.to_owned()))?;
                let exe = executable_path(&command)
                    .filter(|path| path.exists())
                    .ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
                open_explorer(&exe.to_string_lossy(), true);
                Ok(())
            }
        }
    }

    /// Best-effort executable path from a Run command line.
    fn executable_path(command: &str) -> Option<std::path::PathBuf> {
        let command = command.trim();
        if let Some(rest) = command.strip_prefix('"') {
            let (path, _) = rest.split_once('"')?;
            Some(std::path::PathBuf::from(path))
        } else {
            let first = command.split_whitespace().next()?;
            Some(std::path::PathBuf::from(first))
        }
    }

    fn open_explorer(path: &str, select: bool) {
        let mut command = std::process::Command::new(crate::os::windows_tool("explorer"));
        if select {
            command.arg(format!("/select,{path}"));
        } else {
            command.arg(path);
        }
        let _ = command.spawn();
    }

    fn toggle_folder_entry(id: &str, enabled: bool) -> Result<(), StartupError> {
        let Some(name) = id.strip_prefix("startup-folder:") else {
            return Err(StartupError::Unknown(id.to_owned()));
        };
        if !is_plain_file_name(name) {
            return Err(StartupError::Unknown(id.to_owned()));
        }
        let folder = startup_folder().ok_or_else(|| StartupError::Unknown(id.to_owned()))?;
        let disabled_dir = folder.join(".disabled");
        if enabled {
            let path = disabled_dir.join(name);
            if path.exists() {
                std::fs::rename(path, folder.join(name))?;
            }
        } else {
            std::fs::create_dir_all(&disabled_dir)?;
            let path = folder.join(name);
            if path.exists() {
                std::fs::rename(path, disabled_dir.join(name))?;
            }
        }
        Ok(())
    }

    pub fn startup_folder() -> Option<std::path::PathBuf> {
        std::env::var_os("APPDATA").map(|appdata| {
            std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup")
        })
    }

    /// True only for a plain file name: no separators, drive letters, "..",
    /// or control characters that could escape the Startup folder.
    fn is_plain_file_name(name: &str) -> bool {
        !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains(['\\', '/', ':'])
            && !name.chars().any(char::is_control)
    }

    #[cfg(test)]
    mod tests {
        use super::{approved_bytes, id_for, is_plain_file_name, parse_id};
        use core_model::StartupLocation;

        #[test]
        fn approved_flag_encodes_enabled_state() {
            let enabled = approved_bytes(true);
            let disabled = approved_bytes(false);
            assert_eq!(enabled.len(), 12);
            assert_eq!(enabled[0] & 1, 0, "even first byte means enabled");
            assert_eq!(disabled[0] & 1, 1, "odd first byte means disabled");
        }

        #[test]
        fn a_removed_entry_comes_back_as_it_was() {
            use super::*;
            // Entries of this test only, gone again at the end.
            let name = format!("UtilityStartupTest{}", std::process::id());
            let id = format!("hkcu-run:{name}");
            add(&name, "\"C:\\none.exe\" --x").unwrap();
            set_enabled(&id, false).unwrap();
            let removed = delete(&id).unwrap();
            assert_eq!(user_entry_enabled(&name), None);
            assert!(delete(&id).is_err(), "it says so when there is nothing");
            restore(&removed).unwrap();
            assert_eq!(user_entry_enabled(&name), Some(false), "still off");
            assert_eq!(delete(&id).unwrap(), removed);

            let once = format!("hkcu-run:RunOnce:{name}");
            RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(RUN_ONCE)
                .unwrap()
                .0
                .set_value(&name, &"cmd /c exit")
                .unwrap();
            assert_eq!(delete(&once).unwrap().values.len(), 1);
            assert!(delete(&once).is_err(), "it is really gone");
        }

        #[test]
        fn ids_round_trip() {
            for (location, name) in [
                (StartupLocation::CurrentUserRun, "App"),
                (StartupLocation::MachineRun, "Svc"),
                (StartupLocation::UserStartupFolder, "Tool.lnk"),
            ] {
                let id = id_for(location, name);
                assert_eq!(parse_id(&id), Some((location, name.to_owned())));
            }
            assert_eq!(parse_id("nope"), None);
        }

        #[test]
        fn rejects_names_that_escape_the_folder() {
            for name in [
                "",
                ".",
                "..",
                r"..\..\evil.lnk",
                "sub/x.lnk",
                r"C:\Windows\x.lnk",
                "a\0b",
            ] {
                assert!(!is_plain_file_name(name), "should reject {name:?}");
            }
        }

        #[test]
        fn accepts_ordinary_shortcut_names() {
            for name in [
                "App.lnk",
                "My App.lnk",
                "tool.url",
                "a-very-long-name (2).lnk",
            ] {
                assert!(is_plain_file_name(name), "should accept {name:?}");
            }
        }
    }
}
