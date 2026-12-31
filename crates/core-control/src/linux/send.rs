// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! A file over Bluetooth, through the service for that (obexd). It forgets a
//! transfer when who asked for it leaves the bus, so one connection stays open.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use super::Done;
use crate::task;

const SERVICE: &str = "org.bluez.obex";

/// `/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`
fn address(path: &str) -> Option<String> {
    let end = path.rsplit_once("/dev_")?.1;
    (end.len() == 17).then(|| end.replace('_', ":"))
}

pub fn start(device: &str, name: &str, file: &str) -> Result<(), String> {
    let address = address(device).ok_or("That is not there any more")?;
    let file = file.trim().trim_matches(['"', '\'']);
    let file = file.strip_prefix("file://").unwrap_or(file).to_owned();
    if !Path::new(&file).is_file() {
        return Err("There is no such file".to_owned());
    }
    let to = name.to_owned();
    task::start("bluetooth", format!("Sending to {name}"), None, move || {
        send(&address, &file)
            .map_err(|_| format!("{to} did not take it. Does it wait for a file?"))
            .and_then(|sent| {
                if sent {
                    Ok("It is there".to_owned())
                } else {
                    Err(format!("{to} did not take it"))
                }
            })
    })
}

fn send(address: &str, file: &str) -> zbus::Result<bool> {
    let bus = Connection::session()?;
    let client = Proxy::new(&bus, SERVICE, "/org/bluez/obex", "org.bluez.obex.Client1")?;
    let how = HashMap::from([("Target", Value::from("opp"))]);
    let session: OwnedObjectPath = client.call("CreateSession", &(address, how))?;
    let push = Proxy::new(
        &bus,
        SERVICE,
        session.as_str(),
        "org.bluez.obex.ObjectPush1",
    )?;
    let (transfer, _): (OwnedObjectPath, HashMap<String, OwnedValue>) =
        push.call("SendFile", &(file,))?;
    let now: Proxy = zbus::blocking::proxy::Builder::new(&bus)
        .destination(SERVICE)?
        .path(transfer.as_str())?
        .interface("org.bluez.obex.Transfer1")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()?;
    let sent = loop {
        match now.get_property::<String>("Status").as_deref() {
            Ok("complete") => break true,
            Ok("error") | Err(_) => break false,
            _ => std::thread::sleep(Duration::from_millis(400)),
        }
    };
    let _ = client.call::<_, _, ()>("RemoveSession", &(&session,));
    Ok(sent)
}

pub fn act(device: &str, name: &str, file: &str) -> Done {
    start(device, name, file)?;
    Ok(format!("Say yes on {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_in_the_path() {
        assert_eq!(
            address("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF").as_deref(),
            Some("AA:BB:CC:DD:EE:FF")
        );
        assert_eq!(address("/org/bluez/hci0"), None);
        assert!(start("/x/dev_AA_BB_CC_DD_EE_FF", "Phone", "/no/such/file").is_err());
    }
}
