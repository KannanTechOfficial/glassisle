// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use super::tools::ask;
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

/// `printer Office is idle.  enabled since …`
fn state(said: &str, name: &str) -> String {
    let line = said.lines().find(|l| {
        l.strip_prefix("printer ")
            .and_then(|r| r.split_whitespace().next())
            == Some(name)
    });
    match line {
        Some(l) if l.contains("disabled") => "Paused",
        Some(l) if l.contains("printing") => "Printing",
        Some(_) => "Ready",
        None => "On the network",
    }
    .to_owned()
}

/// A name CUPS takes: letters, digits and lines.
fn plain(name: &str) -> String {
    let all: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    all.trim_matches('_').to_owned()
}

/// `network dnssd://…` and `ipp://…` lines: what can be added without a driver.
fn found(said: &str) -> Vec<(String, String)> {
    said.lines()
        .filter_map(|l| l.split_whitespace().last())
        .filter(|a| a.contains("://"))
        .map(|address| {
            let name = address.split("://").nth(1).unwrap_or(address);
            let name = name
                .split("._ipp")
                .next()
                .unwrap_or(name)
                .split('/')
                .next()
                .unwrap_or(name);
            (address.to_owned(), name.replace("%20", " "))
        })
        .collect()
}

pub fn page() -> Result<Page, String> {
    ask("lpstat", &["-r"])
        .map_err(|_| "Printing (CUPS) is not installed or not running".to_owned())?;
    let names = ask("lpstat", &["-e"]).unwrap_or_default();
    let states = ask("lpstat", &["-p"]).unwrap_or_default();
    let usual = ask("lpstat", &["-d"]).unwrap_or_default();
    let usual = usual
        .rsplit(": ")
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let jobs = ask("lpstat", &["-o"]).unwrap_or_default();
    let rows: Vec<Row> = names
        .lines()
        .map(|name| {
            let mut buttons = vec![];
            if name != usual {
                buttons.push(Button::new("usual", "Use by default").main());
            }
            buttons.push(Button::new("test", "Print a test page"));
            buttons.push(Button::new("remove", "Remove").sure(format!("Remove {name}?")));
            let mut state = state(&states, name);
            if name == usual {
                state.push_str(" · default");
            }
            Row::item(
                format!("printer:{name}"),
                name.replace('_', " "),
                "printer",
                state,
                name == usual,
                buttons,
            )
        })
        .collect();
    let mut sections = vec![if rows.is_empty() {
        Section::new("Printers", vec![Row::info("No printer yet", "")])
    } else {
        Section::new("Printers", rows)
    }];
    let waiting: Vec<Row> = jobs
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(|id| {
            Row::item(
                format!("job:{id}"),
                id.replace('_', " "),
                "file",
                "Waiting",
                false,
                vec![Button::new("cancel", "Cancel")],
            )
        })
        .collect();
    if !waiting.is_empty() {
        sections.push(Section::new("Waiting to be printed", waiting));
    }
    sections.push(
        Section::new(
            "Add a printer",
            vec![
                Row::item(
                    "search",
                    "Search the network and USB",
                    "search",
                    "Takes a few seconds",
                    false,
                    vec![Button::new("search", "Search and add").main()],
                ),
                Row::item(
                    "address",
                    "By its address",
                    "add",
                    "For example ipp://192.168.1.50/ipp/print",
                    false,
                    vec![Button::new("add", "Add").ask("Address", false)],
                ),
            ],
        )
        .note("Every printer of the last years works without a driver"),
    );
    Ok(Page {
        sections,
        live: false,
    })
}

fn add(address: &str, name: &str) -> Done {
    let name = plain(name);
    let name = if name.is_empty() { "Printer" } else { &name };
    ask(
        "lpadmin",
        &["-p", name, "-E", "-v", address, "-m", "everywhere"],
    )?;
    Ok(format!("{} was added", name.replace('_', " ")))
}

pub fn act(what: &Use) -> Done {
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("printer", name) => match what.action {
            "usual" => drop(ask("lpoptions", &["-d", name])?),
            "test" => {
                let page = "/usr/share/cups/data/testprint";
                let page = if std::path::Path::new(page).exists() {
                    page
                } else {
                    "/usr/share/cups/data/default-testpage.pdf"
                };
                ask("lp", &["-d", name, page])?;
                return Ok("The test page was sent".to_owned());
            }
            "remove" => drop(ask("lpadmin", &["-x", name])?),
            _ => return unknown(),
        },
        ("job", id) => drop(ask("cancel", &[id])?),
        ("search", _) => {
            let said = ask("lpinfo", &["--include-schemes", "dnssd,ipp,ipps", "-v"])?;
            let known = ask("lpstat", &["-v"]).unwrap_or_default();
            let new: Vec<_> = found(&said)
                .into_iter()
                .filter(|(address, _)| !known.contains(address.as_str()))
                .collect();
            if new.is_empty() {
                return Err(
                    "No new printer was found. Is it switched on and in the same network?"
                        .to_owned(),
                );
            }
            let mut last = done();
            for (address, name) in &new {
                last = add(address, name);
            }
            return last;
        }
        ("address", _) => {
            let address = what.value.trim();
            if !["ipp://", "ipps://", "dnssd://"]
                .iter()
                .any(|s| address.starts_with(s))
            {
                return Err("The address begins with ipp://".to_owned());
            }
            let host = address
                .split("://")
                .nth(1)
                .unwrap_or_default()
                .split(['/', ':'])
                .next()
                .unwrap_or_default();
            return add(address, host);
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printers_nearby_have_a_name() {
        let all =
            found("network ipp\nnetwork dnssd://HP%20LaserJet%20M110._ipp._tcp.local/?uuid=1\n");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1, "HP LaserJet M110");
        assert_eq!(plain(&all[0].1), "HP_LaserJet_M110");
    }

    #[test]
    fn the_state_is_that_of_the_printer() {
        let said =
            "printer Office is idle.  enabled since Thu\nprinter Home disabled since Thu -\n";
        assert_eq!(state(said, "Office"), "Ready");
        assert_eq!(state(said, "Home"), "Paused");
    }
}
