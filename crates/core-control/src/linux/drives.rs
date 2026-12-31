// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Disks and USB sticks, through UDisks.

use std::collections::HashMap;

use serde_json::Value;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value as Any};

use super::tools::{Bus, Object, ask};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const SERVICE: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILES: &str = "org.freedesktop.UDisks2.Filesystem";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const LOCKED: &str = "org.freedesktop.UDisks2.Encrypted";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";

/// Paths come as numbers with a zero at the end.
fn path(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    let bytes: Vec<u8> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok()))
        .take_while(|b| *b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn size(bytes: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut at = 0;
    let mut n = bytes;
    while n >= 1000.0 && at < units.len() - 1 {
        n /= 1000.0;
        at += 1;
    }
    if n < 10.0 && at > 2 {
        format!("{n:.1} {}", units[at])
    } else {
        format!("{n:.0} {}", units[at])
    }
}

#[derive(Debug, Default, PartialEq)]
struct Part {
    path: String,
    drive: String,
    name: String,
    size: f64,
    kind: String,
    place: Option<String>,
    /// It belongs to the system, which would not run without it.
    system: bool,
    files: bool,
    /// Encrypted, and nobody has given the password yet.
    locked: bool,
}

fn parts(all: &Value) -> Vec<Part> {
    let mut found: Vec<Part> = all
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, object)| {
            let block = object.get(BLOCK)?;
            let is = |key: &str| block[key]["data"].as_bool() == Some(true);
            let text = |key: &str| block[key]["data"].as_str().unwrap_or_default().to_owned();
            let locked = object
                .get(LOCKED)
                .is_some_and(|l| l["CleartextDevice"]["data"].as_str().unwrap_or("/") == "/");
            let files = object.get(FILES);
            if is("HintIgnore") || id.contains("/loop") || (files.is_none() && !locked) {
                return None;
            }
            // What is unlocked has no drive of its own, but the one it lies on does.
            let below = text("CryptoBackingDevice");
            let mut drive = text("Drive");
            if below.len() > 1
                && let Some(d) = all[&below][BLOCK]["Drive"]["data"].as_str()
            {
                drive = d.to_owned();
            }
            // Some systems name the drive only at the disk as a whole.
            if drive.len() <= 1
                && let Some(table) = object[PARTITION]["Table"]["data"].as_str()
                && let Some(d) = all[table][BLOCK]["Drive"]["data"].as_str()
            {
                drive = d.to_owned();
            }
            Some(Part {
                path: id.clone(),
                drive,
                name: text("IdLabel"),
                size: block["Size"]["data"].as_f64().unwrap_or(0.0),
                kind: text("IdType"),
                place: files.and_then(|f| f["MountPoints"]["data"].as_array()?.first().map(path)),
                system: is("HintSystem"),
                files: files.is_some(),
                locked,
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn objects() -> Result<Value, String> {
    let all = Object(
        Bus::System,
        SERVICE,
        "/org/freedesktop/UDisks2",
        "org.freedesktop.DBus.ObjectManager",
    )
    .call("GetManagedObjects", &[])
    .map_err(|_| "The service for disks (UDisks) is not running".to_owned())?;
    Ok(all.get(0).cloned().unwrap_or_default())
}

fn used(place: &str) -> Option<String> {
    let said = ask("df", &["-B1", "--output=used,size", place]).ok()?;
    let mut numbers = said.lines().nth(1)?.split_whitespace();
    let (used, whole): (f64, f64) = (numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?);
    Some(format!("{} of {} used", size(used), size(whole)))
}

fn row(part: &Part) -> Row {
    let name = match (part.name.as_str(), part.place.as_deref()) {
        (_, Some("/")) => "This system".to_owned(),
        ("", Some(place)) => place.to_owned(),
        ("", None) => format!("{} part", size(part.size)),
        (name, _) => name.to_owned(),
    };
    let (state, buttons) = match &part.place {
        Some(place) => {
            let state = used(place).unwrap_or_else(|| size(part.size));
            let mut buttons = vec![Button::new("open", "Open")];
            if !part.system {
                buttons.push(Button::new("close", "Close"));
            }
            (format!("{place} · {state}"), buttons)
        }
        None if part.locked => (
            format!("{} · encrypted", size(part.size)),
            vec![
                Button::new("unlock", "Unlock")
                    .ask("Password of the disk", true)
                    .main(),
            ],
        ),
        None => (
            format!("{} · {} · not in use", size(part.size), part.kind),
            vec![Button::new("mount", "Use it").main()],
        ),
    };
    Row::item(
        &part.path,
        name,
        "disk",
        state,
        part.place.is_some(),
        buttons,
    )
}

/// How the disk is doing, as far as it says so itself.
fn health(id: &str, object: &Value) -> Vec<Row> {
    let mut rows = Vec::new();
    let warm = |kelvin: f64| Row::info("Temperature", format!("{:.0} °C", kelvin - 273.15));
    let hours = |h: f64| Row::info("Has run for", format!("{h:.0} hours"));
    if let Some(nvme) = object.get(NVME) {
        let number = |key: &str| nvme[key]["data"].as_f64().unwrap_or(0.0);
        let bad = nvme["SmartCriticalWarning"]["data"]
            .as_array()
            .is_some_and(|all| !all.is_empty());
        let more = Object(Bus::System, SERVICE, id, NVME)
            .call("SmartGetAttributes", &["a{sv}", "0"])
            .unwrap_or_default();
        let more = |key: &str| more[0][key]["data"].as_f64();
        let state = match (bad, more("percent_used")) {
            (true, _) => "It has a problem. Save your files elsewhere.".to_owned(),
            (false, Some(worn)) => format!("Good · {worn:.0} % worn"),
            _ => "Good".to_owned(),
        };
        rows.push(Row::info("Health", state));
        if number("SmartTemperature") > 0.0 {
            rows.push(warm(number("SmartTemperature")));
        }
        if number("SmartPowerOnHours") > 0.0 {
            rows.push(hours(number("SmartPowerOnHours")));
        }
        if let Some(written) = more("total_data_written") {
            rows.push(Row::info("Written so far", size(written)));
        }
    } else if let Some(ata) = object
        .get(ATA)
        .filter(|a| a["SmartSupported"]["data"].as_bool() == Some(true))
    {
        let number = |key: &str| ata[key]["data"].as_f64().unwrap_or(0.0);
        let state = if ata["SmartFailing"]["data"].as_bool() == Some(true) {
            "It is failing. Save your files elsewhere."
        } else {
            "Good"
        };
        rows.push(Row::info("Health", state));
        if number("SmartTemperature") > 0.0 {
            rows.push(warm(number("SmartTemperature")));
        }
        if number("SmartPowerOnSeconds") > 0.0 {
            rows.push(hours(number("SmartPowerOnSeconds") / 3600.0));
        }
    }
    rows
}

/// One that can be taken away.
fn loose(drive: &Value) -> bool {
    let is = |key: &str| drive[key]["data"].as_bool() == Some(true);
    is("Removable") || is("Ejectable") || drive["ConnectionBus"]["data"].as_str() == Some("usb")
}

pub fn page() -> Result<Page, String> {
    let all = objects()?;
    let parts = parts(&all);
    let mut drives: Vec<(&String, &Value)> = all
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, object)| object.get(DRIVE).is_some())
        .collect();
    drives.sort_by_key(|(id, object)| (!loose(&object[DRIVE]), (*id).clone()));
    let mut sections = Vec::new();
    for (id, object) in drives {
        let drive = &object[DRIVE];
        let text = |key: &str| drive[key]["data"].as_str().unwrap_or_default();
        let own: Vec<&Part> = parts.iter().filter(|p| p.drive == *id).collect();
        // A reader without a card has nothing in it.
        if own.is_empty() && drive["Size"]["data"].as_f64().unwrap_or(0.0) == 0.0 {
            continue;
        }
        let mut rows: Vec<Row> = own.iter().map(|p| row(p)).collect();
        rows.extend(health(id, object));
        if loose(drive) {
            rows.push(Row::item(
                format!("eject:{id}"),
                "Take it out",
                "eject",
                "Everything on it is saved first",
                false,
                vec![Button::new("eject", "Eject").main()],
            ));
        }
        let name = format!("{} {}", text("Vendor"), text("Model"));
        sections.push(Section::new(name.trim(), rows));
    }
    let known = |part: &&Part| all[&part.drive].get(DRIVE).is_some();
    let rest: Vec<Row> = parts.iter().filter(|p| !known(p)).map(row).collect();
    if !rest.is_empty() {
        sections.push(Section::new("This PC", rest));
    }
    if sections.is_empty() {
        return Err("No disk was found".to_owned());
    }
    Ok(Page {
        sections,
        live: true,
    })
}

fn busy(why: String) -> String {
    if why.contains("busy") {
        "A program still uses it. Close its files and try again.".to_owned()
    } else {
        why
    }
}

fn close(part: &Part) -> Result<(), String> {
    Object(Bus::System, SERVICE, &part.path, FILES)
        .call("Unmount", &["a{sv}", "0"])
        .map(drop)
        .map_err(busy)
}

pub fn act(what: &Use) -> Done {
    let all = objects()?;
    let parts = parts(&all);
    if let Some(id) = what.row.strip_prefix("eject:") {
        let drive = &all[id][DRIVE];
        if !loose(drive) {
            return unknown();
        }
        for part in parts.iter().filter(|p| p.drive == id && p.place.is_some()) {
            close(part)?;
        }
        let way = if drive["CanPowerOff"]["data"].as_bool() == Some(true) {
            "PowerOff"
        } else {
            "Eject"
        };
        Object(Bus::System, SERVICE, id, DRIVE)
            .call(way, &["a{sv}", "0"])
            .map_err(busy)?;
        return Ok("You can take it out now".to_owned());
    }
    let Some(part) = parts.iter().find(|p| p.path == what.row) else {
        return unknown();
    };
    match (what.action, &part.place) {
        ("open", Some(place)) => drop(ask("xdg-open", &[place])?),
        ("close", Some(_)) if !part.system => {
            close(part)?;
            return Ok("Closed".to_owned());
        }
        ("mount", None) if part.files => {
            let at =
                Object(Bus::System, SERVICE, &part.path, FILES).call("Mount", &["a{sv}", "0"])?;
            return Ok(format!("It is at {}", at[0].as_str().unwrap_or_default()));
        }
        ("unlock", None) if part.locked => unlock(&part.path, what.value)?,
        _ => return unknown(),
    }
    done()
}

/// Not through `busctl`: everybody can read a command line.
fn unlock(id: &str, password: &str) -> Result<(), String> {
    let none: HashMap<&str, Any> = HashMap::new();
    let open = || -> zbus::Result<OwnedObjectPath> {
        let bus = Connection::system()?;
        Proxy::new(&bus, SERVICE, id, LOCKED)?.call("Unlock", &(password, none))
    };
    open()
        .map(drop)
        .map_err(|_| "The password is not right".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        assert_eq!(size(512.0), "512 B");
        assert_eq!(size(7_500_000_000.0), "7.5 GB");
        assert_eq!(size(1_024_209_543_168.0), "1.0 TB");
    }

    #[test]
    fn parts_know_where_they_are() {
        let all = serde_json::json!({
            "/b/sda1": {
                BLOCK: { "Drive": { "data": "/d/stick" }, "IdLabel": { "data": "PHOTOS" }, "IdType": { "data": "vfat" }, "Size": { "data": 8e9 } },
                FILES: { "MountPoints": { "data": [[47, 109, 0]] } },
            },
            "/b/sdb1": {
                BLOCK: { "Drive": { "data": "/d/safe" }, "Size": { "data": 1e9 } },
                LOCKED: { "CleartextDevice": { "data": "/" } },
            },
            "/b/sdc1": {
                BLOCK: { "Drive": { "data": "/" }, "Size": { "data": 1e9 } },
                PARTITION: { "Table": { "data": "/b/sda" } },
                FILES: { "MountPoints": { "data": [] } },
            },
            "/b/loop3": { BLOCK: { "Drive": { "data": "/" } }, FILES: { "MountPoints": { "data": [] } } },
            "/b/sda": { BLOCK: { "Drive": { "data": "/d/stick" } } },
        });
        let parts = parts(&all);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[2].drive, "/d/stick", "from the disk as a whole");
        assert_eq!(parts[0].place.as_deref(), Some("/m"));
        assert!(!parts[0].locked && parts[1].locked && !parts[1].files);
    }
}
