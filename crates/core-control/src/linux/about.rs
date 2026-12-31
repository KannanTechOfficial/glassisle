// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use super::tools::{Bus, Object, ask};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const HOST: Object = Object(
    Bus::System,
    "org.freedesktop.hostname1",
    "/org/freedesktop/hostname1",
    "org.freedesktop.hostname1",
);

fn first(file: &str, key: &str) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let line = text.lines().find(|l| l.starts_with(key));
    line.and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_owned())
        .unwrap_or_default()
}

pub fn page() -> Result<Page, String> {
    let pretty = HOST.text("PrettyHostname");
    let name = if pretty.is_empty() {
        HOST.text("Hostname")
    } else {
        pretty
    };
    let memory = first("/proc/meminfo", "MemTotal");
    let memory: f64 = memory
        .split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0.0);
    let plasma = ask("plasmashell", &["--version"]).unwrap_or_default();
    let mut rows = vec![Row::text("name", "Name of this PC", name, "")];
    let device = [HOST.text("HardwareVendor"), HOST.text("HardwareModel")].join(" ");
    for (label, value) in [
        ("Device", device.trim().to_owned()),
        ("Processor", first("/proc/cpuinfo", "model name")),
        ("Memory", format!("{:.1} GB", memory / 1024.0 / 1024.0)),
        ("System", HOST.text("OperatingSystemPrettyName")),
        (
            "Plasma",
            plasma.trim().trim_start_matches("plasmashell ").to_owned(),
        ),
        ("Kernel", HOST.text("KernelRelease")),
        ("Firmware", HOST.text("FirmwareVersion")),
    ] {
        if !value.is_empty() {
            rows.push(Row::info(label, value));
        }
    }
    Ok(Page {
        sections: vec![Section::new("This PC", rows)],
        live: false,
    })
}

/// The name in the network has only letters, digits and lines.
fn plain(name: &str) -> String {
    let all: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    all.trim_matches('-').to_owned()
}

pub fn act(what: &Use) -> Done {
    if what.row != "name" {
        return unknown();
    }
    let host = plain(what.value);
    if host.is_empty() {
        return Err("The name needs a letter from a to z".to_owned());
    }
    HOST.call("SetPrettyHostname", &["sb", what.value.trim(), "true"])?;
    HOST.call("SetStaticHostname", &["sb", &host, "true"])?;
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_fits_the_network() {
        assert_eq!(plain(" Kannan's Laptop "), "kannan-s-laptop");
        assert_eq!(plain("…"), "");
    }
}
