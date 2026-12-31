// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The containers of Docker or Podman, which have the same commands.

use std::process::{Command, Stdio};

use serde_json::Value;

use crate::used::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = command.output().map_err(|error| error.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    let last = crate::task::last_line(&said);
    Err(if last.contains("permission denied") {
        "Your account may not use Docker. It has to be in the group docker.".to_owned()
    } else if last.contains("Cannot connect") || last.contains("error during connect") {
        "Docker is installed, but it is not running".to_owned()
    } else {
        last.to_owned()
    })
}

/// The one that is there.
fn program() -> Result<&'static str, String> {
    ["docker", "podman"]
        .into_iter()
        .find(|name| run(name, &["--version"]).is_ok())
        .ok_or_else(|| "Neither Docker nor Podman is installed".to_owned())
}

#[derive(Debug, PartialEq)]
struct Container {
    id: String,
    name: String,
    image: String,
    status: String,
    state: String,
}

/// One object on each line. Podman has a list where Docker has a text.
fn read(said: &str) -> Vec<Container> {
    said.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|one| {
            let text = |key: &str| match &one[key] {
                Value::Array(all) => all.first()?.as_str().map(str::to_owned),
                other => other.as_str().map(str::to_owned),
            };
            Some(Container {
                id: text("ID").or_else(|| text("Id"))?,
                name: text("Names").unwrap_or_default(),
                image: text("Image").unwrap_or_default(),
                status: text("Status").unwrap_or_default(),
                state: text("State").unwrap_or_default().to_lowercase(),
            })
        })
        .collect()
}

pub fn page() -> Result<Page, String> {
    let program = program()?;
    let mut all = read(&run(program, &["ps", "-a", "--format", "{{json .}}"])?);
    all.sort_by_key(|c| (c.state != "running", c.name.to_lowercase()));
    let (on, off): (Vec<_>, Vec<_>) = all
        .iter()
        .partition(|c| matches!(c.state.as_str(), "running" | "paused" | "restarting"));
    let row = |c: &&Container| {
        let running = c.state == "running";
        let buttons = match c.state.as_str() {
            "running" | "restarting" => vec![
                Button::new("restart", "Restart"),
                Button::new("stop", "Stop"),
            ],
            "paused" => vec![Button::new("unpause", "Go on").main()],
            _ => vec![
                Button::new("start", "Start").main(),
                Button::new("remove", "Remove").sure(format!(
                    "Remove {}? What it has saved outside of its volumes is gone then.",
                    c.name
                )),
            ],
        };
        let state = format!("{} · {}", c.image, c.status);
        Row::item(&c.id, &c.name, "container", state, running, buttons)
    };
    let mut sections = Vec::new();
    if on.is_empty() {
        sections.push(Section::new("", vec![Row::info("Nothing is running", "")]));
    } else {
        sections.push(Section::new("Running", on.iter().map(row).collect()));
    }
    if !off.is_empty() {
        sections.push(Section::new("Stopped", off.iter().map(row).collect()));
    }
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    // Only the letters of an id reach the command.
    if what.row.is_empty() || !what.row.bytes().all(|b| b.is_ascii_hexdigit()) {
        return unknown();
    }
    let verb = match what.action {
        "start" | "stop" | "restart" | "unpause" => what.action,
        "remove" => "rm",
        _ => return unknown(),
    };
    run(program()?, &[verb, what.row])?;
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_programs_are_understood() {
        let docker = r#"{"ID":"ab12","Names":"web","Image":"nginx","Status":"Up 2 hours","State":"running"}"#;
        let podman =
            r#"{"Id":"cd34","Names":["db"],"Image":"pg","Status":"Exited","State":"Exited"}"#;
        let all = read(&format!("{docker}\n{podman}\nnonsense\n"));
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[0].id.as_str(), all[0].state.as_str()),
            ("ab12", "running")
        );
        assert_eq!(
            (all[1].name.as_str(), all[1].state.as_str()),
            ("db", "exited")
        );
    }

    #[test]
    fn only_an_id_reaches_the_command() {
        for row in ["", "--all", "a b", "web"] {
            let what = Use {
                row,
                action: "stop",
                value: "",
            };
            assert!(act(&what).is_err(), "{row}");
        }
    }
}
