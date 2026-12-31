// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Wi-Fi, cable and VPN, through NetworkManager.

use super::tools::{ask, with_input};
use super::{Done, Use, done, unknown};
use crate::{Button, Kind, Page, Row, Section};

/// The parts of a line of `nmcli -t`. A colon in a name has a backslash before it.
fn parts(line: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => all
                .last_mut()
                .into_iter()
                .for_each(|p| p.extend(letters.next())),
            ':' => all.push(String::new()),
            other => all.last_mut().into_iter().for_each(|p| p.push(other)),
        }
    }
    all
}

fn table(args: &[&str]) -> Vec<Vec<String>> {
    let mut all = vec!["-t"];
    all.extend(args);
    let said = ask("nmcli", &all).unwrap_or_default();
    said.lines()
        .filter(|line| !line.is_empty())
        .map(parts)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Near {
    name: String,
    signal: u32,
    locked: bool,
    company: bool,
    used: bool,
}

/// One of each name, the strongest.
fn nearby(lines: Vec<Vec<String>>) -> Vec<Near> {
    let mut all: Vec<Near> = Vec::new();
    for line in lines {
        let [used, name, signal, security] = line.as_slice() else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let near = Near {
            name: name.clone(),
            signal: signal.parse().unwrap_or(0),
            locked: !security.is_empty() && security != "--",
            company: security.contains("802.1X"),
            used: used == "*",
        };
        match all.iter_mut().find(|n| n.name == near.name) {
            Some(known) => {
                known.used |= near.used;
                known.signal = known.signal.max(near.signal);
            }
            None => all.push(near),
        }
    }
    all.sort_by_key(|n| (!n.used, std::cmp::Reverse(n.signal)));
    all
}

struct Known {
    id: String,
    name: String,
    kind: String,
    active: bool,
}

fn known() -> Vec<Known> {
    table(&["-f", "UUID,NAME,TYPE,ACTIVE", "connection", "show"])
        .into_iter()
        .filter_map(|line| {
            let [id, name, kind, active] = <[String; 4]>::try_from(line).ok()?;
            Some(Known {
                id,
                name,
                kind,
                active: active == "yes",
            })
        })
        .filter(|k| {
            ["802-11-wireless", "802-3-ethernet", "vpn", "wireguard"].contains(&k.kind.as_str())
        })
        .collect()
}

pub fn page(part: &str) -> Result<Page, String> {
    if let Some(id) = part.strip_suffix("/share") {
        return share(id);
    }
    if !part.is_empty() {
        return one(part);
    }
    let wifi = ask("nmcli", &["-t", "radio", "wifi"])
        .map_err(|_| "NetworkManager is not running".to_owned())?;
    let has_wifi = table(&["-f", "TYPE", "device"])
        .iter()
        .any(|line| line.first().is_some_and(|kind| kind == "wifi"));
    let on = wifi.trim() == "enabled";
    let known = known();
    let mut sections = Vec::new();
    if has_wifi {
        sections.push(Section::new("", vec![Row::switch("wifi", "Wi-Fi", on)]));
    }
    if has_wifi && on {
        let near = nearby(table(&[
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "no",
        ]));
        let mut rows: Vec<Row> = near.iter().map(|n| network(n, &known)).collect();
        rows.push(Row::item(
            "hidden",
            "Another network",
            "wifi",
            "One that does not show its name",
            false,
            vec![Button::new("join", "Join").ask("Name of the network", false)],
        ));
        rows.push(Row::item(
            "scan",
            "Look again",
            "search",
            "",
            false,
            vec![Button::new("scan", "Search")],
        ));
        sections.push(Section::new("Networks nearby", rows));
        let away: Vec<Row> = known
            .iter()
            .filter(|k| k.kind == "802-11-wireless" && !near.iter().any(|n| n.name == k.name))
            .map(|k| {
                Row::item(
                    &k.id,
                    &k.name,
                    "wifi",
                    "Not nearby",
                    false,
                    vec![forget(&k.name)],
                )
                .opens(format!("network/{}", k.id))
            })
            .collect();
        if !away.is_empty() {
            sections.push(Section::new("Saved networks", away));
        }
    }
    for (title, kinds, icon) in [
        ("Cable", &["802-3-ethernet"][..], "cable"),
        ("VPN", &["vpn", "wireguard"][..], "shield"),
    ] {
        let mut rows: Vec<Row> = known
            .iter()
            .filter(|k| kinds.contains(&k.kind.as_str()))
            .map(|k| {
                let button = if k.active {
                    Button::new("down", "Disconnect")
                } else {
                    Button::new("up", "Connect").main()
                };
                let state = if k.active {
                    "Connected"
                } else {
                    "Not connected"
                };
                Row::item(&k.id, &k.name, icon, state, k.active, vec![button])
                    .opens(format!("network/{}", k.id))
            })
            .collect();
        if title == "VPN" {
            rows.push(Row::item(
                "import",
                "Add a VPN",
                "add",
                "From the file of your provider (.ovpn or .conf)",
                false,
                vec![Button::new("import", "Add").ask("Path of the file", false)],
            ));
        }
        if !rows.is_empty() {
            sections.push(Section::new(title, rows));
        }
    }
    let mut more = Vec::new();
    if super::tools::has("resolvectl") {
        more.push(
            Row::choice(
                "private",
                "Private DNS",
                private_now(),
                PRIVATE.map(|p| (p.0, p.1)),
            )
            .note("Nobody on the way sees which sites you look up. Switch it off if a hotel Wi-Fi does not show its sign-in page."),
        );
    }
    let (down, up) = moved();
    more.push(Row::info(
        "Since the PC was started",
        format!(
            "{} loaded · {} sent",
            super::drives::size(down),
            super::drives::size(up)
        ),
    ));
    sections.push(Section::new("Internet", more));
    Ok(Page {
        sections,
        live: true,
    })
}

fn forget(name: &str) -> Button {
    Button::new("forget", "Forget").sure(format!(
        "Forget {name}? You need its password to use it again."
    ))
}

fn network(n: &Near, known: &[Known]) -> Row {
    let saved = known
        .iter()
        .find(|k| k.kind == "802-11-wireless" && k.name == n.name);
    let strength = match n.signal {
        70.. => "Strong",
        40.. => "Good",
        _ => "Weak",
    };
    let state = match (n.used, n.locked) {
        (true, _) => format!("Connected · {strength}"),
        (_, true) => format!("{strength} · needs a password"),
        _ => format!("{strength} · open for everybody"),
    };
    let button = if n.used {
        Button::new("down", "Disconnect")
    } else if saved.is_some() || !n.locked {
        Button::new("join", "Connect").main()
    } else {
        Button::new("join", "Connect").ask("Password", true).main()
    };
    let row = Row::item(
        format!("ssid:{}", n.name),
        &n.name,
        "wifi",
        state,
        n.used,
        if n.company && saved.is_none() {
            vec![]
        } else {
            vec![button]
        },
    );
    match saved {
        Some(k) => row.opens(format!("network/{}", k.id)),
        None if n.company => {
            row.note("The network of a company or school. It needs the settings from its IT staff.")
        }
        None => row,
    }
}

fn field(id: &str, name: &str) -> String {
    let said = ask("nmcli", &["-g", name, "connection", "show", id]).unwrap_or_default();
    parts(said.trim()).join(":")
}

fn one(id: &str) -> Result<Page, String> {
    let known = known().into_iter().find(|k| k.id == id);
    let Some(k) = known else {
        return Err("This connection is not there any more".to_owned());
    };
    let wifi = k.kind == "802-11-wireless";
    let mut first = vec![
        Row::switch(
            "connection.autoconnect",
            "Connect by itself",
            field(id, "connection.autoconnect") == "yes",
        ),
        Row::switch(
            "connection.metered",
            "Limited data",
            field(id, "connection.metered") == "yes",
        )
        .note("Programs then load less by themselves"),
    ];
    if wifi {
        first.push(
            Row::item(
                "share",
                "Share",
                "qr",
                "A code for the camera of a phone",
                false,
                vec![],
            )
            .opens(format!("network/{id}/share")),
        );
        first.push(
            Row::switch(
                "802-11-wireless.cloned-mac-address",
                "Random address",
                field(id, "802-11-wireless.cloned-mac-address") == "random",
            )
            .note("The network cannot recognise this PC the next time"),
        );
    }
    let mut address = vec![
        Row::choice(
            "ipv4.method",
            "Address",
            field(id, "ipv4.method"),
            [
                ("auto", "From the network"),
                ("manual", "Set by hand"),
                ("disabled", "None"),
            ],
        ),
        Row::text(
            "ipv4.addresses",
            "Address by hand",
            field(id, "ipv4.addresses"),
            "192.168.1.20/24",
        ),
        Row::text(
            "ipv4.gateway",
            "Router",
            field(id, "ipv4.gateway"),
            "192.168.1.1",
        ),
        Row::text("ipv4.dns", "DNS", field(id, "ipv4.dns"), "1.1.1.1, 8.8.8.8")
            .note("Empty: from the network"),
        Row::choice(
            "ipv6.method",
            "IPv6",
            field(id, "ipv6.method"),
            [("auto", "From the network"), ("disabled", "Off")],
        ),
    ];
    if k.active {
        address.push(Row::info("Address now", field(id, "IP4.ADDRESS")));
        address.push(Row::item(
            "again",
            "Connect again",
            "refresh",
            "Changes count from then on",
            false,
            vec![Button::new("up", "Connect again").main()],
        ));
    }
    Ok(Page {
        sections: vec![
            Section::new(&k.name, first),
            Section::new("Address", address),
            Section::new(
                "",
                vec![Row::item(
                    "remove",
                    "Remove this connection",
                    "remove",
                    "",
                    false,
                    vec![forget(&k.name)],
                )],
            ),
        ],
        live: false,
    })
}

/// As phones read it from a picture: what has a meaning there gets a backslash.
fn wifi_code(name: &str, password: &str) -> String {
    let safe = |text: &str| -> String {
        text.chars()
            .flat_map(|c| {
                ['\\', ';', ',', ':', '"']
                    .contains(&c)
                    .then_some('\\')
                    .into_iter()
                    .chain([c])
            })
            .collect()
    };
    if password.is_empty() {
        format!("WIFI:T:nopass;S:{};;", safe(name))
    } else {
        format!("WIFI:T:WPA;S:{};P:{};;", safe(name), safe(password))
    }
}

pub fn code_picture(name: &str, password: &str) -> Result<String, String> {
    let code = qrcode::QrCode::new(wifi_code(name, password)).map_err(|error| error.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .build())
}

/// Servers that find the address of a site, with the name on their certificate.
const PRIVATE: [(&str, &str, &str); 4] = [
    ("", "Off", ""),
    (
        "cloudflare",
        "Cloudflare",
        "1.1.1.1#cloudflare-dns.com 1.0.0.1#cloudflare-dns.com",
    ),
    (
        "quad9",
        "Quad9",
        "9.9.9.9#dns.quad9.net 149.112.112.112#dns.quad9.net",
    ),
    (
        "adguard",
        "AdGuard",
        "94.140.14.14#dns.adguard-dns.com 94.140.15.15#dns.adguard-dns.com",
    ),
];
const PRIVATE_FILE: &str = "/etc/systemd/resolved.conf.d/glassisle.conf";

fn private_now() -> &'static str {
    let said = std::fs::read_to_string(PRIVATE_FILE).unwrap_or_default();
    PRIVATE
        .iter()
        .find(|p| !p.2.is_empty() && said.contains(p.2))
        .map_or("", |p| p.0)
}

fn set_private(to: &str) -> Done {
    let Some((_, _, servers)) = PRIVATE.iter().find(|p| p.0 == to) else {
        return unknown();
    };
    let script = if servers.is_empty() {
        "rm -f \"$1\" && systemctl restart systemd-resolved"
    } else {
        "mkdir -p \"${1%/*}\" && printf '[Resolve]\\nDNS=%s\\nDNSOverTLS=yes\\nDomains=~.\\n' \"$2\" > \"$1\" && systemctl restart systemd-resolved"
    };
    ask("pkexec", &["sh", "-c", script, "sh", PRIVATE_FILE, servers])?;
    done()
}

/// Down and up since the PC was started, over real cards only.
fn moved() -> (f64, f64) {
    let mut all = (0.0, 0.0);
    for card in std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = card.path();
        if !path.join("device").exists() {
            continue;
        }
        let bytes = |name: &str| {
            let text = std::fs::read_to_string(path.join("statistics").join(name));
            text.ok()
                .and_then(|t| t.trim().parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        all.0 += bytes("rx_bytes");
        all.1 += bytes("tx_bytes");
    }
    all
}

fn share(id: &str) -> Result<Page, String> {
    let name = field(id, "802-11-wireless.ssid");
    let secret = ask(
        "nmcli",
        &[
            "-s",
            "-g",
            "802-11-wireless-security.psk",
            "connection",
            "show",
            id,
        ],
    )?;
    let secret = parts(secret.trim()).join(":");
    let svg = code_picture(&name, &secret)?;
    let picture = Row::of("", "", Kind::Picture { svg });
    Ok(Page {
        sections: vec![
            Section::new(&name, vec![picture])
                .note("Point the camera of a phone at it. Whoever sees it can use your Wi-Fi."),
        ],
        live: false,
    })
}

pub fn act(part: &str, what: &Use) -> Done {
    if !part.is_empty() {
        return change(part, what);
    }
    if let Some(name) = what.row.strip_prefix("ssid:") {
        return match what.action {
            "down" => {
                let used = known()
                    .into_iter()
                    .find(|k| k.active && k.kind == "802-11-wireless");
                used.map_or_else(unknown, |k| {
                    ask("nmcli", &["connection", "down", "uuid", &k.id]).and_then(|_| done())
                })
            }
            _ => join(name, what.value, false),
        };
    }
    match (what.row, what.action) {
        ("wifi", _) => {
            let to = if what.on() { "on" } else { "off" };
            ask("nmcli", &["radio", "wifi", to])?;
        }
        ("scan", _) => {
            // Twice within a few seconds is refused.
            let _ = ask("nmcli", &["device", "wifi", "rescan"]);
        }
        ("private", _) => return set_private(what.value),
        ("hidden", _) => return join(what.value.trim(), "", true),
        ("import", _) => {
            let file = what.value.trim();
            let kind = if file.ends_with(".conf") {
                "wireguard"
            } else {
                "openvpn"
            };
            ask(
                "nmcli",
                &["connection", "import", "type", kind, "file", file],
            )?;
            return Ok("The VPN was added".to_owned());
        }
        (id, action) => return change(id, &Use { action, ..*what }),
    }
    done()
}

fn join(name: &str, password: &str, hidden: bool) -> Done {
    if name.is_empty() {
        return Err("It needs a name".to_owned());
    }
    let saved = known()
        .into_iter()
        .find(|k| k.kind == "802-11-wireless" && k.name == name);
    let result = match saved {
        Some(k) if password.is_empty() => ask("nmcli", &["connection", "up", "uuid", &k.id]),
        _ => {
            let mut all = vec!["--ask", "device", "wifi", "connect", name];
            if hidden {
                all.extend(["hidden", "yes"]);
            }
            with_input("nmcli", &all, Some(password))
        }
    };
    match result {
        Ok(_) => Ok(format!("Connected to {name}")),
        Err(why) if why.contains("ecrets were required") || why.contains("psk") => {
            Err("The password is not right".to_owned())
        }
        Err(why) => Err(why),
    }
}

fn change(id: &str, what: &Use) -> Done {
    match what.action {
        "up" => ask("nmcli", &["connection", "up", "uuid", id])?,
        "down" => ask("nmcli", &["connection", "down", "uuid", id])?,
        "forget" => {
            ask("nmcli", &["connection", "delete", "uuid", id])?;
            return Ok("Forgotten".to_owned());
        }
        _ => {
            const OPEN: [&str; 8] = [
                "connection.autoconnect",
                "connection.metered",
                "802-11-wireless.cloned-mac-address",
                "ipv4.method",
                "ipv4.addresses",
                "ipv4.gateway",
                "ipv4.dns",
                "ipv6.method",
            ];
            if !OPEN.contains(&what.row) {
                return unknown();
            }
            let value = match (what.row, what.value) {
                ("802-11-wireless.cloned-mac-address", "true") => "random",
                ("802-11-wireless.cloned-mac-address", _) => "",
                ("connection.metered", "false") => "unknown",
                (_, "true") => "yes",
                (_, "false") => "no",
                (_, other) => other.trim(),
            };
            let mut all = vec!["connection", "modify", "uuid", id, what.row, value];
            if what.row == "ipv4.dns" {
                let own = if value.is_empty() { "no" } else { "yes" };
                all.extend(["ipv4.ignore-auto-dns", own]);
            }
            ask("nmcli", &all)?
        }
    };
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_colons_stay_whole() {
        assert_eq!(parts(r"*:My\:Net:80:WPA2"), ["*", "My:Net", "80", "WPA2"]);
        assert_eq!(parts(""), [""]);
    }

    #[test]
    fn each_network_is_listed_once() {
        let line = |used: &str, name: &str, signal: &str| {
            [used, name, signal, "WPA2"].map(str::to_owned).to_vec()
        };
        let all = nearby(vec![
            line(" ", "Home", "40"),
            line(" ", "Cafe", "90"),
            line("*", "Home", "30"),
            line(" ", "", "99"),
        ]);
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[0].name.as_str(), all[0].used, all[0].signal),
            ("Home", true, 40)
        );
    }

    #[test]
    fn phones_can_read_the_code() {
        assert_eq!(
            wifi_code("My;Net", r"a:b\c"),
            r"WIFI:T:WPA;S:My\;Net;P:a\:b\\c;;"
        );
        assert_eq!(wifi_code("Open", ""), "WIFI:T:nopass;S:Open;;");
    }
}
