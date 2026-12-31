// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! PowerShell, the registry and the parameters of the system.

use std::ffi::c_void;
use std::process::{Command, Stdio};

use serde_json::Value;
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SendMessageTimeoutW,
    SystemParametersInfoW, WM_SETTINGCHANGE,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
pub fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| {
            n << 8 | u32::from(part.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            out.push(if i <= part.len() {
                char::from(SIGNS[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// A text inside a script. Whatever is in it, it stays a text.
pub fn text(value: &str) -> String {
    format!(
        "([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')))",
        base64(value.as_bytes())
    )
}

fn encoded(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn windows_dir() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned())
}

/// Runs a program of Windows without a window.
pub fn run(program: &str, args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let path = format!(r"{}\System32\{program}", windows_dir());
    let out = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.status.success() {
        return Ok(said);
    }
    let last = said.lines().rev().find(|line| !line.trim().is_empty());
    Err(last.unwrap_or("That did not work").trim().to_owned())
}

fn whole(script: &str) -> String {
    format!(
        "$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;try{{{script}}}catch{{[Console]::Out.Write($_.Exception.Message);exit 1}}"
    )
}
const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

/// What a script says.
pub fn powershell(script: &str) -> Result<String, String> {
    let script = encoded(&whole(script));
    run(
        POWERSHELL,
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &script,
        ],
    )
}

/// The objects a script gives. One alone is a list as well.
pub fn objects(script: &str) -> Result<Vec<Value>, String> {
    let said = powershell(&format!(
        "ConvertTo-Json -Compress -Depth 4 -InputObject @({script})"
    ))?;
    match serde_json::from_str(&said) {
        Ok(Value::Array(all)) => Ok(all),
        Ok(Value::Null) => Ok(Vec::new()),
        Ok(one) => Ok(vec![one]),
        Err(_) if said.is_empty() => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

/// A script that needs an administrator. Windows asks for the permission.
pub fn admin(script: &str) -> Result<(), String> {
    if core_system::elevation::is_elevated() {
        return powershell(script).map(drop);
    }
    // What goes wrong there cannot be read from here, only that it did.
    let inner = encoded(&whole(script));
    powershell(&format!(
        "try{{$p=Start-Process -FilePath \"$PSHOME\\powershell.exe\" -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList '-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-EncodedCommand','{inner}'}}catch{{throw 'Windows did not get your permission'}};if($p.ExitCode -ne 0){{throw 'Windows could not do that'}}"
    ))
    .map(drop)
}

/// A key of the registry: that of the user, or of the PC (only to read).
#[derive(Clone, Copy)]
pub struct Key(pub &'static str);

impl Key {
    pub fn number(self, name: &str) -> Option<u32> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.0).ok()?;
        key.get_value(name).ok()
    }
    pub fn is(self, name: &str, usual: bool) -> bool {
        self.number(name).map_or(usual, |n| n != 0)
    }
    pub fn text(self, name: &str) -> String {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.0);
        key.and_then(|key| key.get_value(name)).unwrap_or_default()
    }
    pub fn set_number(self, name: &str, value: u32) -> Result<(), String> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(self.0)
            .map_err(|error| error.to_string())?;
        key.set_value(name, &value)
            .map_err(|error| error.to_string())
    }
    pub fn set_text(self, name: &str, value: &str) -> Result<(), String> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(self.0)
            .map_err(|error| error.to_string())?;
        key.set_value(name, &value)
            .map_err(|error| error.to_string())
    }
}

/// Of the PC itself.
pub fn machine(path: &str, name: &str) -> String {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path);
    key.and_then(|key| key.get_value(name)).unwrap_or_default()
}

/// Programs that are open hear that something was changed.
pub fn tell(area: &str) {
    let area = wide(area);
    // SAFETY: the text outlives the call, which waits for the answers.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0 as WPARAM,
            area.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            200,
            std::ptr::null_mut(),
        );
    }
}

const SAVE: u32 = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;

fn worked(ok: i32) -> Result<(), String> {
    if ok != 0 {
        return Ok(());
    }
    Err(std::io::Error::last_os_error().to_string())
}

/// A parameter of the system that is one number.
pub fn parameter(which: u32) -> u32 {
    let mut value = 0u32;
    // SAFETY: only parameters of four bytes are asked for this way.
    unsafe { SystemParametersInfoW(which, 0, (&raw mut value).cast(), 0) };
    value
}
/// One that is set by the first argument.
pub fn set_parameter(which: u32, value: u32) -> Result<(), String> {
    // SAFETY: no memory is passed.
    worked(unsafe { SystemParametersInfoW(which, value, std::ptr::null_mut(), SAVE) })
}
/// One that takes the value itself where others have a pointer.
pub fn set_parameter_as_pointer(which: u32, value: u32) -> Result<(), String> {
    let value = std::ptr::without_provenance_mut::<c_void>(value as usize);
    // SAFETY: Windows reads the number, not what it would point to.
    worked(unsafe { SystemParametersInfoW(which, 0, value, SAVE) })
}
/// One with a structure or a text. `size` goes into the first argument.
///
/// # Safety
/// `data` has to be what this parameter wants.
pub unsafe fn exchange<T>(which: u32, size: u32, data: *mut T, save: bool) -> Result<(), String> {
    // SAFETY: the caller has promised it.
    worked(unsafe { SystemParametersInfoW(which, size, data.cast(), if save { SAVE } else { 0 }) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_packed_for_the_script() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert!(!text("a'; Remove-Item x; '").contains("Remove"));
    }

    #[test]
    fn a_text_comes_back_as_it_was() {
        let odd = "it's “odd” $(1) `n தமிழ்";
        assert_eq!(
            powershell(&format!("[Console]::Out.Write({})", text(odd))).as_deref(),
            Ok(odd)
        );
        assert_eq!(powershell("throw 'no'"), Err("no".to_owned()));
    }
}
