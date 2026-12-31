// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! A change of the screens that nobody confirms goes back by itself: it may
//! have left them dark.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Button, Row, Section};

const WAIT: Duration = Duration::from_secs(15);

type Back = Box<dyn FnOnce() -> Result<(), String> + Send>;

struct Trial {
    back: Back,
    until: Instant,
}
static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);

fn trial() -> MutexGuard<'static, Option<Trial>> {
    TRIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn runs() -> bool {
    trial().is_some()
}

/// It was changed. Several changes in a row go back to what was there before the first.
pub fn start(back: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let until = Instant::now() + WAIT;
    let mut now = trial();
    let back = now
        .take()
        .map_or_else(|| Box::new(back) as Back, |t| t.back);
    *now = Some(Trial { back, until });
    drop(now);
    std::thread::spawn(move || {
        std::thread::sleep(WAIT);
        if trial().as_ref().is_some_and(|t| t.until == until) {
            let _ = go_back();
        }
    });
}

fn go_back() -> Result<(), String> {
    // Not while it is locked: going back may take a moment.
    let last = trial().take();
    last.map_or(Ok(()), |t| (t.back)())
}

/// The question whether it is good.
pub fn section() -> Option<Section> {
    let left = trial()
        .as_ref()?
        .until
        .saturating_duration_since(Instant::now());
    Some(Section::new(
        "Keep this?",
        vec![Row::item(
            "trial",
            format!("It goes back in {} seconds", left.as_secs()),
            "screen",
            "In case nothing can be seen",
            true,
            vec![
                Button::new("keep", "Keep").main(),
                Button::new("back", "Go back"),
            ],
        )],
    ))
}

pub fn answer(action: &str) -> Result<(), String> {
    if action == "keep" {
        *trial() = None;
        return Ok(());
    }
    go_back()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn it_goes_back_to_before_the_first_change() {
        let back = Arc::new(AtomicU32::new(0));
        for n in [1, 2] {
            let back = back.clone();
            start(move || {
                back.store(n, Ordering::Relaxed);
                Ok(())
            });
        }
        assert!(runs() && section().is_some());
        answer("back").unwrap();
        assert_eq!(back.load(Ordering::Relaxed), 1);
        assert!(!runs());
        start(|| Err("it was kept".to_owned()));
        assert_eq!(answer("keep"), Ok(()));
        assert!(!runs());
    }
}
