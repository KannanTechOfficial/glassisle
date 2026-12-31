// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use super::tools::{admin, machine, objects, text};
use super::{Done, Use, unknown};
use crate::{Page, Row, Section};

const VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";

pub fn page() -> Result<Page, String> {
    let memory = objects("(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory")
        .ok()
        .and_then(|all| all.first()?.as_f64())
        .unwrap_or(0.0);
    let device = [
        machine(BIOS, "SystemManufacturer"),
        machine(BIOS, "SystemProductName"),
    ]
    .join(" ");
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    let mut rows =
        vec![Row::text("name", "Name of this PC", name, "").note("Counts from the next start")];
    // Windows 11 still calls itself 10 there; its builds begin at 22000.
    let build = machine(VERSION, "CurrentBuild");
    let product = machine(VERSION, "ProductName");
    let product = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    let cpu = machine(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    );
    for (label, value) in [
        ("Device", device.trim().to_owned()),
        ("Processor", cpu.trim().to_owned()),
        (
            "Memory",
            if memory > 0.0 {
                format!("{:.1} GB", memory / 1024f64.powi(3))
            } else {
                String::new()
            },
        ),
        ("System", product),
        ("Version", machine(VERSION, "DisplayVersion")),
        ("Build", build),
        ("Firmware", machine(BIOS, "BIOSVersion")),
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

/// At most 15 letters, digits and lines, and not only digits.
fn plain(name: &str) -> String {
    let all: String = name
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(15)
        .collect();
    let all = all.trim_matches('-').to_owned();
    if all.bytes().all(|b| b.is_ascii_digit()) {
        String::new()
    } else {
        all
    }
}

pub fn act(what: &Use) -> Done {
    if what.row != "name" {
        return unknown();
    }
    let name = plain(what.value);
    if name.is_empty() {
        return Err("The name needs a letter from a to z".to_owned());
    }
    admin(&format!("Rename-Computer -NewName {} -Force", text(&name)))?;
    Ok(format!("It is called {name} from the next start"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_fits_the_network() {
        assert_eq!(plain("Anna's big gaming PC"), "Anna-s-big-gami");
        assert_eq!(plain("2027"), "");
    }
}
