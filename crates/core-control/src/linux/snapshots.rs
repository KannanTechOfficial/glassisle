// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Restore points of the system, through Timeshift. Only the administrator can
//! read them, so they are asked for by a button.

use std::sync::{Mutex, PoisonError};

use super::tools::{ask, has};
use super::{Done, Use, done, unknown, updates};
use crate::{Button, Page, Row, Section, task};

const PAGE: &str = "snapshots";

#[derive(Clone, Debug, PartialEq)]
struct Point {
    name: String,
    about: String,
}
static POINTS: Mutex<Option<Vec<Point>>> = Mutex::new(None);

/// `2026-12-20_10-00-01`: nothing else reaches the command.
fn is_name(text: &str) -> bool {
    text.len() == 19
        && text.bytes().enumerate().all(|(at, b)| match at {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

/// `0    >  2026-12-20_10-00-01  O D  Before the update`
fn read(said: &str) -> Vec<Point> {
    let mut all: Vec<Point> = said
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.by_ref().find(|w| is_name(w))?.to_owned();
            // One letter each: by hand, hourly, daily, …
            let about: Vec<&str> = words
                .skip_while(|w| w.len() == 1 && "OBHDWM".contains(*w))
                .collect();
            Some(Point {
                name,
                about: about.join(" "),
            })
        })
        .collect();
    all.reverse();
    all
}

fn look(first: &[&str]) -> Result<(), String> {
    // One question for the password: the change, and the list after it.
    let script = "if [ $# -gt 0 ]; then timeshift \"$@\" --scripted > /dev/null || exit 1; fi; timeshift --list --scripted";
    let mut args = vec!["sh", "-c", script, "timeshift"];
    args.extend(first);
    let said = ask("pkexec", &args)?;
    *POINTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(read(&said));
    Ok(())
}

pub fn page() -> Result<Page, String> {
    if !has("timeshift") {
        return Err("Timeshift, which makes them, is not installed".to_owned());
    }
    let live = task::runs(PAGE);
    let mut sections: Vec<Section> = task::section(PAGE).into_iter().collect();
    sections.push(
        Section::new(
            "",
            vec![Row::item(
                "new",
                "A new one",
                "add",
                "Takes some minutes the first time",
                false,
                if live {
                    vec![]
                } else {
                    vec![Button::new("make", "Make").ask("What is it for?", false).main()]
                },
            )],
        )
        .note("They hold the system and its programs, so a bad update can be undone. Your own files are not in them."),
    );
    let points = POINTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let rows = match points {
        None => vec![Row::item(
            "show",
            "What is there",
            "disk",
            "Needs your password",
            false,
            vec![Button::new("show", "Show").main()],
        )],
        Some(all) if all.is_empty() => vec![Row::info("There is none yet", "")],
        Some(all) => all
            .iter()
            .map(|p| {
                let (day, time) = p.name.split_once('_').unwrap_or((&p.name, ""));
                let time = time.get(..5).unwrap_or_default().replace('-', ":");
                Row::item(
                    &p.name,
                    format!("{day} {time}"),
                    "disk",
                    &p.about,
                    false,
                    vec![
                        Button::new("remove", "Remove")
                            .sure(format!("Remove the restore point of {day}?")),
                    ],
                )
            })
            .collect(),
    };
    sections.push(Section::new("Restore points", rows));
    Ok(Page { sections, live })
}

pub fn act(what: &Use) -> Done {
    match (what.row, what.action) {
        ("show", _) => look(&[])?,
        ("new", _) => {
            *POINTS.lock().unwrap_or_else(PoisonError::into_inner) = None;
            let about = what.value.trim();
            let args = [
                "pkexec",
                "timeshift",
                "--create",
                "--scripted",
                "--comments",
                about,
            ];
            return updates::run_on(PAGE, "Making a restore point", &args, "It is ready");
        }
        (name, "remove") if is_name(name) => look(&["--delete", "--snapshot", name])?,
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_read_the_newest_first() {
        let said = "Device : /dev/x\nNum     Name                 Tags  Description\n------\n0    >  2026-12-01_10-00-01  O D   Before the update\n1    >  2026-12-20_18-30-00  B\n";
        let all = read(said);
        assert_eq!(all[0].name, "2026-12-20_18-30-00");
        assert_eq!(all[1].about, "Before the update");
        assert!(!is_name("2026-12-01_10-00-0;") && !is_name("--delete-all"));
    }
}
