// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The firewall of Ubuntu (ufw). Its rules can only be read with the password,
//! so they are asked for by a button.

use std::sync::{Mutex, PoisonError};

use super::tools::{ask, has};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

/// The rules, once somebody has given the password for them.
static RULES: Mutex<Option<Vec<String>>> = Mutex::new(None);

const KNOWN: [(&str, &str); 7] = [
    ("22/tcp", "Remote terminal (SSH)"),
    ("80/tcp", "Web server"),
    ("443/tcp", "Web server, secure"),
    ("445/tcp", "Shared folders (Windows)"),
    ("1714:1764/tcp", "KDE Connect"),
    ("1714:1764/udp", "KDE Connect, search"),
    ("5353/udp", "Finding devices"),
];

fn on() -> bool {
    let said = std::fs::read_to_string("/etc/ufw/ufw.conf").unwrap_or_default();
    said.lines()
        .any(|l| l.trim().eq_ignore_ascii_case("ENABLED=yes"))
}

/// `[ 1] 22/tcp                     ALLOW IN    Anywhere`
fn read(said: &str) -> Vec<String> {
    said.lines()
        .filter_map(|l| l.trim().strip_prefix('[')?.split_once(']'))
        .map(|(_, rule)| rule.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// `22`, `22/tcp` or `1714:1764/udp`.
fn port(text: &str) -> Option<String> {
    let (numbers, kind) = text.trim().split_once('/').unwrap_or((text.trim(), ""));
    let good = |n: &str| n.parse::<u16>().is_ok_and(|n| n > 0);
    let range = numbers.contains(':');
    if !numbers.split(':').all(good) || numbers.split(':').count() > 2 {
        return None;
    }
    match kind {
        "tcp" | "udp" => Some(format!("{numbers}/{kind}")),
        "" if !range => Some(numbers.to_owned()),
        _ => None,
    }
}

pub fn page() -> Result<Page, String> {
    if !has("ufw") {
        return Err("The firewall (ufw) is not installed".to_owned());
    }
    let mut sections = vec![Section::new(
        "",
        vec![
            Row::switch("on", "Firewall", on())
                .note("Nobody from outside gets in, unless it is allowed below"),
        ],
    )];
    let rules = RULES.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let rows = match rules {
        None => vec![Row::item(
            "rules",
            "What is allowed",
            "shield",
            "Needs your password",
            false,
            vec![Button::new("show", "Show").main()],
        )],
        Some(all) if all.is_empty() => vec![Row::info("Nothing is allowed", "")],
        Some(all) => all
            .iter()
            .map(|rule| {
                let what = rule.split(' ').next().unwrap_or_default();
                let name = KNOWN.iter().find(|k| k.0 == what).map_or(what, |k| k.1);
                let buttons = if port(what).is_some() && !rule.contains("(v6)") {
                    vec![Button::new("close", "Close")]
                } else {
                    vec![]
                };
                Row::item(format!("rule:{what}"), name, "shield", rule, true, buttons)
            })
            .collect(),
    };
    sections.push(Section::new("Allowed from outside", rows));
    let mut offered = vec![(String::new(), "Choose…".to_owned())];
    offered.extend(KNOWN.map(|(id, name)| (id.to_owned(), format!("{name} ({id})"))));
    sections.push(Section::new(
        "Allow something",
        vec![
            Row::choice("known", "Service", "", offered),
            Row::item(
                "port",
                "Another port",
                "add",
                "For example 8080/tcp",
                false,
                vec![Button::new("open", "Allow").ask("Port", false)],
            ),
        ],
    ));
    Ok(Page {
        sections,
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    let known = || {
        RULES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    };
    // One question for the password: the change, and the rules after it.
    let run = |change: &str| -> Result<(), String> {
        let line = if known() || change.is_empty() {
            format!("{change} ufw status numbered")
        } else {
            change.trim_end_matches("; ").to_owned()
        };
        let said = ask("pkexec", &["sh", "-c", &line])?;
        if known() || change.is_empty() {
            *RULES.lock().unwrap_or_else(PoisonError::into_inner) = Some(read(&said));
        }
        Ok(())
    };
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("on", _) => run(if what.on() {
            "ufw --force enable; "
        } else {
            "ufw disable; "
        })?,
        ("rules", _) => run("")?,
        ("known", _) if what.value.is_empty() => {}
        ("known" | "port", _) => {
            let port = port(what.value).ok_or("A port looks like 8080/tcp")?;
            run(&format!("ufw allow {port}; "))?;
        }
        ("rule", id) => {
            let port = port(id).ok_or("That rule can only be changed in the terminal")?;
            run(&format!("ufw delete allow {port}; "))?;
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_port_reaches_the_command() {
        assert_eq!(port("22").as_deref(), Some("22"));
        assert_eq!(port(" 1714:1764/udp ").as_deref(), Some("1714:1764/udp"));
        for bad in [
            "",
            "0",
            "70000",
            "22; reboot",
            "$(id)",
            "1:2:3/tcp",
            "1:2",
            "22/icmp",
        ] {
            assert_eq!(port(bad), None, "{bad}");
        }
    }

    #[test]
    fn rules_are_read_without_their_number() {
        let said = "Status: active\n\n     To      Action      From\n[ 1] 22/tcp                     ALLOW IN    Anywhere\n";
        assert_eq!(read(said), ["22/tcp ALLOW IN Anywhere"]);
    }
}
