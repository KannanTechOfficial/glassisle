// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Wi-Fi by the interface of Windows for it.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WiFi::{
    DOT11_AUTH_ALGO_WPA3_SAE, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO,
    WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_GET_PLAINTEXT_KEY, WLAN_PROFILE_INFO,
    WLAN_PROFILE_INFO_LIST, WlanCloseHandle, WlanConnect, WlanDeleteProfile, WlanDisconnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanGetProfile,
    WlanGetProfileList, WlanOpenHandle, WlanScan, WlanSetProfile, dot11_BSS_type_any,
    dot11_BSS_type_infrastructure, wlan_connection_mode_profile,
};
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::core::GUID;

use super::tools::{from_wide, wide};

/// Closed when it is dropped.
pub struct Wifi {
    handle: HANDLE,
    card: GUID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Near {
    pub name: String,
    pub profile: String,
    pub signal: u32,
    pub safe: bool,
    pub sae: bool,
    pub on: bool,
}

fn worked(error: u32) -> Result<(), String> {
    match error {
        0 => Ok(()),
        // Since 2024 Windows counts the networks nearby as the place of the PC.
        5 => Err(
            "Windows shows the networks nearby only with Location switched on, under Privacy"
                .to_owned(),
        ),
        1168 => Err("That network is not saved".to_owned()),
        code => Err(std::io::Error::from_raw_os_error(code.cast_signed()).to_string()),
    }
}

/// The items behind a list of Windows, which has room for one in its type.
///
/// # Safety
/// `first` has to be followed by `count` of them.
unsafe fn items<T: Copy>(first: *const T, count: u32) -> Vec<T> {
    // SAFETY: the caller has promised it.
    unsafe { std::slice::from_raw_parts(first, count as usize) }.to_vec()
}

/// A Windows Server without the Wireless LAN Service has no `wlanapi.dll`. The programs load it only when it is first
/// called (see their `build.rs`), and a call without it would end them.
fn there() -> bool {
    let name = wide("wlanapi.dll");
    // SAFETY: the name ends with a zero. Only the folder of Windows is looked into.
    !unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_null()
}

impl Wifi {
    pub fn open() -> Option<Self> {
        if !there() {
            return None;
        }
        let (mut handle, mut version) = (null_mut(), 0);
        // SAFETY: the list is read before it is freed; the handle is closed by `drop`.
        unsafe {
            if WlanOpenHandle(2, null(), &raw mut version, &raw mut handle) != 0 {
                return None;
            }
            let mut wifi = Self {
                handle,
                card: GUID::default(),
            };
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(handle, null(), &raw mut list) != 0 || list.is_null() {
                return None;
            }
            let cards: Vec<WLAN_INTERFACE_INFO> = items(
                (&raw const (*list).InterfaceInfo).cast(),
                (*list).dwNumberOfItems,
            );
            WlanFreeMemory(list.cast());
            wifi.card = cards.first()?.InterfaceGuid;
            Some(wifi)
        }
    }

    pub fn near(&self) -> Result<Vec<Near>, String> {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = null_mut();
        // SAFETY: as above.
        let all: Vec<WLAN_AVAILABLE_NETWORK> = unsafe {
            worked(WlanGetAvailableNetworkList(
                self.handle,
                &raw const self.card,
                0,
                null(),
                &raw mut list,
            ))?;
            let all = items((&raw const (*list).Network).cast(), (*list).dwNumberOfItems);
            WlanFreeMemory(list.cast());
            all
        };
        let mut near: Vec<Near> = all
            .iter()
            .map(|n| {
                let length = (n.dot11Ssid.uSSIDLength as usize).min(32);
                Near {
                    name: String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..length]).into_owned(),
                    profile: from_wide(&n.strProfileName),
                    signal: n.wlanSignalQuality,
                    safe: n.bSecurityEnabled != 0,
                    sae: n.dot11DefaultAuthAlgorithm == DOT11_AUTH_ALGO_WPA3_SAE,
                    on: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                }
            })
            .filter(|n| !n.name.is_empty())
            .collect();
        // One that is saved is there twice.
        near.sort_by_key(|n| (!n.on, n.profile.is_empty(), std::cmp::Reverse(n.signal)));
        let mut seen = std::collections::HashSet::new();
        near.retain(|n| seen.insert(n.name.clone()));
        Ok(near)
    }

    pub fn saved(&self) -> Vec<String> {
        let mut list: *mut WLAN_PROFILE_INFO_LIST = null_mut();
        // SAFETY: as above.
        unsafe {
            if WlanGetProfileList(self.handle, &raw const self.card, null(), &raw mut list) != 0
                || list.is_null()
            {
                return Vec::new();
            }
            let all: Vec<WLAN_PROFILE_INFO> = items(
                (&raw const (*list).ProfileInfo).cast(),
                (*list).dwNumberOfItems,
            );
            WlanFreeMemory(list.cast());
            all.iter().map(|p| from_wide(&p.strProfileName)).collect()
        }
    }

    /// Looks again. The new list is there after about four seconds.
    pub fn scan(&self) -> Result<(), String> {
        // SAFETY: the card lives as long as the call.
        worked(unsafe { WlanScan(self.handle, &raw const self.card, null(), null(), null()) })
    }

    pub fn connect(&self, profile: &str) -> Result<(), String> {
        let name = wide(profile);
        let how = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: name.as_ptr(),
            pDot11Ssid: null_mut(),
            pDesiredBssidList: null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };
        let _ = dot11_BSS_type_infrastructure;
        // SAFETY: the name outlives the call.
        worked(unsafe { WlanConnect(self.handle, &raw const self.card, &raw const how, null()) })
    }

    pub fn disconnect(&self) -> Result<(), String> {
        // SAFETY: as in `scan`.
        worked(unsafe { WlanDisconnect(self.handle, &raw const self.card, null()) })
    }

    pub fn forget(&self, profile: &str) -> Result<(), String> {
        let name = wide(profile);
        // SAFETY: the name outlives the call.
        worked(unsafe {
            WlanDeleteProfile(self.handle, &raw const self.card, name.as_ptr(), null())
        })
    }

    pub fn save(&self, xml: &str) -> Result<(), String> {
        let (xml, mut reason) = (wide(xml), 0);
        // SAFETY: the text outlives the call.
        let error = unsafe {
            WlanSetProfile(
                self.handle,
                &raw const self.card,
                0,
                xml.as_ptr(),
                null(),
                1,
                null(),
                &raw mut reason,
            )
        };
        if error == 1206 {
            return Err("The password has at least 8 letters".to_owned());
        }
        worked(error)
    }

    /// The profile with its password, if this account may see that.
    pub fn profile(&self, name: &str) -> Option<String> {
        let name = wide(name);
        let (mut xml, mut flags) = (null_mut::<u16>(), WLAN_PROFILE_GET_PLAINTEXT_KEY);
        // SAFETY: the text ends with a zero and is copied before it is freed.
        unsafe {
            if WlanGetProfile(
                self.handle,
                &raw const self.card,
                name.as_ptr(),
                null(),
                &raw mut xml,
                &raw mut flags,
                null_mut(),
            ) != 0
                || xml.is_null()
            {
                return None;
            }
            let length = (0..).take_while(|i| *xml.add(*i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(xml, length));
            WlanFreeMemory(xml.cast());
            Some(text)
        }
    }
}

impl Drop for Wifi {
    fn drop(&mut self) {
        // SAFETY: it was opened by `open` and is not used after this.
        unsafe { WlanCloseHandle(self.handle, null()) };
    }
}

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}
fn plain(text: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text.to_owned(), |t, (from, to)| t.replace(from, to))
}
/// What stands in the first element with that name.
pub fn element(xml: &str, name: &str) -> Option<String> {
    let start = xml.split_once(&format!("<{name}>"))?.1;
    Some(plain(start.split_once(&format!("</{name}>"))?.0))
}

/// The description Windows wants for a network.
pub fn description(name: &str, password: &str, sae: bool, hidden: bool) -> String {
    let safety = if password.is_empty() {
        "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".to_owned()
    } else {
        let kind = if sae { "WPA3SAE" } else { "WPA2PSK" };
        format!(
            "<authEncryption><authentication>{kind}</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
            escaped(password)
        )
    };
    let name = escaped(name);
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{name}</name><SSIDConfig><SSID><name>{name}</name></SSID><nonBroadcast>{hidden}</nonBroadcast></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security>{safety}</security></MSM></WLANProfile>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_keeps_odd_names_and_passwords() {
        let xml = description("Tom & <Jerry>", "a\"b'c&d<e", false, true);
        assert_eq!(element(&xml, "name").as_deref(), Some("Tom & <Jerry>"));
        assert_eq!(element(&xml, "keyMaterial").as_deref(), Some("a\"b'c&d<e"));
        assert!(xml.contains("<nonBroadcast>true</nonBroadcast>") && xml.contains("WPA2PSK"));
        assert!(description("x", "", false, false).contains(">open<"));
        assert!(description("x", "12345678", true, false).contains("WPA3SAE"));
    }
}
