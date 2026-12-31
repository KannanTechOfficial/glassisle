// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Pairing a Bluetooth device. The device may want a number compared or typed,
//! so BlueZ asks the program that pairs: that is an "agent" on the bus.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath};

use crate::{Button, Row, Section};

const PATH: &str = "/io/github/kannantechofficial/glassisle/agent";
/// Devices give up after about half a minute.
const WAIT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Working,
    /// The same number has to be on the device.
    Compare(String),
    /// It has to be typed on the device.
    Show(String),
    /// It is on the device, or in its manual.
    Type,
    Allow,
    Failed(String),
}

struct Now {
    name: String,
    path: String,
    step: Step,
    answer: Option<Sender<Option<String>>>,
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn now() -> MutexGuard<'static, Option<Now>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn at(step: Step) -> Receiver<Option<String>> {
    let (to, from) = channel();
    if let Some(now) = now().as_mut() {
        (now.step, now.answer) = (step, Some(to));
    }
    from
}

/// Shows it and waits for what is said to it.
fn question(step: Step) -> zbus::fdo::Result<String> {
    let said = at(step).recv_timeout(WAIT).ok().flatten();
    at(Step::Working);
    said.ok_or_else(|| zbus::fdo::Error::AuthFailed("No".to_owned()))
}

struct Agent;

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}
    fn cancel(&self) {}
    #[zbus(name = "RequestPinCode")]
    fn request_pin_code(&self, _device: OwnedObjectPath) -> zbus::fdo::Result<String> {
        question(Step::Type)
    }
    fn request_passkey(&self, _device: OwnedObjectPath) -> zbus::fdo::Result<u32> {
        question(Step::Type)?
            .trim()
            .parse()
            .map_err(|_| zbus::fdo::Error::AuthFailed("Not a number".to_owned()))
    }
    #[zbus(name = "DisplayPinCode")]
    fn display_pin_code(&self, _device: OwnedObjectPath, code: String) {
        at(Step::Show(code));
    }
    fn display_passkey(&self, _device: OwnedObjectPath, key: u32, _entered: u16) {
        at(Step::Show(format!("{key:06}")));
    }
    fn request_confirmation(&self, _device: OwnedObjectPath, key: u32) -> zbus::fdo::Result<()> {
        question(Step::Compare(format!("{key:06}"))).map(drop)
    }
    fn request_authorization(&self, _device: OwnedObjectPath) -> zbus::fdo::Result<()> {
        question(Step::Allow).map(drop)
    }
    fn authorize_service(&self, _device: OwnedObjectPath, _service: String) {}
}

pub fn start(path: &str, name: &str) -> Result<(), String> {
    {
        let mut now = now();
        if now
            .as_ref()
            .is_some_and(|n| !matches!(n.step, Step::Failed(_)))
        {
            return Err("Another device is being paired".to_owned());
        }
        *now = Some(Now {
            name: name.to_owned(),
            path: path.to_owned(),
            step: Step::Working,
            answer: None,
        });
    }
    let path = path.to_owned();
    std::thread::spawn(move || {
        let end = pair(&path).err().map(|error| told(&error));
        let mut now = now();
        match end {
            Some(why) => {
                if let Some(now) = now.as_mut() {
                    (now.step, now.answer) = (Step::Failed(why), None);
                }
            }
            None => *now = None,
        }
    });
    Ok(())
}

fn pair(path: &str) -> zbus::Result<()> {
    let bus = Connection::system()?;
    bus.object_server().at(PATH, Agent)?;
    let agent = ObjectPath::try_from(PATH)?;
    let manager = Proxy::new(&bus, "org.bluez", "/org/bluez", "org.bluez.AgentManager1")?;
    manager.call::<_, _, ()>("RegisterAgent", &(&agent, "KeyboardDisplay"))?;
    let device = Proxy::new(&bus, "org.bluez", path, "org.bluez.Device1")?;
    let paired = device.call::<_, _, ()>("Pair", &());
    if paired.is_ok() {
        // From now on it may connect by itself. Not every device can be connected to.
        let _ = device.set_property("Trusted", true);
        let _ = device.call::<_, _, ()>("Connect", &());
    }
    let _ = manager.call::<_, _, ()>("UnregisterAgent", &(&agent,));
    paired
}

fn told(error: &zbus::Error) -> String {
    let said = error.to_string();
    let why = |part: &str| said.contains(part);
    if why("AuthenticationCanceled") || why("AuthenticationRejected") {
        "Pairing was cancelled"
    } else if why("AuthenticationFailed") {
        "The code was not right"
    } else if why("AuthenticationTimeout") {
        "It took too long"
    } else if why("AlreadyExists") {
        "It is paired already"
    } else {
        "The device did not answer. Is it still in pairing mode?"
    }
    .to_owned()
}

pub fn section() -> Option<Section> {
    let now = now();
    let now = now.as_ref()?;
    let yes = |label| {
        vec![
            Button::new("yes", label).main(),
            Button::new("no", "Cancel"),
        ]
    };
    let (label, state, buttons) = match &now.step {
        Step::Working => ("Pairing…".to_owned(), "Have the device near", vec![]),
        Step::Compare(code) => (code.clone(), "Is this number on the device?", yes("Yes")),
        Step::Show(code) => (code.clone(), "Type this on the device", vec![]),
        Step::Type => (
            "The device has a code".to_owned(),
            "On its screen or in its manual, often 0000",
            vec![
                Button::new("type", "Type it").ask("Code", false).main(),
                Button::new("no", "Cancel"),
            ],
        ),
        Step::Allow => (
            "Allow this device?".to_owned(),
            "It wants to be paired",
            yes("Allow"),
        ),
        Step::Failed(why) => (
            why.clone(),
            "",
            vec![
                Button::new("again", "Try again").main(),
                Button::new("no", "Close"),
            ],
        ),
    };
    Some(Section::new(
        &format!("Pairing with {}", now.name),
        vec![Row::item(
            "pairing",
            label,
            "bluetooth",
            state,
            true,
            buttons,
        )],
    ))
}

pub fn answer(action: &str, value: &str) -> super::Done {
    let mut held = now();
    let Some(now) = held.as_mut() else {
        return super::unknown();
    };
    if matches!(now.step, Step::Failed(_)) {
        let (path, name) = (now.path.clone(), now.name.clone());
        *held = None;
        drop(held);
        if action == "again" {
            start(&path, &name)?;
        }
        return super::done();
    }
    if let Some(answer) = now.answer.take() {
        let _ = answer.send((action != "no").then(|| value.to_owned()));
    }
    super::done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_compared_before_it_is_paired() {
        *now() = Some(Now {
            name: "Keys".into(),
            path: "/x".into(),
            step: Step::Working,
            answer: None,
        });
        for (action, right) in [("yes", true), ("no", false)] {
            let asks = std::thread::spawn(|| question(Step::Compare("012345".into())).is_ok());
            while !now()
                .as_ref()
                .is_some_and(|n| matches!(n.step, Step::Compare(_)))
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(section().unwrap().rows[0].label, "012345");
            answer(action, "").unwrap();
            assert_eq!(asks.join().unwrap(), right);
        }
        *now() = None;
        assert!(section().is_none());
    }
}
