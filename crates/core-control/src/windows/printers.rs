// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;

use super::tools::{Key, admin, objects, powershell, text};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const USUAL: Key = Key(r"Software\Microsoft\Windows NT\CurrentVersion\Windows");
/// The printers, and what waits on them.
const ALL: &str = "Get-CimInstance Win32_Printer | ForEach-Object { @{ name = $_.Name; usual = [bool]$_.Default; off = [bool]$_.WorkOffline } }";
const JOBS: &str = "Get-CimInstance Win32_PrintJob | ForEach-Object { @{ id = [string]$_.JobId; name = $_.Document; on = ($_.Name -replace ',\\s*\\d+$', '') } }";

pub fn page() -> Result<Page, String> {
    let of = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let is = |v: &Value, key: &str| v[key].as_bool() == Some(true);
    let mut rows: Vec<Row> = objects(ALL)?
        .iter()
        .map(|p| {
            let (name, usual) = (of(p, "name"), is(p, "usual"));
            let mut buttons = Vec::new();
            if !usual {
                buttons.push(Button::new("usual", "Use by default").main());
            }
            buttons.push(Button::new("test", "Print a test page"));
            buttons.push(Button::new("remove", "Remove").sure(format!("Remove {name}?")));
            let state = if is(p, "off") {
                "Not connected"
            } else {
                "Ready"
            };
            let state = if usual {
                format!("{state} · default")
            } else {
                state.to_owned()
            };
            Row::item(
                format!("printer:{name}"),
                &name,
                "printer",
                state,
                usual,
                buttons,
            )
        })
        .collect();
    if rows.is_empty() {
        rows.push(Row::info("No printer yet", ""));
    }
    let mut sections = vec![Section::new("Printers", rows)];
    let waiting: Vec<Row> = objects(JOBS)
        .unwrap_or_default()
        .iter()
        .map(|j| {
            let id = format!("job:{}:{}", of(j, "id"), of(j, "on"));
            Row::item(
                id,
                of(j, "name"),
                "file",
                of(j, "on"),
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
            "More",
            vec![
                Row::switch(
                    "last",
                    "Use the last one by default",
                    !USUAL.is("LegacyDefaultPrinterMode", true),
                ),
                Row::item(
                    "address",
                    "Add a printer",
                    "add",
                    "In the network, for example 192.168.1.50 or \\\\computer\\printer",
                    false,
                    vec![Button::new("add", "Add").ask("Address", false).main()],
                ),
            ],
        )
        .note("Printers with a USB cable are added by Windows when they are plugged in"),
    );
    Ok(Page {
        sections,
        live: false,
    })
}

/// A number or a name in the network.
fn is_host(address: &str) -> bool {
    !address.is_empty()
        && address
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

pub fn act(what: &Use) -> Done {
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("printer", name) => {
            let name = text(name);
            let find = format!(
                "$n = {name}; $p = Get-CimInstance Win32_Printer | Where-Object {{ $_.Name -eq $n }}"
            );
            match what.action {
                "usual" => drop(powershell(&format!(
                    "{find}; Invoke-CimMethod $p SetDefaultPrinter | Out-Null"
                ))?),
                "test" => {
                    powershell(&format!(
                        "{find}; Invoke-CimMethod $p PrintTestPage | Out-Null"
                    ))?;
                    return Ok("The test page was sent".to_owned());
                }
                "remove" => drop(powershell(&format!("Remove-Printer -Name {name}"))?),
                _ => return unknown(),
            }
        }
        ("job", id) => {
            let (id, printer) = id.split_once(':').unwrap_or((id, ""));
            let id: u32 = id.parse().map_err(|_| "That is not there any more")?;
            powershell(&format!(
                "Remove-PrintJob -PrinterName {} -ID {id}",
                text(printer)
            ))?;
        }
        ("last", _) => USUAL.set_number("LegacyDefaultPrinterMode", u32::from(!what.on()))?,
        ("address", _) => {
            let address = what.value.trim();
            if address.starts_with(r"\\") {
                powershell(&format!("Add-Printer -ConnectionName {}", text(address)))?;
            } else if is_host(address) {
                // Nearly every printer of the last years speaks this.
                admin(&format!(
                    "$a = {}; Add-PrinterDriver -Name 'Microsoft IPP Class Driver'; $o = 'http://' + $a + ':631/ipp/print'; Add-Printer -Name ('Printer ' + $a) -DriverName 'Microsoft IPP Class Driver' -PortName $o",
                    text(address)
                ))?;
            } else {
                return Err("The address looks like 192.168.1.50".to_owned());
            }
            return Ok("The printer was added".to_owned());
        }
        _ => return unknown(),
    }
    done()
}
