// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

mod about;
mod access;
mod battery;
mod bluetooth;
mod defaults;
mod drives;
mod firewall;
mod hotspot;
mod keyboard;
mod lock;
mod looks;
mod mouse;
mod network;
mod night;
pub mod now;
mod pairing;
mod permissions;
mod printers;
mod screens;
mod send;
mod snapshots;
mod sound;
mod time;
mod tools;
mod updates;
mod users;
mod windows;

use crate::Page;
use crate::used::{Done, Use, done, unknown};

pub fn page(id: &str) -> Result<Page, String> {
    let (id, part) = id.split_once('/').unwrap_or((id, ""));
    match id {
        "bluetooth" => bluetooth::page(),
        "network" => network::page(part),
        "sound" => sound::page(),
        "screens" => screens::page(),
        "night" => night::page(),
        "battery" => battery::page(),
        "mouse" => mouse::page(),
        "keyboard" => keyboard::page(),
        "looks" => looks::page(),
        "windows" => windows::page(),
        "access" => access::page(),
        "lock" => lock::page(),
        "defaults" => defaults::page(),
        "time" => time::page(),
        "printers" => printers::page(),
        "users" => users::page(),
        "firewall" => firewall::page(),
        "about" => about::page(),
        "hotspot" => hotspot::page(),
        "drives" => drives::page(),
        "updates" => updates::page(),
        "permissions" => permissions::page(part),
        "snapshots" => snapshots::page(),
        _ => Err(format!("There is no page {id}")),
    }
}

pub fn act(page: &str, row: &str, action: &str, value: &str) -> Done {
    let (id, part) = page.split_once('/').unwrap_or((page, ""));
    let what = Use { row, action, value };
    match id {
        "bluetooth" => bluetooth::act(&what),
        "network" => network::act(part, &what),
        "sound" => sound::act(&what),
        "screens" => screens::act(&what),
        "night" => night::act(&what),
        "battery" => battery::act(&what),
        "mouse" => mouse::act(&what),
        "keyboard" => keyboard::act(&what),
        "looks" => looks::act(&what),
        "windows" => windows::act(&what),
        "access" => access::act(&what),
        "lock" => lock::act(&what),
        "defaults" => defaults::act(&what),
        "time" => time::act(&what),
        "printers" => printers::act(&what),
        "users" => users::act(&what),
        "firewall" => firewall::act(&what),
        "about" => about::act(&what),
        "hotspot" => hotspot::act(&what),
        "drives" => drives::act(&what),
        "updates" => updates::act(&what),
        "permissions" => permissions::act(part, &what),
        "snapshots" => snapshots::act(&what),
        _ => Err(format!("There is no page {id}")),
    }
}
