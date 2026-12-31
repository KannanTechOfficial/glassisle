// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The dialog of Windows for choosing a picture for a card on the desktop.

use crate::WidgetError;

/// Name and pattern of the files that are offered, each ended by a zero.
#[cfg_attr(not(windows), allow(dead_code))]
const PICTURES: &str = "Pictures\0*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif\0\0";
const TOO_LONG: &str = "The path of this photo is too long. Copy it to a folder nearer to the drive and choose that one.";
const ELSEWHERE: &str =
    "This photo is not on a drive of this PC. Copy it to this PC and choose the copy.";

/// The chosen file, or why a card can't show it.
fn accepted(path: String) -> Result<String, WidgetError> {
    if crate::cards::is_picture(&path) && !path.is_empty() {
        return Ok(path);
    }
    let reason = if path.chars().count() > 1000 {
        TOO_LONG
    } else {
        ELSEWHERE
    };
    Err(WidgetError::Desktop(reason.to_owned()))
}

/// Waits until the user has chosen. `None` if they changed their mind.
#[cfg(windows)]
pub fn choose() -> Result<Option<String>, WidgetError> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, FNERR_BUFFERTOOSMALL, GetOpenFileNameW, OFN_EXPLORER,
        OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let filter: Vec<u16> = PICTURES.encode_utf16().collect();
    let mut file = [0u16; 1024];
    // SAFETY: plain data for which zeroes are valid; both buffers live until
    // the dialog is closed, and the size of the one that is written is given.
    let (chosen, error) = unsafe {
        let mut ask: OPENFILENAMEW = std::mem::zeroed();
        ask.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ask.hwndOwner = GetForegroundWindow();
        ask.lpstrFilter = filter.as_ptr();
        ask.lpstrFile = file.as_mut_ptr();
        ask.nMaxFile = file.len() as u32;
        ask.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        (GetOpenFileNameW(&mut ask) != 0, CommDlgExtendedError())
    };
    if !chosen {
        return match error {
            0 => Ok(None),
            FNERR_BUFFERTOOSMALL => Err(WidgetError::Desktop(TOO_LONG.to_owned())),
            _ => Err(WidgetError::Desktop(format!(
                "Windows couldn't show the dialog (error {error:#x})."
            ))),
        };
    }
    let end = file.iter().position(|unit| *unit == 0).unwrap_or(0);
    accepted(String::from_utf16_lossy(&file[..end])).map(Some)
}

/// The dialog of KDE, or that of GNOME.
#[cfg(not(windows))]
pub fn choose() -> Result<Option<String>, WidgetError> {
    let folder = std::env::var("HOME").unwrap_or_else(|_| "/".to_owned());
    let kinds = "*.jpg *.jpeg *.png *.bmp *.webp *.gif";
    let output = std::process::Command::new("kdialog")
        .args(["--getopenfilename", &folder, &format!("Pictures ({kinds})")])
        .output()
        .or_else(|_| {
            std::process::Command::new("zenity")
                .args([
                    "--file-selection",
                    &format!("--file-filter=Pictures | {kinds}"),
                ])
                .output()
        })
        .map_err(|_| {
            WidgetError::Desktop("Install kdialog or zenity to choose a photo.".to_owned())
        })?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if path.is_empty() {
        return Ok(None);
    }
    accepted(path).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_a_photo_is_refused() {
        let own = r"C:\Pictures\a.jpg".to_owned();
        assert_eq!(accepted(own.clone()).unwrap(), own);
        let refused = |path: String| accepted(path).unwrap_err().to_string();
        assert_eq!(refused(r"\\server\share\a.jpg".to_owned()), ELSEWHERE);
        assert_eq!(refused(format!(r"C:\{}\a.jpg", "x".repeat(1000))), TOO_LONG);
    }
}
