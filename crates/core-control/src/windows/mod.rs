// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

mod about;
mod access;
mod battery;
mod bluetooth;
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
mod permissions;
mod printers;
mod screens;
mod sound;
mod time;
mod tools;
mod updates;
mod users;
mod wifi;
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
        "time" => time::page(),
        "printers" => printers::page(),
        "users" => users::page(),
        "firewall" => firewall::page(),
        "about" => about::page(),
        "hotspot" => hotspot::page(),
        "drives" => drives::page(),
        "updates" => updates::page(),
        "permissions" => permissions::page(part),
        "snapshots" => Err("Windows has restore points of its own instead".to_owned()),
        "defaults" => Err("Windows lets only its own settings choose what opens a file".to_owned()),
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
        "time" => time::act(&what),
        "printers" => printers::act(&what),
        "users" => users::act(&what),
        "firewall" => firewall::act(&what),
        "about" => about::act(&what),
        "hotspot" => hotspot::act(&what),
        "drives" => drives::act(&what),
        "updates" => updates::act(&what),
        "permissions" => permissions::act(part, &what),
        _ => Err(format!("There is no page {id}")),
    }
}

#[cfg(test)]
mod tests {
    /// Only reads. A runner in the cloud has no Bluetooth, sound or battery, so
    /// a page may say that something is not there, but it must say something.
    #[test]
    fn every_page_answers() {
        for id in crate::PAGES {
            match crate::page(id) {
                Ok(page) => assert!(!page.sections.is_empty(), "{id} is empty"),
                Err(why) => {
                    println!("{id}: {why}");
                    assert!(!why.trim().is_empty(), "{id} says nothing");
                }
            }
        }
    }
}
