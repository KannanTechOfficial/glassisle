// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The firewall of Windows: on or off for each kind of network, and the ports
//! that were opened here.

use super::tools::{admin, objects, text};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

/// Rules made here begin with this, so that no others are touched.
const OURS: &str = "GlassIsle ";
const KINDS: [(&str, &str); 3] = [
    ("Private", "At home and at work"),
    ("Public", "In public places"),
    ("Domain", "In the network of a company"),
];

/// `8080/tcp` or `1714-1764/udp`.
fn port(text: &str) -> Option<(String, &'static str)> {
    let (numbers, kind) = text.trim().split_once('/')?;
    let kind = match kind.to_ascii_lowercase().as_str() {
        "tcp" => "TCP",
        "udp" => "UDP",
        _ => return None,
    };
    let numbers = numbers.replace(':', "-");
    let good = |n: &str| n.parse::<u16>().is_ok_and(|n| n > 0);
    (numbers.split('-').count() <= 2 && numbers.split('-').all(good)).then_some((numbers, kind))
}

pub fn page() -> Result<Page, String> {
    let all = objects(
        "Get-NetFirewallProfile | ForEach-Object { @{ name = $_.Name; on = [bool]($_.Enabled -eq 'True') } }",
    )?;
    let on = |name: &str| {
        all.iter()
            .find(|p| p["name"] == name)
            .is_some_and(|p| p["on"].as_bool() == Some(true))
    };
    let rows = KINDS
        .iter()
        .map(|(id, label)| Row::switch(*id, *label, on(id)))
        .collect();
    let rules = objects(&format!(
        "Get-NetFirewallRule -DisplayName '{OURS}*' -ErrorAction SilentlyContinue | ForEach-Object {{ $_.DisplayName }}"
    ))
    .unwrap_or_default();
    let mut open: Vec<Row> = rules
        .iter()
        .filter_map(|r| r.as_str()?.strip_prefix(OURS))
        .map(|port| {
            Row::item(
                format!("rule:{port}"),
                port,
                "shield",
                "Allowed",
                true,
                vec![Button::new("close", "Close")],
            )
        })
        .collect();
    open.push(Row::item(
        "port",
        "Another port",
        "add",
        "For example 8080/tcp",
        false,
        vec![Button::new("open", "Allow").ask("Port", false)],
    ));
    Ok(Page {
        sections: vec![
            Section::new("Firewall", rows).note("Windows asks for your permission before a change"),
            Section::new("Allowed from outside", open),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("port", _) => {
            let (numbers, kind) = port(what.value).ok_or("A port looks like 8080/tcp")?;
            let name = text(&format!("{OURS}{numbers}/{}", kind.to_lowercase()));
            admin(&format!(
                "New-NetFirewallRule -DisplayName {name} -Direction Inbound -Action Allow -Protocol {kind} -LocalPort {numbers}"
            ))?;
        }
        ("rule", id) => {
            port(id).ok_or("That is not there any more")?;
            let name = text(&format!("{OURS}{id}"));
            admin(&format!("Remove-NetFirewallRule -DisplayName {name}"))?;
        }
        (kind, _) if KINDS.iter().any(|k| k.0 == kind) => {
            let on = if what.on() { "True" } else { "False" };
            admin(&format!(
                "Set-NetFirewallProfile -Name {kind} -Enabled {on}"
            ))?;
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_port_reaches_the_script() {
        assert_eq!(port("8080/tcp"), Some(("8080".to_owned(), "TCP")));
        assert_eq!(port("1714:1764/UDP"), Some(("1714-1764".to_owned(), "UDP")));
        for bad in ["", "80", "0/tcp", "80;x/tcp", "1-2-3/tcp", "$(x)/tcp"] {
            assert_eq!(port(bad), None, "{bad}");
        }
    }
}
