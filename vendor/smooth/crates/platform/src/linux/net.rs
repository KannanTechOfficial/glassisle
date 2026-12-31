use super::run::{ask, follow, tell, tell_secret};
use crate::vpn::Vpn;
use crate::Post;
pub use smooth_core::bluetooth::Bluetooth;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Wifi {
    pub ssid: String,
    /// 0–100.
    pub signal: u32,
    pub secure: bool,
    pub known: bool,
    pub connected: bool,
    /// What Windows calls it; not always the name of the network.
    pub profile: String,
}

/// What a Bluetooth device was asked to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub device: u128,
    pub connect: bool,
    /// It has not done it.
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Net {
    pub online: bool,
    /// Name of the connection; the network's name on Wi-Fi.
    pub name: String,
    pub wireless: bool,
    /// 0–4.
    pub bars: u8,
    /// `None`: this computer has no such radio.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// Whether everything that sends is off. `None`: nothing here does.
    pub airplane: Option<bool>,
    /// Airplane mode, chosen in Windows or here. Wi-Fi and Bluetooth can still be switched on in that of Windows.
    pub flight: bool,
    /// Whether the connection is shared, as far as that is watched.
    pub hotspot: Option<bool>,
    /// Also only those that are watched.
    pub vpns: Vec<Vpn>,
    /// The one that is being connected, or let go.
    pub dialing: Option<(String, bool)>,
    pub networks: Vec<Wifi>,
    pub scanning: bool,
    /// Windows wants the location permission before it lists networks.
    pub blocked: bool,
    /// The network that is being joined right now.
    pub joining: Option<String>,
    /// The network that could not be joined last time.
    pub failed: Option<String>,
    pub devices: Vec<Bluetooth>,
    /// What they have not done yet, or not at all.
    pub asked: Vec<Asked>,
    /// How many times something was switched on or off here. What was read before the last of them is out of date.
    pub switched: u32,
}

impl Net {
    /// Leave the switches as they are shown, because this was read before one of them was used.
    pub fn keep_switches(&mut self, shown: &Net) {
        (self.wifi, self.bluetooth) = (shown.wifi, shown.bluetooth);
        (self.airplane, self.hotspot) = (shown.airplane, shown.hotspot);
    }
    pub fn asked(&self, d: &Bluetooth) -> Option<Asked> {
        self.asked.iter().find(|a| a.device == d.container).copied()
    }
    fn ask(&mut self, device: u128, connect: bool) {
        self.asked.retain(|a| a.device != device);
        self.asked.push(Asked { device, connect, failed: false });
    }
    /// It has not done it in time. A late answer to an earlier question changes nothing.
    fn in_vain(&mut self, device: u128, connect: bool) {
        for a in self.asked.iter_mut().filter(|a| a.device == device && a.connect == connect) {
            a.failed = true;
        }
    }
    fn join(&mut self, ssid: &str) {
        (self.joining, self.failed) = (Some(ssid.into()), None);
    }
    /// How joining went. A late answer about another network says nothing about the one that is being joined now.
    fn joined(&mut self, ssid: &str, ok: bool) {
        if self.joining.as_deref() == Some(ssid) {
            self.joining = None;
            self.failed = (!ok).then(|| ssid.into());
        }
    }
    /// That it could not be joined was about the password that is gone now.
    fn forgotten(&mut self, ssid: &str) {
        self.failed.take_if(|f| f == ssid);
    }
}

/// What is read only while somebody looks at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub hotspot: bool,
    pub vpn: bool,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    /// Look around for Wi-Fi networks.
    Scan,
    Scanned(Instant),
    /// List paired Bluetooth devices.
    Devices,
    /// Say when one of them connects or leaves.
    WatchDevices(bool),
    WifiPower(bool),
    BluetoothPower(bool),
    /// Switch off everything that sends, or bring back what was on.
    Airplane(bool),
    Hotspot(bool),
    /// Connect a VPN, or let it go.
    Vpn(String, bool),
    /// Whether that worked.
    Dialed(String, bool),
    Watch(Watch),
    /// Connect a paired device, or let it go.
    Ask(u128, bool),
    /// See whether it has done so; so many looks are left.
    Asked(u128, bool, u8),
    Connect(String, Option<String>),
    /// See whether joining this network has worked; so many looks are left, whether to forget on failure, and which attempt it was.
    Check(String, u8, bool, u32),
    Disconnect,
    /// Drop what Windows has saved about this network, and leave it.
    Forget(String),
}

/// The fields of a line of `nmcli -t`: a colon within one has a stroke before it.
fn fields(line: &str) -> Vec<String> {
    let (mut out, mut one, mut taken) = (vec![], String::new(), false);
    for c in line.chars() {
        match c {
            '\\' if !taken => taken = true,
            ':' if !taken => out.push(std::mem::take(&mut one)),
            c => {
                one.push(c);
                taken = false;
            }
        }
    }
    out.push(one);
    out
}
fn lines(args: &[&str]) -> Vec<Vec<String>> {
    ask("nmcli", args).unwrap_or_default().lines().map(fields).collect()
}
/// Where the radio is. It has another number after it was pulled out and put in again.
static RADIO: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
fn radio() -> String {
    let r = RADIO.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if r.is_empty() {
        "/org/bluez/hci0".into()
    } else {
        r
    }
}
/// One that is on goes first.
fn adapter(v: &serde_json::Value) -> Option<String> {
    let all = v["data"][0].as_object()?;
    let mut all: Vec<_> = all.iter().filter(|(_, a)| a["org.bluez.Adapter1"].is_object()).map(|(p, a)| (a["org.bluez.Adapter1"]["Powered"]["data"] != true, p.clone())).collect();
    all.sort();
    all.into_iter().next().map(|a| a.1)
}

/// Paired devices as BlueZ has them, and where.
fn paired() -> Vec<(String, Bluetooth)> {
    let said = ask("busctl", &["--system", "--json=short", "--timeout=2", "call", "org.bluez", "/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects"]).unwrap_or_default();
    let all = serde_json::from_str(&said).unwrap_or_default();
    *RADIO.lock().unwrap_or_else(|e| e.into_inner()) = adapter(&all).unwrap_or_default();
    devices(&all)
}
fn devices(v: &serde_json::Value) -> Vec<(String, Bluetooth)> {
    let one = |(path, all): (&String, &serde_json::Value)| {
        let d = &all["org.bluez.Device1"];
        let of = |k: &str| &d[k]["data"];
        if of("Paired") != true {
            return None;
        }
        let class = of("Class").as_u64().map(|c| ((c >> 8 & 0x1F) as u16, (c >> 2 & 0x3F) as u16));
        let kind = smooth_core::bluetooth::kind(class, of("Appearance").as_u64().map(|a| a as u16));
        // Its address is a number as good as any.
        let container = u128::from_str_radix(&of("Address").as_str()?.replace(':', ""), 16).ok()?;
        // Those that play or record.
        let audio = of("UUIDs").as_array().into_iter().flatten().filter_map(|u| u.as_str()).any(|u| ["0000110b", "0000111e", "00001108", "0000184e"].iter().any(|s| u.starts_with(s)));
        let battery = all["org.bluez.Battery1"]["Percentage"]["data"].as_u64().map(|p| p as u8);
        Some((path.clone(), Bluetooth { name: of("Alias").as_str().unwrap_or_default().into(), connected: of("Connected") == true, battery, kind, container, audio }))
    };
    let mut out: Vec<_> = v["data"][0].as_object().into_iter().flatten().filter_map(one).collect();
    out.sort_by(|a, b| b.1.connected.cmp(&a.1.connected).then_with(|| a.1.name.cmp(&b.1.name)));
    out
}

/// How NetworkManager and BlueZ see it.
fn look(scan: &str) -> Net {
    let mut n = Net::default();
    let general = lines(&["-t", "-f", "STATE,WIFI-HW,WIFI,CONNECTIVITY", "general"]);
    let g = general.first().cloned().unwrap_or_default();
    let on = |i: usize| g.get(i).is_some_and(|v| v == "enabled");
    n.online = g.first().is_some_and(|s| s.starts_with("connected")) && !g.get(3).is_some_and(|c| ["portal", "limited", "none"].contains(&c.as_str()));
    let devices = lines(&["-t", "-f", "TYPE,STATE,CONNECTION", "device"]);
    let up = |kind: &str| devices.iter().find(|d| d.len() == 3 && d[0] == kind && d[1] == "connected").map(|d| d[2].clone());
    if devices.iter().any(|d| d[0] == "wifi") {
        n.wifi = Some(on(1) && on(2));
        let known: Vec<String> = lines(&["-t", "-f", "TYPE,NAME", "connection"]).into_iter().filter(|c| c[0].contains("wireless")).filter_map(|c| c.into_iter().nth(1)).collect();
        for w in lines(&["-t", "-f", "IN-USE,SIGNAL,SECURITY,SSID", "device", "wifi", "list", "--rescan", scan]) {
            let [used, signal, security, ssid] = &w[..] else { continue };
            let one = Wifi {
                ssid: ssid.clone(),
                signal: signal.parse().unwrap_or(0),
                secure: !security.is_empty() && security != "--",
                known: known.contains(ssid),
                connected: used == "*",
                profile: ssid.clone(),
            };
            match n.networks.iter_mut().find(|x| x.ssid == one.ssid) {
                _ if ssid.is_empty() => {}
                // The same network from several stations.
                Some(x) => {
                    (x.signal, x.connected) = if x.connected {
                        (x.signal, true)
                    } else if one.connected {
                        (one.signal, true)
                    } else {
                        (x.signal.max(one.signal), false)
                    }
                }
                None => n.networks.push(one),
            }
        }
        // It may have been given another name than the network has.
        if let (Some(p), Some(w)) = (up("wifi"), n.networks.iter_mut().find(|w| w.connected)) {
            (w.profile, w.known) = (p, true);
        }
        n.networks.sort_by_key(|w| (!w.connected, !w.known, std::cmp::Reverse(w.signal)));
    }
    // A cable goes first, as it does for the system.
    if let Some(name) = up("ethernet") {
        n.name = name;
    } else if let Some(name) = up("wifi") {
        n.wireless = true;
        n.bars = n.networks.iter().find(|w| w.connected).map_or(4, |w| (w.signal as f32 / 25.0).ceil().clamp(1.0, 4.0) as u8);
        n.name = name;
    }
    n.devices = paired().into_iter().map(|d| d.1).collect();
    n.bluetooth = ask("busctl", &["get-property", "org.bluez", &radio(), "org.bluez.Adapter1", "Powered"]).map(|v| v.trim() == "b true");
    n.vpns = lines(&["-t", "-f", "TYPE,STATE,NAME", "connection"])
        .into_iter()
        .filter(|c| c.len() == 3 && (c[0] == "vpn" || c[0] == "wireguard"))
        .map(|c| Vpn { name: c[2].clone(), connected: c[1] == "activated" })
        .collect();
    n
}

/// Tells of every change, and does what it is sent.
pub fn start(post: Post<Net>, changed: Post<()>) -> Sender<Cmd> {
    let (send, get) = channel();
    for (program, args) in [("nmcli", &["monitor"][..]), ("dbus-monitor", &["--system", "--profile", "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties'"])] {
        let look = send.clone();
        follow(program, args, move |_| {
            let _ = look.send(Cmd::Refresh);
        });
    }
    std::thread::spawn(move || {
        let mut said: Option<Net> = None;
        let mut next = VecDeque::from([Cmd::Refresh]);
        let mut failed = None;
        let mut vain = None;
        while let Some(cmd) = next.pop_front().or_else(|| get.recv().ok()) {
            // What did not work is told until something else is tried.
            if matches!(cmd, Cmd::Connect(..) | Cmd::Disconnect | Cmd::WifiPower(_)) {
                failed = None;
            }
            if matches!(cmd, Cmd::Ask(..) | Cmd::BluetoothPower(_)) {
                vain = None;
            }
            // Others show at once what they hope for. They are told how it is in any case.
            let asked = !matches!(cmd, Cmd::Refresh);
            let mut scan = if matches!(cmd, Cmd::Devices) { "auto" } else { "no" };
            let onoff = |on: bool| if on { "on" } else { "off" };
            match cmd {
                Cmd::Refresh => {
                    // Changes come in crowds.
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    next.extend(get.try_iter().filter(|c| !matches!(c, Cmd::Refresh)));
                }
                Cmd::Scan => {
                    if let Some(s) = &said {
                        post(Net { scanning: true, ..s.clone() });
                    }
                    scan = "yes";
                }
                Cmd::WifiPower(on) => {
                    tell("nmcli", &["radio", "wifi", onoff(on)]);
                }
                Cmd::BluetoothPower(on) => {
                    tell("busctl", &["set-property", "org.bluez", &radio(), "org.bluez.Adapter1", "Powered", "b", if on { "true" } else { "false" }]);
                }
                Cmd::Connect(ssid, password) => {
                    if let Some(s) = &said {
                        post(Net { joining: Some(ssid.clone()), ..s.clone() });
                    }
                    let done = match password {
                        Some(p) => tell_secret("nmcli", &["--ask", "device", "wifi", "connect", &ssid], &p),
                        None => tell("nmcli", &["connection", "up", "id", &ssid]) || tell("nmcli", &["device", "wifi", "connect", &ssid]),
                    };
                    failed = (!done).then_some(ssid);
                }
                Cmd::Disconnect => {
                    if let Some(w) = said.as_ref().and_then(|s| s.networks.iter().find(|w| w.connected)) {
                        tell("nmcli", &["connection", "down", "id", &w.profile]);
                    }
                }
                Cmd::Ask(id, on) => {
                    if let Some(s) = &said {
                        let mut s = s.clone();
                        s.ask(id, on);
                        post(s);
                    }
                    let path = paired().into_iter().find(|d| d.1.container == id).map(|d| d.0).unwrap_or_default();
                    // Looking for something that is switched off takes a while.
                    if !tell("busctl", &["--system", "--timeout=25", "call", "org.bluez", &path, "org.bluez.Device1", if on { "Connect" } else { "Disconnect" }]) {
                        vain = Some((id, on));
                    }
                }
                Cmd::Vpn(name, on) => {
                    tell("nmcli", &["connection", if on { "up" } else { "down" }, "id", &name]);
                }
                _ => {}
            }
            let mut n = look(scan);
            n.failed = failed.clone();
            if let Some((id, on)) = vain.clone() {
                n.ask(id.clone(), on);
                n.in_vain(id, on);
            }
            if asked || said.as_ref() != Some(&n) {
                said = Some(n.clone());
                post(n);
                changed(());
            }
        }
    });
    send
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paired_devices_count() {
        let v = serde_json::json!({"data": [{
            "/a": {"org.bluez.Device1": {"Paired": {"data": true}, "Connected": {"data": true}, "Alias": {"data": "Buds"}, "Address": {"data": "88:0E:85:C6:29:F6"}, "Class": {"data": 0x240404}, "UUIDs": {"data": ["0000110b-0000-1000-8000-00805f9b34fb"]}}, "org.bluez.Battery1": {"Percentage": {"data": 70}}},
            "/b": {"org.bluez.Device1": {"Paired": {"data": false}, "Address": {"data": "00:00:00:00:00:01"}}},
            "/c": {"org.bluez.Adapter1": {}}}]});
        let all = devices(&v);
        assert_eq!(all.len(), 1);
        let b = &all[0].1;
        assert_eq!((b.name.as_str(), b.connected, b.battery, b.audio, b.container), ("Buds", true, Some(70), true, 0x880E85C629F6));
        assert_eq!(b.kind, smooth_core::bluetooth::DeviceKind::Headphones);
    }
}
