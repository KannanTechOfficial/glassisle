// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use std::process::{Command, Stdio};

use serde_json::Value;

use super::tools::{Bus, Object};
use super::{Done, Use, done, pairing, unknown};
use crate::{Button, Page, Row, Section};

const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";

#[derive(Debug, Default, PartialEq)]
struct Device {
    path: String,
    name: String,
    icon: String,
    paired: bool,
    connected: bool,
    trusted: bool,
    battery: Option<u64>,
    signal: Option<i64>,
}

fn objects() -> Result<Value, String> {
    let all = Object(
        Bus::System,
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .call("GetManagedObjects", &[])
    .map_err(|_| "Bluetooth is not running on this PC".to_owned())?;
    Ok(all.get(0).cloned().unwrap_or_default())
}

/// The first adapter, and every device it knows.
fn read(all: &Value) -> (Option<(String, Value)>, Vec<Device>) {
    let mut adapter = None;
    let mut devices = Vec::new();
    for (path, object) in all.as_object().into_iter().flatten() {
        if let Some(found) = object.get(ADAPTER)
            && adapter.is_none()
        {
            adapter = Some((path.clone(), found.clone()));
        }
        let Some(device) = object.get(DEVICE) else {
            continue;
        };
        let text = |key: &str| device[key]["data"].as_str().unwrap_or_default().to_owned();
        let is = |key: &str| device[key]["data"].as_bool() == Some(true);
        devices.push(Device {
            path: path.clone(),
            name: text("Alias"),
            icon: text("Icon"),
            paired: is("Paired"),
            connected: is("Connected"),
            trusted: is("Trusted"),
            battery: object["org.bluez.Battery1"]["Percentage"]["data"].as_u64(),
            signal: device["RSSI"]["data"].as_i64(),
        });
    }
    devices.sort_by_key(|d| (!d.connected, -d.signal.unwrap_or(-999), d.name.clone()));
    (adapter, devices)
}

/// Those without a name call themselves by their address.
fn nameless(device: &Device) -> bool {
    device.name.split('-').count() == 6 && device.name.split('-').all(|part| part.len() == 2)
}

fn icon(name: &str) -> &'static str {
    match name {
        n if n.contains("head") => "headphones",
        n if n.starts_with("audio") => "speaker",
        n if n.contains("keyboard") => "keyboard",
        n if n.contains("mouse") || n.contains("tablet") => "mouse",
        n if n.contains("gaming") => "gamepad",
        n if n.contains("phone") => "phone",
        n if n.contains("computer") => "laptop",
        _ => "bluetooth",
    }
}

pub fn page() -> Result<Page, String> {
    let (adapter, devices) = read(&objects()?);
    let Some((_, adapter)) = adapter else {
        return Err("This PC has no Bluetooth adapter".to_owned());
    };
    let is = |key: &str| adapter[key]["data"].as_bool() == Some(true);
    let on = is("Powered");
    let mut sections = Vec::new();
    if let Some(question) = pairing::section() {
        sections.push(question);
    }
    sections.extend(crate::task::section("bluetooth"));
    let mut first = vec![Row::switch("power", "Bluetooth", on)];
    if on {
        first.push(
            Row::switch("visible", "Others can find this PC", is("Discoverable"))
                .note("Goes off by itself after three minutes"),
        );
        first.push(Row::text(
            "name",
            "Name of this PC",
            adapter["Alias"]["data"].as_str().unwrap_or_default(),
            "",
        ));
    }
    sections.push(Section::new("", first));
    if on {
        let own: Vec<Row> = devices.iter().filter(|d| d.paired).map(known).collect();
        if !own.is_empty() {
            sections.push(Section::new("Your devices", own));
        }
        let seeking = is("Discovering");
        let mut near = vec![Row::item(
            "search",
            if seeking {
                "Searching…"
            } else {
                "Search for devices"
            },
            "search",
            "Put the device in pairing mode first",
            seeking,
            if seeking {
                vec![]
            } else {
                vec![Button::new("start", "Search").main()]
            },
        )];
        near.extend(
            devices
                .iter()
                .filter(|d| !d.paired && d.signal.is_some() && !nameless(d))
                .map(|d| {
                    Row::item(
                        &d.path,
                        &d.name,
                        icon(&d.icon),
                        match d.signal {
                            Some(-60..) => "Very near",
                            Some(-75..) => "Near",
                            _ => "Farther away",
                        },
                        false,
                        vec![Button::new("pair", "Pair").main()],
                    )
                }),
        );
        sections.push(Section::new("Add a device", near));
    }
    Ok(Page {
        sections,
        live: true,
    })
}

fn known(d: &Device) -> Row {
    let mut state = if d.connected { "Connected" } else { "Paired" }.to_owned();
    if let Some(battery) = d.battery {
        state.push_str(&format!(" · battery {battery} %"));
    }
    if d.trusted {
        state.push_str(" · connects by itself");
    }
    let mut row = Row::item(
        &d.path,
        &d.name,
        icon(&d.icon),
        state,
        d.connected,
        vec![
            if d.connected {
                Button::new("disconnect", "Disconnect")
            } else {
                Button::new("connect", "Connect").main()
            },
            if d.trusted {
                Button::new("ask", "Do not connect by itself")
            } else {
                Button::new("trust", "Connect by itself")
            },
            Button::new("rename", "Rename").ask("New name", false),
            Button::new("remove", "Remove").sure(format!(
                "Remove {}? It has to be paired again before you can use it.",
                d.name
            )),
        ],
    );
    if (d.icon.contains("phone") || d.icon.contains("computer"))
        && let crate::Kind::Item { buttons, .. } = &mut row.kind
    {
        let send = Button::new("send", "Send a file").ask("Path of the file", false);
        buttons.insert(1, send);
    }
    row
}

pub fn act(what: &Use) -> Done {
    if what.row == "pairing" {
        return pairing::answer(what.action, what.value);
    }
    let (adapter, devices) = read(&objects()?);
    let Some((path, _)) = adapter else {
        return unknown();
    };
    let adapter = Object(Bus::System, "org.bluez", &path, ADAPTER);
    match what.row {
        "power" => {
            if what.on() {
                // After the plane mode the radio itself is off.
                let _ = super::tools::ask("rfkill", &["unblock", "bluetooth"]);
            }
            adapter.set("Powered", "b", what.value)?;
            return done();
        }
        "visible" => {
            adapter.set("Discoverable", "b", what.value)?;
            return done();
        }
        "name" => {
            adapter.set("Alias", "s", what.value.trim())?;
            return done();
        }
        "search" => {
            // It searches for as long as somebody who asked for it is there.
            let mut child = Command::new("bluetoothctl")
                .args(["--timeout", "30", "scan", "on"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "bluetoothctl is not installed".to_owned())?;
            std::thread::spawn(move || child.wait());
            return done();
        }
        _ => {}
    }
    let Some(device) = devices.iter().find(|d| d.path == what.row) else {
        return unknown();
    };
    let object = Object(Bus::System, "org.bluez", &device.path, DEVICE);
    match what.action {
        "pair" => pairing::start(&device.path, &device.name)?,
        "connect" => {
            object.call("Connect", &[]).map_err(|_| {
                format!(
                    "{} did not answer. Is it switched on and near?",
                    device.name
                )
            })?;
            return Ok(format!("{} is connected", device.name));
        }
        "disconnect" => drop(object.call("Disconnect", &[])?),
        "trust" => object.set("Trusted", "b", "true")?,
        "ask" => object.set("Trusted", "b", "false")?,
        "send" => return super::send::act(&device.path, &device.name, what.value),
        "rename" => object.set("Alias", "s", what.value.trim())?,
        "remove" => drop(adapter.call("RemoveDevice", &["o", &device.path])?),
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_read_with_their_state() {
        let all = serde_json::json!({
            "/org/bluez/hci0": { ADAPTER: { "Powered": { "type": "b", "data": true } } },
            "/org/bluez/hci0/dev_1": {
                DEVICE: { "Alias": { "data": "Buds" }, "Icon": { "data": "audio-headset" }, "Paired": { "data": true }, "Connected": { "data": true } },
                "org.bluez.Battery1": { "Percentage": { "data": 80 } },
            },
            "/org/bluez/hci0/dev_2": { DEVICE: { "Alias": { "data": "AA-BB-CC-DD-EE-FF" }, "RSSI": { "data": -50 } } },
        });
        let (adapter, devices) = read(&all);
        assert_eq!(adapter.unwrap().0, "/org/bluez/hci0");
        assert_eq!(
            (devices[0].name.as_str(), devices[0].battery),
            ("Buds", Some(80))
        );
        assert!(devices[0].paired && !devices[1].paired);
        assert!(nameless(&devices[1]) && !nameless(&devices[0]));
        assert_eq!(icon(&devices[0].icon), "headphones");
    }
}
