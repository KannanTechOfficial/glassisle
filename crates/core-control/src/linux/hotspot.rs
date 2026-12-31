// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The internet of this PC for other devices, through NetworkManager.

use super::tools::{ask, with_input};
use super::{Done, Use, done, network, unknown};
use crate::{Kind, Page, Row, Section};

pub const NAME: &str = "GlassIsle hotspot";
const SSID: &str = "802-11-wireless.ssid";
const SECRET: &str = "802-11-wireless-security.psk";
const BAND: &str = "802-11-wireless.band";

fn card() -> Result<String, String> {
    let all = ask("nmcli", &["-t", "-f", "DEVICE,TYPE", "device"])
        .map_err(|_| "NetworkManager is not running".to_owned())?;
    let card = all
        .lines()
        .find_map(|line| line.strip_suffix(":wifi"))
        .ok_or("This PC has no Wi-Fi")?
        .to_owned();
    let able = ask(
        "nmcli",
        &["-g", "WIFI-PROPERTIES.AP", "device", "show", &card],
    )?;
    if able.trim() == "yes" {
        Ok(card)
    } else {
        Err("The Wi-Fi of this PC cannot be a hotspot".to_owned())
    }
}

fn field(name: &str) -> Option<String> {
    let said = ask("nmcli", &["-s", "-g", name, "connection", "show", NAME]).ok()?;
    Some(said.trim().replace("\\:", ":").replace("\\\\", "\\"))
}
fn on() -> bool {
    ask(
        "nmcli",
        &["-t", "-f", "NAME", "connection", "show", "--active"],
    )
    .is_ok_and(|all| all.lines().any(|line| line == NAME))
}

/// Without letters that look like others.
fn password() -> Result<String, String> {
    use std::io::Read;
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 12];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| error.to_string())?;
    Ok(bytes
        .iter()
        .map(|b| char::from(LETTERS[usize::from(b % 32)]))
        .collect())
}

fn good(password: &str) -> bool {
    (8..=63).contains(&password.len()) && password.bytes().all(|b| (32..127).contains(&b))
}

/// Through the input, since everybody can read a command line.
fn keep(password: &str) -> Result<(), String> {
    let lines = format!("set {SECRET} {password}\nsave persistent\nquit");
    let said = with_input("nmcli", &["connection", "edit", NAME], Some(&lines))?;
    match said.lines().find(|line| line.contains("Error:")) {
        Some(error) => Err(error.trim().to_owned()),
        None => Ok(()),
    }
}

fn make(card: &str) -> Result<(), String> {
    if field(SSID).is_some() {
        return Ok(());
    }
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let host: String = host.trim().chars().take(32).collect();
    let ssid = if host.is_empty() { "GlassIsle" } else { &host };
    ask(
        "nmcli",
        &[
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            card,
            "con-name",
            NAME,
            "autoconnect",
            "no",
            "ssid",
            ssid,
            "802-11-wireless.mode",
            "ap",
            "ipv4.method",
            "shared",
            "ipv6.method",
            "disabled",
            "802-11-wireless-security.key-mgmt",
            "wpa-psk",
        ],
    )?;
    let kept = password().and_then(|new| keep(&new));
    if kept.is_err() {
        // One without a password would be worse than none.
        let _ = ask("nmcli", &["connection", "delete", NAME]);
    }
    kept
}

/// The devices that are on it, by `ip neigh`.
fn guests(said: &str) -> usize {
    said.lines()
        .filter(|l| l.contains("lladdr") && !l.contains("FAILED") && !l.starts_with("fe80"))
        .count()
}

pub fn page() -> Result<Page, String> {
    let card = card()?;
    let on = on();
    let mut first = vec![Row::switch("on", "Hotspot", on).note(
        "While it is on, this PC itself leaves its Wi-Fi. Use it with a cable or a phone on USB.",
    )];
    if on {
        let near = ask("ip", &["neigh", "show", "dev", &card]).unwrap_or_default();
        first.push(Row::info("Devices on it", guests(&near).to_string()));
    }
    let mut sections = vec![Section::new("", first)];
    if let Some(ssid) = field(SSID) {
        let secret = field(SECRET).unwrap_or_default();
        sections.push(Section::new(
            "What others see",
            vec![
                Row::text("name", "Name", &ssid, ""),
                Row::text("password", "Password", &secret, "At least 8 letters"),
                Row::choice(
                    "band",
                    "Reaches",
                    field(BAND).unwrap_or_default(),
                    [("", "By itself"), ("bg", "Farther"), ("a", "Faster")],
                )
                .note("Changes count when it is switched on the next time"),
            ],
        ));
        if on {
            let svg = network::code_picture(&ssid, &secret)?;
            sections.push(
                Section::new("Join it", vec![Row::of("", "", Kind::Picture { svg })])
                    .note("Point the camera of a phone at it"),
            );
        }
    }
    Ok(Page { sections, live: on })
}

pub fn act(what: &Use) -> Done {
    let card = card()?;
    let value = what.value.trim();
    match what.row {
        "on" if what.on() => {
            make(&card)?;
            ask("nmcli", &["connection", "up", NAME])?;
            return Ok("The hotspot is on".to_owned());
        }
        "on" => drop(ask("nmcli", &["connection", "down", NAME])?),
        "name" if value.is_empty() || value.len() > 32 => {
            return Err("A name has 1 to 32 letters".to_owned());
        }
        "name" => drop(ask("nmcli", &["connection", "modify", NAME, SSID, value])?),
        "password" if !good(value) => {
            return Err("A password has 8 to 63 letters of the English keyboard".to_owned());
        }
        "password" => keep(value)?,
        "band" if ["", "a", "bg"].contains(&value) => {
            ask("nmcli", &["connection", "modify", NAME, BAND, value])?;
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_one_that_works() {
        let new = password().unwrap();
        assert!(good(&new) && new != password().unwrap());
        assert!(!good("short") && !good("eight\nlines") && !good("கடவுச்சொல்"));
    }

    #[test]
    fn guests_are_counted_once() {
        let said =
            "10.42.0.7 lladdr aa:bb REACHABLE\nfe80::1 lladdr aa:bb STALE\n10.42.0.9 FAILED\n";
        assert_eq!(guests(said), 1);
    }
}
