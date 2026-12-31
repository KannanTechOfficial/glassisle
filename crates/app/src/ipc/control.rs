// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The settings of the system on pages of the app (see `core_control`).

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Emitter};

/// Says that a page is wanted; which one, `control_wanted` knows.
const WANTED_EVENT: &str = "control://wanted";
/// `--page network`: the bar opens a page of the app that way.
const PAGE_ARG: &str = "--page";

static WANTED: Mutex<Option<String>> = Mutex::new(None);

fn page_in(args: &[String]) -> Option<String> {
    let at = args.iter().position(|arg| arg == PAGE_ARG)?;
    args.get(at + 1)
        .filter(|page| {
            page.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_/".contains(&b))
        })
        .cloned()
}

/// Keeps the page a launch asks for, and tells the window if there is one.
pub fn want(app: &AppHandle, args: &[String]) {
    if let Some(page) = page_in(args) {
        *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(page);
        let _ = app.emit(WANTED_EVENT, ());
    }
}

/// The page that was asked for, once.
#[tauri::command]
pub fn control_wanted() -> Option<String> {
    static FIRST: std::sync::Once = std::sync::Once::new();
    let mut wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    // This copy itself may have been started for a page.
    FIRST.call_once(|| {
        if wanted.is_none() {
            *wanted = page_in(&std::env::args().collect::<Vec<_>>());
        }
    });
    wanted.take()
}

#[tauri::command]
pub async fn control_page(id: String) -> Result<core_control::Page, String> {
    tauri::async_runtime::spawn_blocking(move || core_control::page(&id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn control_act(
    page: String,
    row: String,
    action: String,
    value: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || core_control::act(&page, &row, &action, &value))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_named_after_its_argument() {
        let args = |all: &[&str]| all.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            page_in(&args(&["app", "--page", "network"])),
            Some("network".into())
        );
        assert_eq!(page_in(&args(&["app", "--page"])), None);
        assert_eq!(page_in(&args(&["app", "--page", "a b;c"])), None);
        assert_eq!(page_in(&args(&["app"])), None);
    }
}
