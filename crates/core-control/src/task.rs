// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Work that takes longer than a click, such as installing updates. A page
//! shows its own: what runs, the last thing it said, and how it ended.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::used::Done;
use crate::{Button, Row, Section};

struct Task {
    page: &'static str,
    name: String,
    /// What the program says goes there.
    log: Option<PathBuf>,
    end: Option<Done>,
}
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());

fn tasks() -> MutexGuard<'static, Vec<Task>> {
    TASKS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn runs(page: &str) -> bool {
    tasks().iter().any(|t| t.page == page && t.end.is_none())
}

/// One at a time on each page.
pub fn start(
    page: &'static str,
    name: impl Into<String>,
    log: Option<PathBuf>,
    work: impl FnOnce() -> Done + Send + 'static,
) -> Result<(), String> {
    let mut all = tasks();
    if all.iter().any(|t| t.page == page && t.end.is_none()) {
        return Err("Something is still being done here".to_owned());
    }
    all.retain(|t| t.page != page);
    all.push(Task {
        page,
        name: name.into(),
        log,
        end: None,
    });
    drop(all);
    std::thread::spawn(move || {
        let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
            .unwrap_or_else(|_| Err("That did not work".to_owned()));
        if let Some(task) = tasks().iter_mut().find(|t| t.page == page) {
            task.end = Some(end);
        }
    });
    Ok(())
}

/// The last line with something on it. A line that counts up is written over itself.
pub fn last_line(said: &str) -> &str {
    said.rsplit(['\n', '\r'])
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

pub fn section(page: &str) -> Option<Section> {
    let all = tasks();
    let task = all.iter().find(|t| t.page == page)?;
    let (state, buttons) = match &task.end {
        None => {
            let said = task.log.as_ref().and_then(|log| std::fs::read(log).ok());
            let said = String::from_utf8_lossy(&said.unwrap_or_default()).into_owned();
            let line: String = last_line(&said).chars().take(120).collect();
            let line = if line.is_empty() {
                "Working…".to_owned()
            } else {
                line
            };
            (line, vec![])
        }
        Some(end) => {
            let (Ok(text) | Err(text)) = end;
            (text.clone(), vec![Button::new("close", "Close")])
        }
    };
    let row = Row::item(
        "task",
        &task.name,
        "refresh",
        state,
        task.end.is_none(),
        buttons,
    );
    Some(Section::new("", vec![row]))
}

pub fn close(page: &str) {
    tasks().retain(|t| t.page != page || t.end.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_once_and_tells_how_it_ended() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        start("test", "Work", None, move || {
            let _ = wait.recv();
            Err("no".to_owned())
        })
        .unwrap();
        assert!(runs("test") && !runs("other"));
        assert!(start("test", "More", None, || Ok(String::new())).is_err());
        close("test");
        assert!(section("test").is_some(), "one that runs stays");
        go.send(()).unwrap();
        while runs("test") {
            std::thread::yield_now();
        }
        assert!(format!("{:?}", section("test")).contains("\"no\""));
        close("test");
        assert!(section("test").is_none());
    }

    #[test]
    fn the_last_line_is_the_one_that_counts() {
        assert_eq!(last_line("a\nGet 10%\rGet 20%\r\n \n"), "Get 20%");
        assert_eq!(last_line(""), "");
    }
}
