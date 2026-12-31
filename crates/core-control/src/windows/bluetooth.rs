// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Bluetooth: on and off, the devices, and pairing without the settings.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCustomPairing, DevicePairingKinds,
    DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceUnpairingResultStatus,
};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::core::{HSTRING, Ref};

use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

fn said(error: windows::core::Error) -> String {
    let text = error.message();
    if text.is_empty() {
        format!("Windows says {:#010x}", error.code().0)
    } else {
        text
    }
}

/// The part of the PC that sends: Bluetooth or Wi-Fi.
pub fn radio(kind: RadioKind) -> Option<Radio> {
    let all = Radio::GetRadiosAsync().ok()?.join().ok()?;
    all.into_iter().find(|r| r.Kind() == Ok(kind))
}
pub fn is_on(radio: &Radio) -> bool {
    radio.State() == Ok(RadioState::On)
}
pub fn turn(radio: &Radio, on: bool) -> Result<(), String> {
    let state = if on { RadioState::On } else { RadioState::Off };
    let answer = radio
        .SetStateAsync(state)
        .and_then(|wait| wait.join())
        .map_err(said)?;
    if answer == RadioAccessStatus::Allowed {
        return Ok(());
    }
    Err("Windows does not let programs change that. Look at Privacy, Radios.".to_owned())
}

#[derive(Clone)]
struct Found {
    id: String,
    name: String,
}

/// What is going on: a search, or a pairing with a question.
#[derive(Default)]
struct State {
    searching: bool,
    found: Vec<Found>,
    pairing: String,
    question: Option<Question>,
    answer: Option<Option<String>>,
}
struct Question {
    text: String,
    /// The number has to be typed instead of compared.
    typed: bool,
    /// It is only shown; the device wants it.
    shown: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static ANSWERED: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}
fn with<T>(change: impl FnOnce(&mut State) -> T) -> T {
    change(lock().get_or_insert_default())
}

/// Classic devices and those that save energy, paired or not.
fn devices(paired: bool) -> Vec<DeviceInformation> {
    let selectors = [
        BluetoothDevice::GetDeviceSelectorFromPairingState(paired),
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired),
    ];
    let mut all = Vec::new();
    // Both look at the same time: each of them takes a while.
    let waits: Vec<_> = selectors
        .iter()
        .flatten()
        .filter_map(|s| DeviceInformation::FindAllAsyncAqsFilter(s).ok())
        .collect();
    for wait in waits {
        if let Ok(found) = wait.join() {
            all.extend(found);
        }
    }
    all
}

fn is_connected(id: &HSTRING) -> bool {
    let on = Ok(BluetoothConnectionStatus::Connected);
    if id.to_string().starts_with("BluetoothLE") {
        let device = BluetoothLEDevice::FromIdAsync(id).and_then(|wait| wait.join());
        device.is_ok_and(|d| d.ConnectionStatus() == on)
    } else {
        let device = BluetoothDevice::FromIdAsync(id).and_then(|wait| wait.join());
        device.is_ok_and(|d| d.ConnectionStatus() == on)
    }
}

pub fn page() -> Result<Page, String> {
    let Some(radio) = radio(RadioKind::Bluetooth) else {
        return Err("This PC has no Bluetooth".to_owned());
    };
    let on = is_on(&radio);
    let mut sections = vec![Section::new(
        "",
        vec![Row::switch("power", "Bluetooth", on)],
    )];
    if !on {
        return Ok(Page {
            sections,
            live: false,
        });
    }
    let (searching, found, pairing, question) = with(|s| {
        let question = s
            .question
            .as_ref()
            .map(|q| (q.text.clone(), q.typed, q.shown));
        (s.searching, s.found.clone(), s.pairing.clone(), question)
    });
    if let Some((text, typed, shown)) = question {
        let mut buttons = Vec::new();
        if typed {
            buttons.push(
                Button::new("answer", "Pair")
                    .ask("Number of the device", false)
                    .main(),
            );
        } else if !shown {
            buttons.push(Button::new("yes", "Yes, it is").main());
        }
        buttons.push(Button::new("no", "Cancel"));
        sections.push(Section::new(
            "Pairing",
            vec![Row::item("question", text, "key", "", true, buttons)],
        ));
    }
    let own: Vec<Row> = devices(true)
        .iter()
        .filter_map(|d| {
            let (id, name) = (d.Id().ok()?, d.Name().ok()?);
            let on = is_connected(&id);
            let name = name.to_string();
            let remove = Button::new("remove", "Remove").sure(format!(
                "Remove {name}? It has to be paired again to use it."
            ));
            let state = if on { "Connected" } else { "Not connected" };
            Some(Row::item(
                format!("own:{id}"),
                name,
                "bluetooth",
                state,
                on,
                vec![remove],
            ))
        })
        .collect();
    if !own.is_empty() {
        sections.push(
            Section::new("Your devices", own)
                .note("Headphones and speakers are connected and disconnected in the quick settings of the bar"),
        );
    }
    let mut near = vec![Row::item(
        "search",
        "Search for devices",
        "search",
        if searching {
            "Searching…"
        } else {
            "Put the device in pairing mode first"
        },
        searching,
        if searching {
            vec![]
        } else {
            vec![Button::new("start", "Search").main()]
        },
    )];
    near.extend(found.iter().map(|f| {
        let busy = pairing == f.id;
        let buttons = if busy {
            vec![]
        } else {
            vec![Button::new("pair", "Pair").main()]
        };
        Row::item(
            format!("new:{}", f.id),
            &f.name,
            "bluetooth",
            if busy { "Pairing…" } else { "" },
            busy,
            buttons,
        )
    }));
    sections.push(Section::new("Add a device", near));
    Ok(Page {
        sections,
        live: searching || !pairing.is_empty(),
    })
}

fn search() {
    if with(|s| std::mem::replace(&mut s.searching, true)) {
        return;
    }
    with(|s| s.found.clear());
    std::thread::spawn(|| {
        let mut found: Vec<Found> = devices(false)
            .iter()
            .filter_map(|d| {
                Some(Found {
                    id: d.Id().ok()?.to_string(),
                    name: d.Name().ok()?.to_string(),
                })
            })
            .filter(|f| !f.name.is_empty())
            .collect();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found.dedup_by(|a, b| a.name == b.name);
        with(|s| (s.found, s.searching) = (found, false));
    });
}

/// Shows a question on the page and waits for the answer. `None` is no.
fn ask(text: String, typed: bool, shown: bool) -> Option<String> {
    with(|s| {
        s.answer = None;
        s.question = Some(Question { text, typed, shown });
    });
    let (mut state, _) = ANSWERED
        .wait_timeout_while(lock(), Duration::from_secs(60), |s| {
            s.as_ref().is_some_and(|s| s.answer.is_none())
        })
        .unwrap_or_else(PoisonError::into_inner);
    let state = state.get_or_insert_default();
    state.question = None;
    state.answer.take().flatten()
}

fn requested(args: &DevicePairingRequestedEventArgs) -> windows::core::Result<()> {
    let kind = args.PairingKind()?;
    if kind == DevicePairingKinds::ConfirmOnly {
        return args.Accept();
    }
    if kind == DevicePairingKinds::ConfirmPinMatch {
        let pin = args.Pin()?;
        if ask(format!("Does the device show {pin}?"), false, false).is_some() {
            args.Accept()?;
        }
    } else if kind == DevicePairingKinds::DisplayPin {
        let pin = args.Pin()?;
        args.Accept()?;
        with(|s| {
            s.question = Some(Question {
                text: format!("Type {pin} on the device, then Enter"),
                typed: false,
                shown: true,
            });
        });
    } else if kind == DevicePairingKinds::ProvidePin
        && let Some(pin) = ask("The device wants a number".to_owned(), true, false)
    {
        args.AcceptWithPin(&HSTRING::from(pin))?;
    }
    Ok(())
}

fn pair(id: &str) -> Result<(), String> {
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))
        .and_then(|wait| wait.join())
        .map_err(said)?;
    let custom = info.Pairing().and_then(|p| p.Custom()).map_err(said)?;
    let handler = TypedEventHandler::new(
        |_: Ref<DeviceInformationCustomPairing>, args: Ref<DevicePairingRequestedEventArgs>| {
            args.as_ref().map_or(Ok(()), requested)
        },
    );
    let token = custom.PairingRequested(&handler).map_err(said)?;
    let kinds = DevicePairingKinds::ConfirmOnly
        | DevicePairingKinds::ConfirmPinMatch
        | DevicePairingKinds::DisplayPin
        | DevicePairingKinds::ProvidePin;
    let answer = custom.PairAsync(kinds).and_then(|wait| wait.join());
    let _ = custom.RemovePairingRequested(token);
    let status = answer.and_then(|a| a.Status()).map_err(said)?;
    match status {
        DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => Ok(()),
        DevicePairingResultStatus::RejectedByHandler => Err("Pairing was cancelled".to_owned()),
        DevicePairingResultStatus::AuthenticationFailure => Err("The number was wrong".to_owned()),
        _ => Err("The device did not answer. Is it still in pairing mode?".to_owned()),
    }
}

pub fn act(what: &Use) -> Done {
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("power", _) => {
            let radio = radio(RadioKind::Bluetooth).ok_or("This PC has no Bluetooth")?;
            turn(&radio, what.on())?;
        }
        ("search", _) => search(),
        ("question", _) => {
            let answer = match what.action {
                "yes" => Some(String::new()),
                "answer" => Some(what.value.trim().to_owned()),
                _ => None,
            };
            with(|s| {
                s.answer = Some(answer);
                s.question = None;
            });
            ANSWERED.notify_all();
        }
        ("new", id) => {
            if with(|s| !s.pairing.is_empty()) {
                return Err("Another device is being paired".to_owned());
            }
            with(|s| id.clone_into(&mut s.pairing));
            let id = id.to_owned();
            // The page has to stay free for the question.
            std::thread::spawn(move || {
                let worked = pair(&id);
                with(|s| {
                    s.pairing.clear();
                    s.question = None;
                    match worked {
                        Ok(()) => s.found.retain(|f| f.id != id),
                        Err(why) => {
                            s.found.iter_mut().filter(|f| f.id == id).for_each(|f| {
                                let name = f.name.split(" — ").next().unwrap_or_default();
                                f.name = format!("{name} — {why}");
                            });
                        }
                    }
                });
            });
        }
        ("own", id) => {
            let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))
                .and_then(|wait| wait.join())
                .map_err(said)?;
            let answer = info
                .Pairing()
                .and_then(|p| p.UnpairAsync())
                .and_then(|wait| wait.join())
                .and_then(|a| a.Status())
                .map_err(said)?;
            if ![
                DeviceUnpairingResultStatus::Unpaired,
                DeviceUnpairingResultStatus::AlreadyUnpaired,
            ]
            .contains(&answer)
            {
                return Err("Windows could not remove it".to_owned());
            }
        }
        _ => return unknown(),
    }
    done()
}
