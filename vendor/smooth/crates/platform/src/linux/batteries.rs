#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    Controller,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// The same for a mouse and its cable.
    pub key: String,
    pub name: String,
    pub kind: Kind,
    /// `None`: it has not said yet.
    pub percent: Option<u8>,
    pub charging: bool,
    /// Asleep, switched off or out of reach: the number is the last one it gave.
    pub away: bool,
    /// It only knows a few steps, such as "low".
    pub rough: bool,
}

pub enum Cmd {
    /// Whether anybody wants to know.
    On(bool),
    Look,
}

/// What UPower knows of them. Bluetooth tells it as well.
fn look() -> Vec<Device> {
    use serde_json::Value;
    let call = |path: &str, args: &[&str]| -> Option<Value> {
        let mut all = vec!["--system", "--json=short", "--timeout=2", "call", "org.freedesktop.UPower", path];
        all.extend(args);
        serde_json::from_str::<Value>(&super::run::ask("busctl", &all)?).ok()?["data"].get(0).cloned()
    };
    let paths = call("/org/freedesktop/UPower", &["org.freedesktop.UPower", "EnumerateDevices"]).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let of = |p: &Value| device(p.as_str()?, &call(p.as_str()?, &["org.freedesktop.DBus.Properties", "GetAll", "s", "org.freedesktop.UPower.Device"])?);
    let mut v: Vec<Device> = paths.iter().filter_map(of).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}
fn device(path: &str, v: &serde_json::Value) -> Option<Device> {
    let of = |k: &str| &v[k]["data"];
    // That of the computer itself, and what charges it.
    if of("PowerSupply") == true || matches!(of("Type").as_u64(), Some(1..=3)) {
        return None;
    }
    let kind = match of("Type").as_u64()? {
        5 => Kind::Mouse,
        6 => Kind::Keyboard,
        12 => Kind::Controller,
        17 | 19 => Kind::Headset,
        _ => Kind::Other,
    };
    // Some know only steps: 3 is low, 4 critical, 6 normal, 7 high and 8 full.
    let rough = of("BatteryLevel").as_u64().filter(|l| *l > 1);
    let percent = match rough {
        Some(l) => Some([0, 0, 0, 15, 5, 0, 55, 80, 100].get(l as usize).copied().unwrap_or(50)),
        None => of("Percentage").as_f64().map(|p| p.clamp(0.0, 100.0) as u8),
    };
    let serial = of("Serial").as_str().filter(|s| !s.is_empty()).unwrap_or(path);
    let model = of("Model").as_str().filter(|s| !s.is_empty()).unwrap_or("Bluetooth");
    Some(Device { key: serial.into(), name: model.into(), kind, percent, charging: of("State") == 1, away: of("IsPresent") == false, rough: rough.is_some() })
}
pub fn start(post: crate::Post<Vec<Device>>) -> std::sync::mpsc::Sender<Cmd> {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;
    let (send, get) = channel();
    std::thread::spawn(move || {
        let (mut on, mut said) = (true, None);
        loop {
            if on {
                let now = look();
                if said.as_ref() != Some(&now) {
                    said = Some(now.clone());
                    post(now);
                }
            }
            match get.recv_timeout(Duration::from_secs(20)) {
                Ok(Cmd::On(yes)) => on = yes,
                Ok(Cmd::Look) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    send
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_mouse_is_one_and_the_laptop_is_not() {
        let v = |t: u8, own: bool| serde_json::json!({"Type": {"data": t}, "PowerSupply": {"data": own}, "Percentage": {"data": 18.0}, "BatteryLevel": {"data": 1}, "State": {"data": 0}, "Model": {"data": "M"}, "Serial": {"data": "E3"}, "IsPresent": {"data": true}});
        assert_eq!(device("/a", &v(2, true)), None);
        assert_eq!(device("/a", &v(5, false)), Some(Device { key: "E3".into(), name: "M".into(), kind: Kind::Mouse, percent: Some(18), charging: false, away: false, rough: false }));
    }
}
