// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Device inventory: every present device with its driver.
//!
//! `Win32_PnPEntity` gives devices, error codes and hardware IDs;
//! `Win32_PnPSignedDriver` gives the installed driver's version, date,
//! provider, INF and signer. They are joined by PnP device ID.

use crate::{DeviceDriver, DriverCategory, problems};

/// Device IDs and classes that are software plumbing, not hardware drivers
/// a user would update (volumes, audio endpoints, print queues, ...).
const SKIPPED_PREFIXES: &[&str] = &["SWD\\", "STORAGE\\VOLUME", "ROOT\\LEGACY_", "HTREE\\"];
const SKIPPED_CLASSES: &[&str] = &[
    "softwaredevice",
    "audioendpoint",
    "printqueue",
    "volume",
    "volumesnapshot",
    "legacydriver",
];

/// Converts a CIM datetime (`20230615000000.000000-000`) to `YYYY-MM-DD`.
pub fn cim_date(raw: &str) -> Option<String> {
    let digits = raw.get(0..8)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8]
    ))
}

/// True for rows that should not appear in the driver list.
pub fn is_noise(device_id: &str, class: &str) -> bool {
    let id = device_id.to_ascii_uppercase();
    SKIPPED_PREFIXES.iter().any(|prefix| id.starts_with(prefix))
        || SKIPPED_CLASSES.contains(&class.to_ascii_lowercase().as_str())
}

/// Software-only devices: VPN/WAN miniports, Hyper-V and other virtual
/// adapters, kernel debugging, remote desktop redirectors.
pub fn is_virtual(device_id: &str, name: &str) -> bool {
    const NAMES: &[&str] = &[
        "wan miniport",
        "kernel debug",
        "hyper-v",
        "virtual",
        "tap-windows",
        "wintun",
        "remote desktop",
        "enumerator",
        "teredo",
        "isatap",
        "6to4",
    ];
    let id = device_id.to_ascii_uppercase();
    let name = name.to_ascii_lowercase();
    id.starts_with("ROOT\\")
        || id.starts_with("VMBUS\\")
        || NAMES.iter().any(|term| name.contains(term))
}

/// Lists present devices with their drivers. Ghost (disconnected) devices
/// are left out; see [`crate::fixes::ghost_devices`].
#[cfg(windows)]
pub fn list_devices() -> Result<Vec<DeviceDriver>, String> {
    use serde::Deserialize;
    use std::collections::HashMap;
    use wmi::WMIConnection;

    #[derive(Deserialize)]
    #[serde(rename = "Win32_PnPEntity")]
    struct EntityRow {
        #[serde(rename = "DeviceID")]
        device_id: Option<String>,
        #[serde(rename = "Name")]
        name: Option<String>,
        #[serde(rename = "PNPClass")]
        class: Option<String>,
        #[serde(rename = "Manufacturer")]
        manufacturer: Option<String>,
        #[serde(rename = "ConfigManagerErrorCode")]
        error_code: Option<u32>,
        #[serde(rename = "HardwareID")]
        hardware_ids: Option<Vec<String>>,
        #[serde(rename = "CompatibleID")]
        compatible_ids: Option<Vec<String>>,
    }

    #[derive(Deserialize)]
    #[serde(rename = "Win32_PnPSignedDriver")]
    struct DriverRow {
        #[serde(rename = "DeviceID")]
        device_id: Option<String>,
        #[serde(rename = "DriverProviderName")]
        provider: Option<String>,
        #[serde(rename = "DriverVersion")]
        version: Option<String>,
        #[serde(rename = "DriverDate")]
        date: Option<String>,
        #[serde(rename = "InfName")]
        inf: Option<String>,
        #[serde(rename = "IsSigned")]
        signed: Option<bool>,
        #[serde(rename = "Signer")]
        signer: Option<String>,
    }

    let wmi = WMIConnection::new().map_err(|error| format!("WMI is unavailable: {error}"))?;
    let entities: Vec<EntityRow> = wmi
        .raw_query(
            "SELECT DeviceID, Name, PNPClass, Manufacturer, ConfigManagerErrorCode, HardwareID, CompatibleID FROM Win32_PnPEntity",
        )
        .map_err(|error| format!("Could not list devices: {error}"))?;
    let drivers: Vec<DriverRow> = wmi
        .raw_query(
            "SELECT DeviceID, DriverProviderName, DriverVersion, DriverDate, InfName, IsSigned, Signer FROM Win32_PnPSignedDriver",
        )
        .unwrap_or_default();

    let mut by_id: HashMap<String, DriverRow> = HashMap::new();
    for row in drivers {
        if let Some(id) = row.device_id.clone() {
            by_id.insert(id.to_ascii_uppercase(), row);
        }
    }

    let mut devices = Vec::new();
    for entity in entities {
        let Some(device_id) = entity.device_id else {
            continue;
        };
        let class = entity.class.unwrap_or_default();
        let code = entity.error_code.unwrap_or(0);
        if code == problems::NOT_CONNECTED || is_noise(&device_id, &class) {
            continue;
        }
        let driver = by_id.remove(&device_id.to_ascii_uppercase());
        let mut hardware_ids = entity.hardware_ids.unwrap_or_default();
        hardware_ids.extend(entity.compatible_ids.unwrap_or_default());
        let name = entity.name.unwrap_or_else(|| device_id.clone());
        let virtual_device = is_virtual(&device_id, &name);
        devices.push(DeviceDriver {
            name,
            category: DriverCategory::from_class(&class),
            manufacturer: entity.manufacturer.unwrap_or_default(),
            provider: driver
                .as_ref()
                .and_then(|row| row.provider.clone())
                .unwrap_or_default(),
            version: driver
                .as_ref()
                .and_then(|row| row.version.clone())
                .unwrap_or_default(),
            date: driver
                .as_ref()
                .and_then(|row| row.date.as_deref())
                .and_then(cim_date),
            inf: driver
                .as_ref()
                .and_then(|row| row.inf.clone())
                .unwrap_or_default(),
            signed: driver.as_ref().and_then(|row| row.signed).unwrap_or(false),
            signer: driver
                .as_ref()
                .and_then(|row| row.signer.clone())
                .unwrap_or_default(),
            hardware_ids,
            problem_code: code,
            problem: problems::describe(code).map(str::to_owned),
            is_virtual: virtual_device,
            class,
            device_id,
        });
    }
    devices.sort_by(|a, b| {
        a.category
            .cmp_key()
            .cmp(&b.category.cmp_key())
            .then(a.name.cmp(&b.name))
    });
    Ok(devices)
}

/// The devices on the PCI and USB buses, and the kernel module of each.
#[cfg(not(windows))]
pub fn list_devices() -> Result<Vec<DeviceDriver>, String> {
    let output = crate::run_hidden("lspci", &["-Dvmmnnk"])
        .map_err(|error| format!("lspci is needed for this (package pciutils): {error}"))?;
    let mut devices = linux::of_lspci(&output.stdout);
    devices.extend(linux::usb());
    devices.sort_by(|a, b| (a.category.cmp_key(), &a.name).cmp(&(b.category.cmp_key(), &b.name)));
    Ok(devices)
}

#[cfg(not(windows))]
mod linux {
    use std::path::Path;

    use super::{DeviceDriver, DriverCategory, problems};

    fn text(path: impl AsRef<Path>) -> String {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// What the module says of itself, else the kernel it is part of.
    fn version(module: &str) -> String {
        let own = text(format!("/sys/module/{module}/version"));
        if own.is_empty() {
            text("/proc/sys/kernel/osrelease")
        } else {
            own
        }
    }

    /// Modules that come from elsewhere are marked by the kernel: O, or P for
    /// those whose source is not open.
    fn is_foreign(module: &str) -> bool {
        text(format!("/sys/module/{module}/taint")).contains(['O', 'P'])
    }

    /// The class numbers of PCI.
    fn category(class: &str) -> DriverCategory {
        match (class.get(..2), class) {
            (_, "0106" | "0108" | "0107" | "0104" | "0101") => DriverCategory::Storage,
            (_, "0c03") => DriverCategory::Usb,
            (_, "0d11") => DriverCategory::Bluetooth,
            (Some("01"), _) => DriverCategory::Storage,
            (Some("02" | "0d"), _) => DriverCategory::Network,
            (Some("03"), _) => DriverCategory::Display,
            (Some("04"), _) => DriverCategory::Audio,
            (Some("0b"), _) => DriverCategory::Processor,
            _ => DriverCategory::System,
        }
    }

    /// `Intel Corporation [8086]` in two.
    fn split(value: &str) -> (&str, &str) {
        value
            .rsplit_once(" [")
            .map_or((value, ""), |(name, id)| (name, id.trim_end_matches(']')))
    }

    #[allow(clippy::too_many_arguments)]
    fn device(
        device_id: String,
        hardware: String,
        name: &str,
        maker: &str,
        class: &str,
        category: DriverCategory,
        module: &str,
        missing: bool,
    ) -> DeviceDriver {
        let problem_code = if missing { 28 } else { 0 };
        let foreign = !module.is_empty() && is_foreign(module);
        DeviceDriver {
            device_id,
            name: name.to_owned(),
            category,
            class: class.to_owned(),
            manufacturer: maker.to_owned(),
            provider: match (module.is_empty(), foreign) {
                (true, _) => String::new(),
                (_, true) => maker.to_owned(),
                _ => "Linux kernel".to_owned(),
            },
            version: if module.is_empty() {
                String::new()
            } else {
                version(module)
            },
            date: None,
            inf: module.to_owned(),
            signed: !foreign,
            signer: if foreign { "" } else { "Linux kernel" }.to_owned(),
            hardware_ids: vec![hardware],
            problem_code,
            problem: missing
                .then(|| "No driver of the kernel takes care of this device.".to_owned())
                .or_else(|| problems::describe(problem_code).map(str::to_owned)),
            is_virtual: false,
        }
    }

    pub fn of_lspci(all: &str) -> Vec<DeviceDriver> {
        all.split("\n\n")
            .filter_map(|block| {
                let field = |name: &str| {
                    block.lines().find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        (key == name).then(|| value.trim())
                    })
                };
                let slot = field("Slot")?;
                let (class, class_id) = split(field("Class")?);
                let (maker, vendor_id) = split(field("Vendor")?);
                let (name, id) = split(field("Device")?);
                let kind = category(class_id);
                let module = field("Driver").unwrap_or_default();
                // Bridges and the like need none; these do.
                let needs = matches!(
                    kind,
                    DriverCategory::Display
                        | DriverCategory::Network
                        | DriverCategory::Audio
                        | DriverCategory::Storage
                );
                Some(device(
                    format!("PCI\\{slot}"),
                    format!(
                        "PCI\\VEN_{}&DEV_{}",
                        vendor_id.to_uppercase(),
                        id.to_uppercase()
                    ),
                    name,
                    maker,
                    class,
                    kind,
                    module,
                    needs && module.is_empty(),
                ))
            })
            .collect()
    }

    /// The class numbers of USB, of the device or of its first part.
    fn usb_category(class: &str) -> DriverCategory {
        match class {
            "01" => DriverCategory::Audio,
            "02" | "0a" => DriverCategory::Network,
            "03" => DriverCategory::Input,
            "07" => DriverCategory::Printer,
            "08" => DriverCategory::Storage,
            "0e" => DriverCategory::Camera,
            "e0" => DriverCategory::Bluetooth,
            _ => DriverCategory::Usb,
        }
    }

    pub fn usb() -> Vec<DeviceDriver> {
        let Ok(entries) = std::fs::read_dir("/sys/bus/usb/devices") else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let (path, id) = (entry.path(), entry.file_name().into_string().ok()?);
                // `1-4:1.0` is a part of `1-4`; `usb1` is the bus itself.
                if id.contains(':') || id.starts_with("usb") {
                    return None;
                }
                let part = path.join(format!("{id}:1.0"));
                let module = std::fs::read_link(part.join("driver/module"))
                    .or_else(|_| std::fs::read_link(part.join("driver")))
                    .ok()
                    .and_then(|link| Some(link.file_name()?.to_str()?.to_owned()))
                    .unwrap_or_default();
                let class = match text(path.join("bDeviceClass")).as_str() {
                    "00" | "ef" | "ff" => text(part.join("bInterfaceClass")),
                    class => class.to_owned(),
                };
                if class == "09" {
                    return None;
                }
                let (vendor, product) = (text(path.join("idVendor")), text(path.join("idProduct")));
                let ids = format!(
                    "USB\\VID_{}&PID_{}",
                    vendor.to_uppercase(),
                    product.to_uppercase()
                );
                let name = match text(path.join("product")) {
                    name if name.is_empty() => format!("USB device {vendor}:{product}"),
                    name => name,
                };
                Some(device(
                    format!("{ids}\\{id}"),
                    ids,
                    &name,
                    &text(path.join("manufacturer")),
                    "USB",
                    usb_category(&class),
                    &module,
                    false,
                ))
            })
            .collect()
    }

    #[test]
    fn reads_what_lspci_says() {
        let all = of_lspci(
            "Slot:\t0000:00:02.0\nClass:\tVGA compatible controller [0300]\nVendor:\tIntel Corporation [8086]\nDevice:\tRaptor Lake-P [Iris Xe Graphics] [a7a1]\nDriver:\ti915\nModule:\txe\n\nSlot:\t0000:01:00.0\nClass:\tNetwork controller [0280]\nVendor:\tX [10ec]\nDevice:\tY [c852]\n",
        );
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Raptor Lake-P [Iris Xe Graphics]");
        assert_eq!(all[0].hardware_ids, [r"PCI\VEN_8086&DEV_A7A1"]);
        assert_eq!((all[0].inf.as_str(), all[0].problem_code), ("i915", 0));
        assert_eq!(all[0].category, DriverCategory::Display);
        assert_eq!(
            (all[1].category, all[1].problem_code),
            (DriverCategory::Network, 28)
        );
    }
}

impl DriverCategory {
    /// Sort order: the categories people care about first.
    pub fn cmp_key(self) -> u8 {
        match self {
            Self::Processor => 0,
            Self::Display => 1,
            Self::Audio => 2,
            Self::Network => 3,
            Self::Bluetooth => 4,
            Self::Storage => 5,
            Self::Usb => 6,
            Self::Input => 7,
            Self::Camera => 8,
            Self::Printer => 9,
            Self::System => 10,
            Self::Other => 11,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cim_dates() {
        assert_eq!(
            cim_date("20230615000000.000000-000").as_deref(),
            Some("2023-06-15")
        );
        assert_eq!(cim_date("bad"), None);
    }

    #[test]
    fn flags_virtual_devices() {
        assert!(is_virtual("SWD\\MSRRAS\\MS_NDISWANIP", "WAN Miniport (IP)"));
        assert!(is_virtual("ROOT\\NET\\0000", "TAP-Windows Adapter V9"));
        assert!(is_virtual(
            "ROOT\\KDNIC\\0000",
            "Microsoft Kernel Debug Network Adapter"
        ));
        assert!(!is_virtual(
            "PCI\\VEN_10EC&DEV_8125",
            "Realtek Gaming 2.5GbE Family Controller"
        ));
        assert!(!is_virtual(
            "ACPI\\AUTHENTICAMD_-_AMD64_FAMILY_25",
            "AMD Ryzen 5 5500"
        ));
    }

    #[test]
    fn filters_plumbing_devices() {
        assert!(is_noise("SWD\\MMDEVAPI\\{0.0.0}", "AudioEndpoint"));
        assert!(is_noise("STORAGE\\VOLUME\\X", "Volume"));
        assert!(!is_noise("PCI\\VEN_10DE&DEV_2786", "Display"));
    }
}
