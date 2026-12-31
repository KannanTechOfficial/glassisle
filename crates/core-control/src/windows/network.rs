// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Wi-Fi, cable, VPN and proxy.

use std::ptr::null;

use qrcode::QrCode;
use qrcode::render::svg;
use serde_json::Value;
use windows::Devices::Radios::RadioKind;
use windows_sys::Win32::Networking::WinInet::{
    INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
};

use super::bluetooth::{is_on, radio, turn};
use super::tools::{Key, admin, objects, powershell, run, text};
use super::wifi::{Wifi, description, element};
use super::{Done, Use, done, unknown};
use crate::{Button, Kind, Page, Row, Section};

const PROXY: Key = Key(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
const CARDS: &str = "Get-NetIPConfiguration | ForEach-Object { $d = @($_.DNSServer | Where-Object { $_.AddressFamily -eq 2 } | ForEach-Object { $_.ServerAddresses }); @{ name = $_.InterfaceAlias; id = [string]$_.InterfaceIndex; up = ([string]$_.NetAdapter.Status -eq 'Up'); ip = [string](@($_.IPv4Address)[0].IPAddress); gate = [string](@($_.IPv4DefaultGateway)[0].NextHop); dns = ($d -join ', '); auto = ([string]$_.NetIPv4Interface.Dhcp -eq 'Enabled') } }";
const VPNS: &str = "@(Get-VpnConnection -ErrorAction SilentlyContinue) + @(Get-VpnConnection -AllUserConnection -ErrorAction SilentlyContinue) | ForEach-Object { @{ name = $_.Name; on = ([string]$_.ConnectionStatus -eq 'Connected'); server = $_.ServerAddress } }";

fn strength(signal: u32) -> &'static str {
    match signal {
        75.. => "Strong",
        45.. => "Medium",
        _ => "Weak",
    }
}
fn of(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}
fn is(v: &Value, key: &str) -> bool {
    v[key].as_bool() == Some(true)
}

pub fn page(part: &str) -> Result<Page, String> {
    match part.split_once(':') {
        Some(("saved", name)) => return saved(name),
        Some(("card", id)) => return card(id),
        _ => {}
    }
    let mut sections = Vec::new();
    if let Some(radio) = radio(RadioKind::WiFi) {
        let on = is_on(&radio);
        sections.push(Section::new("", vec![Row::switch("wifi", "Wi-Fi", on)]));
        if let Some(wifi) = Wifi::open().filter(|_| on) {
            sections.extend(wireless(&wifi));
        }
    }
    let cards: Vec<Row> = objects(CARDS)
        .unwrap_or_default()
        .iter()
        .map(|c| {
            let state = if is(c, "up") {
                format!("Connected · {}", of(c, "ip"))
            } else {
                "Not connected".to_owned()
            };
            Row::item(
                format!("card:{}", of(c, "id")),
                of(c, "name"),
                "cable",
                state,
                is(c, "up"),
                vec![],
            )
            .opens(format!("network/card:{}", of(c, "id")))
        })
        .collect();
    if !cards.is_empty() {
        sections.push(Section::new("Connections", cards));
    }
    let mut vpns: Vec<Row> = objects(VPNS)
        .unwrap_or_default()
        .iter()
        .map(|v| {
            let (name, on) = (of(v, "name"), is(v, "on"));
            let change = if on {
                Button::new("down", "Disconnect")
            } else {
                Button::new("up", "Connect").main()
            };
            let remove = Button::new("remove", "Remove").sure(format!("Remove the VPN {name}?"));
            Row::item(
                format!("vpn:{name}"),
                &name,
                "vpn",
                if on {
                    "Connected".to_owned()
                } else {
                    of(v, "server")
                },
                on,
                vec![change, remove],
            )
        })
        .collect();
    vpns.push(Row::item(
        "vpn-new",
        "Add a VPN",
        "add",
        "By the address of its server",
        false,
        vec![Button::new("add", "Add").ask("Address of the server", false)],
    ));
    sections.push(Section::new("VPN", vpns));
    let on = PROXY.is("ProxyEnable", false);
    sections.push(Section::new(
        "Proxy",
        vec![
            Row::switch("proxy", "Use a proxy", on),
            Row::text(
                "proxy-server",
                "Address",
                PROXY.text("ProxyServer"),
                "192.168.1.10:8080",
            ),
            Row::text(
                "proxy-but",
                "Not for",
                PROXY.text("ProxyOverride"),
                "localhost;*.local",
            ),
        ],
    ));
    Ok(Page {
        sections,
        live: false,
    })
}

fn wireless(wifi: &Wifi) -> Vec<Section> {
    let own = wifi.saved();
    let near = match wifi.near() {
        Ok(near) => near,
        Err(why) => return vec![Section::new("Networks nearby", vec![Row::info(why, "")])],
    };
    let mut rows: Vec<Row> = near
        .iter()
        .map(|n| {
            let known = !n.profile.is_empty();
            let button = if n.on {
                Button::new("down", "Disconnect")
            } else if known || !n.safe {
                Button::new("up", "Connect").main()
            } else {
                Button::new("join", "Join").ask("Password", true).main()
            };
            let mut state = strength(n.signal).to_owned();
            if n.on {
                state = format!("Connected · {state}");
            } else if !n.safe {
                state.push_str(" · Open");
            }
            let row = Row::item(
                format!("near:{}", n.name),
                &n.name,
                "wifi",
                state,
                n.on,
                vec![button],
            );
            if known {
                row.opens(format!("network/saved:{}", n.profile))
            } else {
                row
            }
        })
        .collect();
    rows.push(Row::item(
        "hidden",
        "Another network",
        "wifi",
        "One that does not show its name",
        false,
        vec![Button::new("join", "Join").ask("Name, a space, then the password", true)],
    ));
    rows.push(Row::item(
        "scan",
        "Look again",
        "search",
        "",
        false,
        vec![Button::new("scan", "Search")],
    ));
    let mut sections = vec![Section::new("Networks nearby", rows)];
    let far: Vec<Row> = own
        .iter()
        .filter(|p| !near.iter().any(|n| n.profile == **p))
        .map(|name| {
            let forget = Button::new("forget", "Forget").sure(format!(
                "Forget {name}? You need its password to join again."
            ));
            Row::item(
                format!("saved:{name}"),
                name,
                "wifi",
                "Not nearby",
                false,
                vec![forget],
            )
            .opens(format!("network/saved:{name}"))
        })
        .collect();
    if !far.is_empty() {
        sections.push(Section::new("Saved networks", far));
    }
    sections
}

/// The text of a picture that phones understand.
fn shared(name: &str, password: &str) -> String {
    let safe = |t: &str| {
        t.chars().fold(String::new(), |mut all, c| {
            if "\\;,:\"".contains(c) {
                all.push('\\');
            }
            all.push(c);
            all
        })
    };
    let kind = if password.is_empty() { "nopass" } else { "WPA" };
    format!("WIFI:T:{kind};S:{};P:{};;", safe(name), safe(password))
}

fn saved(name: &str) -> Result<Page, String> {
    let wifi = Wifi::open().ok_or("This PC has no Wi-Fi")?;
    let xml = wifi.profile(name).ok_or("That is not there any more")?;
    let password = element(&xml, "keyMaterial").unwrap_or_default();
    let by_itself = element(&xml, "connectionMode").as_deref() == Some("auto");
    let mut rows = vec![
        Row::switch("auto", "Connect by itself", by_itself),
        Row::item(
            "forget",
            "Forget this network",
            "wifi",
            "",
            false,
            vec![Button::new("forget", "Forget").sure(format!(
                "Forget {name}? You need its password to join again."
            ))],
        ),
    ];
    let open = element(&xml, "authentication").as_deref() == Some("open");
    // Windows gives the password only to an administrator.
    if open || element(&xml, "protected").as_deref() == Some("false") {
        let code = QrCode::new(shared(name, &password)).map_err(|error| error.to_string())?;
        rows.push(Row {
            id: String::new(),
            label: "Share it".to_owned(),
            note: "Point the camera of a phone at it".to_owned(),
            kind: Kind::Picture {
                svg: code.render::<svg::Color>().min_dimensions(200, 200).build(),
            },
        });
    }
    Ok(Page {
        sections: vec![Section::new("", rows)],
        live: false,
    })
}

fn card(id: &str) -> Result<Page, String> {
    let all = objects(CARDS)?;
    let c = all
        .iter()
        .find(|c| of(c, "id") == id)
        .ok_or("That is not there any more")?;
    Ok(Page {
        sections: vec![
            Section::new(
                "",
                vec![
                    Row::info("Address", of(c, "ip")),
                    Row::info("Router", of(c, "gate")),
                    Row::info("Names are looked up at", of(c, "dns")),
                ],
            ),
            Section::new(
                "Change",
                vec![
                    Row::choice(
                        "dns",
                        "Name servers",
                        "",
                        [
                            ("", "Choose…"),
                            ("auto", "Those of the network"),
                            ("1.1.1.1,1.0.0.1", "Cloudflare"),
                            ("8.8.8.8,8.8.4.4", "Google"),
                            ("9.9.9.9,149.112.112.112", "Quad9"),
                        ],
                    ),
                    Row::text("own-dns", "Others", "", "1.1.1.1, 8.8.8.8"),
                ],
            )
            .note("Windows asks for your permission before a change"),
        ],
        live: false,
    })
}

/// Addresses with commas between them, or nothing if one of them is none.
fn servers(text: &str) -> Option<String> {
    let all: Option<Vec<String>> = text
        .split(',')
        .map(|a| {
            a.trim()
                .parse::<std::net::IpAddr>()
                .ok()
                .map(|a| format!("'{a}'"))
        })
        .collect();
    all.map(|a| a.join(","))
}

fn proxy_changed() {
    // SAFETY: both of them take nothing.
    unsafe {
        InternetSetOptionW(null(), INTERNET_OPTION_SETTINGS_CHANGED, null(), 0);
        InternetSetOptionW(null(), INTERNET_OPTION_REFRESH, null(), 0);
    }
}

pub fn act(part: &str, what: &Use) -> Done {
    let wifi = || Wifi::open().ok_or_else(|| "This PC has no Wi-Fi".to_owned());
    if let Some(name) = part.strip_prefix("saved:") {
        return match what.row {
            "forget" => wifi()?.forget(name).and_then(|()| done()),
            "auto" => {
                let wifi = wifi()?;
                let xml = wifi.profile(name).ok_or("That is not there any more")?;
                let mode = |m: &str| format!("<connectionMode>{m}</connectionMode>");
                let (from, to) = if what.on() {
                    ("manual", "auto")
                } else {
                    ("auto", "manual")
                };
                wifi.save(&xml.replace(&mode(from), &mode(to)))?;
                done()
            }
            _ => unknown(),
        };
    }
    if let Some(id) = part.strip_prefix("card:") {
        let id: u32 = id.parse().map_err(|_| "That is not there any more")?;
        let set = match what.value {
            "" => return done(),
            "auto" => "-ResetServerAddresses".to_owned(),
            list => format!(
                "-ServerAddresses {}",
                servers(list).ok_or("An address looks like 1.1.1.1")?
            ),
        };
        admin(&format!(
            "Set-DnsClientServerAddress -InterfaceIndex {id} {set}; Clear-DnsClientCache"
        ))?;
        return done();
    }
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("wifi", _) => turn(
            &radio(RadioKind::WiFi).ok_or("This PC has no Wi-Fi")?,
            what.on(),
        )?,
        ("scan", _) => {
            wifi()?.scan()?;
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
        ("near", name) => {
            let wifi = wifi()?;
            let near = wifi.near()?;
            let n = near
                .iter()
                .find(|n| n.name == name)
                .ok_or("That network is not nearby any more")?;
            match what.action {
                "down" => wifi.disconnect()?,
                "up" if !n.profile.is_empty() => wifi.connect(&n.profile)?,
                _ => {
                    wifi.save(&description(name, what.value, n.sae, false))?;
                    wifi.connect(name)?;
                    return joined(&wifi, name);
                }
            }
        }
        ("hidden", _) => {
            let (name, password) = what
                .value
                .trim()
                .rsplit_once(' ')
                .unwrap_or((what.value.trim(), ""));
            let wifi = wifi()?;
            wifi.save(&description(name.trim(), password, false, true))?;
            wifi.connect(name.trim())?;
            return joined(&wifi, name.trim());
        }
        ("saved", name) => wifi()?.forget(name)?,
        ("vpn", name) => match what.action {
            "up" => drop(run("rasdial.exe", &[name])?),
            "down" => drop(run("rasdial.exe", &[name, "/disconnect"])?),
            "remove" => drop(powershell(&format!(
                "Remove-VpnConnection -Name {} -Force",
                text(name)
            ))?),
            _ => return unknown(),
        },
        ("vpn-new", _) => {
            let server = text(what.value.trim());
            powershell(&format!(
                "Add-VpnConnection -Name {server} -ServerAddress {server} -RememberCredential -Force"
            ))?;
        }
        ("proxy", _) => {
            PROXY.set_number("ProxyEnable", u32::from(what.on()))?;
            proxy_changed();
        }
        ("proxy-server", _) => {
            PROXY.set_text("ProxyServer", what.value.trim())?;
            proxy_changed();
        }
        ("proxy-but", _) => {
            PROXY.set_text("ProxyOverride", what.value.trim())?;
            proxy_changed();
        }
        _ => return unknown(),
    }
    done()
}

/// Waits whether a new network lets this PC in; a wrong password is not kept.
fn joined(wifi: &Wifi, name: &str) -> Done {
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(600));
        if wifi
            .near()
            .is_ok_and(|all| all.iter().any(|n| n.name == name && n.on))
        {
            return Ok(format!("Connected to {name}"));
        }
    }
    let _ = wifi.forget(name);
    Err(format!(
        "{name} did not let this PC in. Is the password right?"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_reach_the_script() {
        assert_eq!(
            servers("1.1.1.1, 8.8.8.8").as_deref(),
            Some("'1.1.1.1','8.8.8.8'")
        );
        assert_eq!(
            servers("2606:4700:4700::1111").as_deref(),
            Some("'2606:4700:4700::1111'")
        );
        assert_eq!(servers("1.1.1.1; calc"), None);
    }

    #[test]
    fn the_shared_text_keeps_odd_signs() {
        assert_eq!(shared("a;b", "c:d"), "WIFI:T:WPA;S:a\\;b;P:c\\:d;;");
        assert_eq!(shared("x", ""), "WIFI:T:nopass;S:x;P:;;");
    }
}
