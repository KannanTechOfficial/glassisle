// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Best-effort disk health from WMI predictive-failure counters.
//!
//! `MSStorageDriver_FailurePredictStatus` is available on stock Windows when
//! the storage driver exposes it, without administrator rights. It is a
//! binary "predict failure" flag, not a wear percentage; we translate it to
//! a coarse health status. Its `InstanceName` names a physical drive
//! (`\\.\PHYSICALDRIVE0`), while sysinfo lists volumes (`C:\`), so the two are
//! joined through `Win32_DiskDriveToDiskPartition` and
//! `Win32_LogicalDiskToPartition`, with a model-name match as a fallback.
//! Anything still unmatched is reported as unknown *with a reason*, never as
//! healthy.
//!
//! On top of WMI, [`smart_native`] reads SMART straight from each drive
//! (NVMe health log, ATA attributes), which gives the health percentage,
//! sector counts and the drive's own verdict. The worst verdict wins.

use core_model::{DiskHealth, DiskInfo, DiskSmart};

use super::smart_native::NativeSmart;

/// Bus and media type of a physical drive, from `MSFT_PhysicalDisk`.
#[derive(Debug, Clone, Default)]
pub struct PhysicalInfo {
    /// STORAGE_BUS_TYPE: 7 USB, 11 SATA, 17 NVMe.
    pub bus_type: u16,
    /// 3 HDD, 4 SSD, 0 unspecified.
    pub media_type: u16,
    pub name: String,
}

/// One physical drive model, used to match a volume by its disk name.
#[derive(Debug, Clone)]
pub struct DriveModel {
    pub index: u32,
    pub model: String,
}

/// Everything the WMI probe could learn, kept separate from matching so the
/// join logic is testable without WMI.
#[derive(Debug, Default)]
pub struct StorageMap {
    /// Predictive-failure readings keyed by physical drive index.
    pub predict: Vec<(u32, DiskHealth)>,
    /// Reliability counters keyed by physical drive index.
    pub counters: Vec<(u32, DiskSmart)>,
    /// Health reported by the Windows storage stack, keyed by drive index.
    pub physical: Vec<(u32, DiskHealth)>,
    /// Physical drive models by index.
    pub drives: Vec<DriveModel>,
    /// Volume root (`C:`) to physical drive index.
    pub volume_to_drive: Vec<(String, u32)>,
    /// True when the predictive-failure class was queried successfully.
    pub predict_queried: bool,
    /// Bus/media type per drive index.
    pub info: Vec<(u32, PhysicalInfo)>,
    /// Raw SMART per drive index, or why it couldn't be read.
    pub native: Vec<(u32, Result<NativeSmart, String>)>,
}

impl StorageMap {
    /// SMART details for a physical drive: counters plus the failure verdict.
    pub fn smart_for(&self, index: u32) -> DiskSmart {
        let mut smart = self
            .counters
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, smart)| smart.clone())
            .unwrap_or_default();
        if let Some((_, health)) = self.predict.iter().find(|(i, _)| *i == index) {
            smart.predict_failure = Some(matches!(health, DiskHealth::Critical { .. }));
        }
        if !smart.is_empty() {
            smart.source = Some("Windows storage".to_owned());
        }
        let info = self.info_for(index);
        match self
            .native
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, reading)| reading)
        {
            Some(Ok(native)) => {
                // The drive's own numbers beat the storage stack's.
                smart.source = Some(native.source.to_owned());
                smart.health_percent = native.health_percent;
                smart.wear_percent = native.percentage_used.or(smart.wear_percent);
                smart.temperature_c = native.temperature_c.or(smart.temperature_c);
                smart.power_on_hours = native.power_on_hours.or(smart.power_on_hours);
                smart.reallocated_sectors = native.reallocated_sectors;
                smart.pending_sectors = native.pending_sectors;
                smart.uncorrectable_errors = native.uncorrectable_errors;
                smart.data_read_bytes = native.data_read_bytes;
                smart.data_written_bytes = native.data_written_bytes;
                if native.health_percent.is_none() {
                    smart.unavailable_reason = Some(
                        if info.is_some_and(|info| info.media_type == 3) {
                            "Hard disks don't report a remaining-life percentage; status comes from their SMART attributes".to_owned()
                        } else {
                            "This drive has no remaining-life attribute".to_owned()
                        },
                    );
                }
            }
            Some(Err(reason)) => {
                smart.unavailable_reason = Some(explain_native_error(reason, info))
            }
            None => {}
        }
        // A wear reading from Windows still gives NVMe/SSD life.
        if smart.health_percent.is_none() && info.is_none_or(|info| info.media_type != 3) {
            smart.health_percent = smart
                .wear_percent
                .map(|used| 100u8.saturating_sub(used.min(100)));
        }
        smart
    }

    fn info_for(&self, index: u32) -> Option<&PhysicalInfo> {
        self.info
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, info)| info)
    }

    /// The drive's model name, for volumes whose name is blank.
    pub fn model_for(&self, index: u32) -> Option<&str> {
        self.drives
            .iter()
            .find(|drive| drive.index == index)
            .map(|drive| drive.model.trim())
            .or_else(|| self.info_for(index).map(|info| info.name.trim()))
            .filter(|name| !name.is_empty())
    }

    /// Health for a volume, plus the physical drive it lives on when known.
    pub fn health_for(&self, disk: &DiskInfo) -> (DiskHealth, Option<u32>) {
        let index = self
            .drive_index_for_volume(&disk.mount)
            .or_else(|| self.drive_index_for_name(&disk.name));
        let Some(index) = index else {
            return (
                DiskHealth::Unknown {
                    reason: if self.predict_queried {
                        format!("No SMART data for this volume{ASK}")
                    } else {
                        format!("SMART predictive status is not exposed on this machine{ASK}")
                    },
                },
                None,
            );
        };
        // Every source that has a verdict votes; the worst one wins.
        let native = self
            .native
            .iter()
            .find(|(i, _)| *i == index)
            .and_then(|(_, reading)| reading.as_ref().ok())
            .and_then(|native| native.health.clone());
        let predict = self
            .predict
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, health)| health.clone());
        let physical = self
            .physical
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, health)| health.clone());
        if let Some(worst) = [native, predict, physical]
            .into_iter()
            .flatten()
            .max_by_key(severity)
        {
            return (worst, Some(index));
        }
        (
            DiskHealth::Unknown {
                reason: format!("Drive {index} reports no SMART status{ASK}"),
            },
            Some(index),
        )
    }

    fn drive_index_for_volume(&self, mount: &str) -> Option<u32> {
        let root = volume_root(mount)?;
        self.volume_to_drive
            .iter()
            .find(|(volume, _)| volume.eq_ignore_ascii_case(&root))
            .map(|(_, index)| *index)
    }

    fn drive_index_for_name(&self, name: &str) -> Option<u32> {
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return None;
        }
        self.drives
            .iter()
            .find(|drive| {
                let model = drive.model.to_ascii_lowercase();
                !model.is_empty()
                    && (model == name || model.contains(&name) || name.contains(&model))
            })
            .map(|drive| drive.index)
    }
}

fn severity(health: &DiskHealth) -> u8 {
    match health {
        DiskHealth::Unknown { .. } => 0,
        DiskHealth::Good => 1,
        DiskHealth::Warning { .. } => 2,
        DiskHealth::Critical { .. } => 3,
    }
}

/// Turns a failed raw-SMART read into advice.
fn explain_native_error(error: &str, info: Option<&PhysicalInfo>) -> String {
    if info.is_some_and(|info| info.bus_type == 7) {
        "USB enclosures usually don't pass SMART through, so the health percentage isn't available"
            .to_owned()
    } else if error.to_ascii_lowercase().contains("denied") {
        "Run as administrator to read the drive's SMART data (health %, sectors)".to_owned()
    } else {
        format!("SMART unavailable: {error}")
    }
}

/// Normalizes a mount point to a Windows volume root like `C:`.
fn volume_root(mount: &str) -> Option<String> {
    if cfg!(not(windows)) && mount.starts_with('/') {
        return Some(mount.to_owned());
    }
    let mut chars = mount.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_alphabetic() || chars.next() != Some(':') {
        return None;
    }
    Some(format!("{}:", letter.to_ascii_uppercase()))
}

/// Parses the drive index out of `\\.\PHYSICALDRIVE2`.
fn physical_drive_index(instance: &str) -> Option<u32> {
    // WMI paths end in `PHYSICALDRIVE0"`: keep the digits only.
    let upper = instance.to_ascii_uppercase();
    let (_, rest) = upper.rsplit_once("PHYSICALDRIVE")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Parses `Disk #1, Partition #0` into `1`.
#[cfg(test)]
fn partition_drive_index(device_id: &str) -> Option<u32> {
    let (_, rest) = device_id.split_once("Disk #")?;
    rest.split(',').next()?.trim().parse().ok()
}

#[cfg(windows)]
pub fn read_storage_map() -> StorageMap {
    use serde::Deserialize;
    use wmi::WMIConnection;

    #[derive(Deserialize)]
    #[serde(rename = "MSStorageDriver_FailurePredictStatus")]
    struct PredictRow {
        #[serde(rename = "InstanceName")]
        instance_name: String,
        #[serde(rename = "PredictFailure")]
        predict_failure: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename = "Win32_DiskDrive")]
    struct DriveRow {
        #[serde(rename = "Index")]
        index: u32,
        #[serde(rename = "Model", default)]
        model: String,
    }

    #[derive(Deserialize)]
    #[serde(rename = "Win32_DiskDriveToDiskPartition")]
    struct DrivePartitionRow {
        #[serde(rename = "Antecedent")]
        antecedent: String,
        #[serde(rename = "Dependent")]
        dependent: String,
    }

    #[derive(Deserialize)]
    #[serde(rename = "Win32_LogicalDiskToPartition")]
    struct PartitionVolumeRow {
        #[serde(rename = "Antecedent")]
        antecedent: String,
        #[serde(rename = "Dependent")]
        dependent: String,
    }

    #[derive(Deserialize)]
    #[serde(rename = "MSFT_StorageReliabilityCounter")]
    struct CounterRow {
        #[serde(rename = "DeviceId", default)]
        device_id: Option<String>,
        #[serde(rename = "Temperature", default)]
        temperature: Option<u8>,
        #[serde(rename = "Wear", default)]
        wear: Option<u8>,
        #[serde(rename = "PowerOnHours", default)]
        power_on_hours: Option<u16>,
        #[serde(rename = "ReadErrorsTotal", default)]
        read_errors: Option<u64>,
        #[serde(rename = "WriteErrorsTotal", default)]
        write_errors: Option<u64>,
    }

    let Ok(wmi) = WMIConnection::new() else {
        return StorageMap::default();
    };

    let mut map = StorageMap::default();

    if let Ok(rows) = wmi.raw_query::<PredictRow>(
        "SELECT InstanceName, PredictFailure FROM MSStorageDriver_FailurePredictStatus",
    ) {
        map.predict_queried = true;
        map.predict = rows
            .into_iter()
            .filter_map(|row| {
                let index = physical_drive_index(&row.instance_name)?;
                let health = if row.predict_failure {
                    DiskHealth::Critical {
                        reason: "SMART predicts a drive failure — back up data now".to_owned(),
                    }
                } else {
                    DiskHealth::Good
                };
                Some((index, health))
            })
            .collect();
    }

    if let Ok(rows) = wmi.raw_query::<DriveRow>("SELECT Index, Model FROM Win32_DiskDrive") {
        map.drives = rows
            .into_iter()
            .map(|row| DriveModel {
                index: row.index,
                model: row.model,
            })
            .collect();
    }

    // Reliability counters (temperature, wear, power-on hours, errors) and the
    // storage stack's health verdict live in the Storage namespace. They may
    // require administrator rights; when a query fails the fields stay empty.
    if let Ok(storage) = WMIConnection::with_namespace_path("root\\Microsoft\\Windows\\Storage") {
        #[derive(Deserialize)]
        #[serde(rename = "MSFT_PhysicalDisk")]
        struct PhysicalDiskRow {
            #[serde(rename = "DeviceId", default)]
            device_id: Option<String>,
            #[serde(rename = "HealthStatus", default)]
            health_status: Option<u16>,
            #[serde(rename = "BusType", default)]
            bus_type: Option<u16>,
            #[serde(rename = "MediaType", default)]
            media_type: Option<u16>,
            #[serde(rename = "FriendlyName", default)]
            friendly_name: Option<String>,
        }

        if let Ok(rows) = storage
            .raw_query::<PhysicalDiskRow>(
                "SELECT DeviceId, HealthStatus, BusType, MediaType, FriendlyName FROM MSFT_PhysicalDisk",
            )
        {
            map.physical = rows
                .into_iter()
                .filter_map(|row| {
                    let index: u32 = row.device_id.as_deref()?.trim().parse().ok()?;
                    map.info.push((
                        index,
                        PhysicalInfo {
                            bus_type: row.bus_type.unwrap_or(0),
                            media_type: row.media_type.unwrap_or(0),
                            name: row.friendly_name.clone().unwrap_or_default(),
                        },
                    ));
                    let health = match row.health_status? {
                        0 => DiskHealth::Good,
                        1 => DiskHealth::Warning {
                            reason: "Windows storage reports a warning for this drive".to_owned(),
                        },
                        2 => DiskHealth::Critical {
                            reason: "Windows storage reports this drive as unhealthy".to_owned(),
                        },
                        _ => return None,
                    };
                    Some((index, health))
                })
                .collect();
        }

        if let Ok(rows) = storage.raw_query::<CounterRow>(
            "SELECT DeviceId, Temperature, Wear, PowerOnHours, ReadErrorsTotal, WriteErrorsTotal FROM MSFT_StorageReliabilityCounter",
        ) {
            map.counters = rows
                .into_iter()
                .filter_map(|row| {
                    let index: u32 = row.device_id.as_deref()?.trim().parse().ok()?;
                    let smart = DiskSmart {
                        temperature_c: row.temperature.filter(|t| *t > 0),
                        wear_percent: row.wear,
                        power_on_hours: row.power_on_hours.map(u32::from),
                        read_errors: row.read_errors,
                        write_errors: row.write_errors,
                        predict_failure: None,
                        ..DiskSmart::default()
                    };
                    Some((index, smart))
                })
                .collect();
        }
    }

    // Drive (PHYSICALDRIVEn) -> partition (Disk #n, Partition #m) -> volume (C:).
    let mut partitions: Vec<(u32, String)> = Vec::new();
    if let Ok(rows) = wmi.raw_query::<DrivePartitionRow>(
        "SELECT Antecedent, Dependent FROM Win32_DiskDriveToDiskPartition",
    ) {
        for row in rows {
            // Antecedent is the drive (`\\.\PHYSICALDRIVEn`), Dependent the
            // partition (`Disk #n, Partition #m`); keep the partition path so
            // the volume association can join on it verbatim.
            if let (Some(drive), Some(partition)) = (
                physical_drive_index(&row.antecedent),
                quoted_device_id(&row.dependent),
            ) {
                partitions.push((drive, partition));
            }
        }
    }
    if let Ok(rows) = wmi.raw_query::<PartitionVolumeRow>(
        "SELECT Antecedent, Dependent FROM Win32_LogicalDiskToPartition",
    ) {
        for row in rows {
            // Dependent is `Win32_LogicalDisk (DeviceID = "C:")`.
            let Some(volume) = quoted_device_id(&row.dependent) else {
                continue;
            };
            let Some(partition_id) = quoted_device_id(&row.antecedent) else {
                continue;
            };
            if let Some((drive, _)) = partitions.iter().find(|(_, id)| *id == partition_id) {
                map.volume_to_drive.push((volume, *drive));
            }
        }
    }

    // Raw SMART per physical drive. Each read is a couple of IOCTLs.
    let indexes: std::collections::BTreeSet<u32> = map
        .drives
        .iter()
        .map(|drive| drive.index)
        .chain(map.info.iter().map(|(index, _)| *index))
        .collect();
    for index in indexes {
        let info = map
            .info
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, info)| info);
        let nvme = info.is_some_and(|info| info.bus_type == 17);
        let ssd = info.is_some_and(|info| info.media_type == 4) || nvme;
        map.native
            .push((index, super::smart_native::read(index, nvme, ssd)));
    }

    map
}

/// Extracts the DeviceID value from a WMI association path, written either
/// `Win32_LogicalDisk.DeviceID="C:"` (what WMI returns) or
/// `DeviceID = "C:"` (how PowerShell prints it).
fn quoted_device_id(association: &str) -> Option<String> {
    let (_, rest) = association.split_once("DeviceID")?;
    let rest = rest
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .strip_prefix('"')?;
    let (id, _) = rest.split_once('"')?;
    Some(id.to_owned())
}

/// The drives of this computer, with what UDisks has read out of them. It asks
/// the drives as a service of the system, so nobody needs to be administrator.
#[cfg(not(windows))]
pub fn read_storage_map() -> StorageMap {
    linux::read()
}

#[cfg(not(windows))]
mod linux {
    use super::{DiskHealth, DriveModel, NativeSmart, PhysicalInfo, StorageMap};
    use serde_json::Value;
    use std::path::Path;
    use std::process::Command;

    const SERVICE: &str = "org.freedesktop.UDisks2";
    const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
    const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";

    fn call(object: &str, interface: &str, method: &str, rest: &[&str]) -> Option<Value> {
        let output = Command::new("busctl")
            .args([
                "--json=short",
                "--timeout=5",
                "call",
                SERVICE,
                object,
                interface,
                method,
            ])
            .args(rest)
            .output()
            .ok()?;
        let answer: Value = serde_json::from_slice(&output.stdout).ok()?;
        answer.get("data")?.get(0).cloned()
    }

    /// The drives themselves, without the ones that only stand for a file or
    /// for memory.
    fn drives() -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir("/sys/block")
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                !["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"]
                    .iter()
                    .any(|start| name.starts_with(start))
            })
            .collect();
        all.sort();
        all
    }

    /// The drive a partition is on, also through LUKS and LVM.
    pub(super) fn drive_of(class: &Path, device: &str, drives: &[String]) -> Option<String> {
        let mut name = device.to_owned();
        for _ in 0..6 {
            if drives.contains(&name) {
                return Some(name);
            }
            let folder = class.join(&name);
            let below = std::fs::read_dir(folder.join("slaves"))
                .ok()
                .and_then(|mut all| all.next()?.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned());
            name = match below {
                Some(below) => below,
                // `/sys/devices/.../nvme0n1/nvme0n1p2`
                None => std::fs::canonicalize(folder)
                    .ok()?
                    .parent()?
                    .file_name()?
                    .to_string_lossy()
                    .into_owned(),
            };
        }
        None
    }

    fn number(value: &Value) -> Option<u64> {
        value.get("data")?.as_u64()
    }

    /// Kelvin as degrees.
    fn degrees(kelvin: f64) -> Option<u8> {
        let celsius = kelvin - 273.15;
        (1.0..=150.0)
            .contains(&celsius)
            .then_some(celsius.round() as u8)
    }

    pub(super) fn nvme(properties: &Value, attributes: &Value) -> NativeSmart {
        let used = number(&attributes["percent_used"]).map(|used| used.min(255) as u8);
        let life = used.map(|used| 100u8.saturating_sub(used));
        let warnings: Vec<&str> = properties["SmartCriticalWarning"]["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let errors = number(&attributes["media_errors"]);
        let health = if !warnings.is_empty() {
            DiskHealth::Critical {
                reason: format!("The drive warns: {}", warnings.join(", ")),
            }
        } else if let Some(life) = life {
            DiskHealth::from_wear(life)
        } else {
            DiskHealth::Good
        };
        NativeSmart {
            source: "NVMe health log",
            health_percent: life,
            percentage_used: used,
            temperature_c: number(&properties["SmartTemperature"]).and_then(|k| degrees(k as f64)),
            power_on_hours: number(&properties["SmartPowerOnHours"])
                .and_then(|hours| u32::try_from(hours).ok()),
            uncorrectable_errors: errors,
            data_read_bytes: number(&attributes["total_data_read"]),
            data_written_bytes: number(&attributes["total_data_written"]),
            health: Some(health),
            ..Default::default()
        }
    }

    pub(super) fn ata(properties: &Value) -> Result<NativeSmart, String> {
        if properties["SmartSupported"]["data"] != true {
            return Err("This drive has no SMART".to_owned());
        }
        if properties["SmartEnabled"]["data"] != true {
            return Err("SMART is switched off in this drive".to_owned());
        }
        let bad = properties["SmartNumBadSectors"]["data"]
            .as_i64()
            .and_then(|count| u64::try_from(count).ok());
        let health = if properties["SmartFailing"]["data"] == true {
            DiskHealth::Critical {
                reason: "The drive says that it is about to fail".to_owned(),
            }
        } else if bad.is_some_and(|bad| bad > 0) {
            DiskHealth::Warning {
                reason: "The drive has replaced damaged sectors".to_owned(),
            }
        } else {
            DiskHealth::Good
        };
        Ok(NativeSmart {
            source: "ATA SMART",
            temperature_c: properties["SmartTemperature"]["data"]
                .as_f64()
                .and_then(degrees),
            power_on_hours: number(&properties["SmartPowerOnSeconds"])
                .and_then(|seconds| u32::try_from(seconds / 3600).ok()),
            reallocated_sectors: bad,
            health: Some(health),
            ..Default::default()
        })
    }

    /// Some drives are listed without a word about which device they are.
    pub(super) fn drive_called<'a>(
        all: &'a serde_json::Map<String, Value>,
        model: &str,
        serial: &str,
    ) -> Option<&'a str> {
        let is = |drive: &Value, what: &str, wanted: &str| {
            !wanted.is_empty()
                && drive["org.freedesktop.UDisks2.Drive"][what]["data"]
                    .as_str()
                    .is_some_and(|said| said.trim() == wanted)
        };
        let by = |what: &'static str, wanted: String| {
            let mut found = all
                .iter()
                .filter(move |(_, drive)| is(drive, what, &wanted));
            // Two of the same kind cannot be told apart by their model.
            found.next().filter(|_| found.next().is_none())
        };
        by("Serial", serial.to_owned())
            .or_else(|| by("Model", model.to_owned()))
            .map(|(path, _)| path.as_str())
    }

    pub fn read() -> StorageMap {
        let mut map = StorageMap::default();
        let drives = drives();
        let objects = call(
            "/org/freedesktop/UDisks2",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            &[],
        );
        map.predict_queried = objects.is_some();
        for (index, name) in (0u32..).zip(&drives) {
            let read = |file: &str| {
                std::fs::read_to_string(Path::new("/sys/block").join(name).join(file))
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default()
            };
            let model = read("device/model");
            let link = std::fs::canonicalize(Path::new("/sys/block").join(name))
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let info = PhysicalInfo {
                bus_type: if name.starts_with("nvme") {
                    17
                } else if link.contains("/usb") {
                    7
                } else {
                    11
                },
                media_type: if read("queue/rotational") == "1" {
                    3
                } else {
                    4
                },
                name: model.clone(),
            };
            map.info.push((index, info));
            map.drives.push(DriveModel { index, model });
            let Some(all) = objects.as_ref().and_then(Value::as_object) else {
                continue;
            };
            let object = all
                .get(&format!("/org/freedesktop/UDisks2/block_devices/{name}"))
                .and_then(|block| block["org.freedesktop.UDisks2.Block"]["Drive"]["data"].as_str())
                .filter(|drive| all.contains_key(*drive))
                .or_else(|| {
                    drive_called(
                        all,
                        &map.drives[index as usize].model,
                        &read("device/serial"),
                    )
                })
                .unwrap_or_default();
            let Some(drive) = all.get(object) else {
                continue;
            };
            let reading = if let Some(properties) = drive.get(NVME) {
                let attributes = call(object, NVME, "SmartGetAttributes", &["a{sv}", "0"])
                    .unwrap_or(Value::Null);
                Ok(nvme(properties, &attributes))
            } else if let Some(properties) = drive.get(ATA) {
                ata(properties)
            } else {
                Err("The drive does not report its health".to_owned())
            };
            map.native.push((index, reading));
        }
        let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
        for line in mounts.lines() {
            let mut words = line.split(' ');
            let (Some(device), Some(place)) = (words.next(), words.next()) else {
                continue;
            };
            if !device.starts_with("/dev/") {
                continue;
            }
            // `/dev/mapper/root` leads to `/dev/dm-0`.
            let Some(device) = std::fs::canonicalize(device)
                .ok()
                .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
            else {
                continue;
            };
            if let Some(index) = drive_of(Path::new("/sys/class/block"), &device, &drives)
                .and_then(|drive| drives.iter().position(|name| *name == drive))
            {
                let place = place.replace("\\040", " ");
                map.volume_to_drive.push((place, index as u32));
            }
        }
        map
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        #[test]
        fn reads_the_health_of_an_nvme_drive() {
            let properties = json!({"SmartCriticalWarning": {"data": []}, "SmartPowerOnHours": {"data": 6186}, "SmartTemperature": {"data": 308}});
            let attributes = json!({"percent_used": {"data": 8}, "media_errors": {"data": 0}, "total_data_written": {"data": 52_169_555_456_000_u64}});
            let smart = nvme(&properties, &attributes);
            assert_eq!(smart.health_percent, Some(92));
            assert_eq!(
                (smart.temperature_c, smart.power_on_hours),
                (Some(35), Some(6186))
            );
            assert_eq!(smart.health, Some(DiskHealth::from_wear(92)));
            let bad = json!({"SmartCriticalWarning": {"data": ["spare"]}});
            assert!(matches!(
                nvme(&bad, &Value::Null).health,
                Some(DiskHealth::Critical { .. })
            ));
        }

        #[test]
        fn finds_a_drive_by_its_serial_number_or_model() {
            let drive = |model: &str, serial: &str| json!({"org.freedesktop.UDisks2.Drive": {"Model": {"data": model}, "Serial": {"data": serial}}});
            let all = json!({"/a": drive("SSD", "1"), "/b": drive("SSD", "2"), "/c": drive("HDD", ""), "/d": {}});
            let all = all.as_object().unwrap();
            assert_eq!(drive_called(all, "SSD", "2"), Some("/b"));
            assert_eq!(drive_called(all, "SSD", ""), None);
            assert_eq!(drive_called(all, "HDD", "9"), Some("/c"));
            assert_eq!(drive_called(all, "", ""), None);
        }

        #[test]
        fn reads_the_health_of_a_sata_drive() {
            let mut drive = json!({"SmartSupported": {"data": true}, "SmartEnabled": {"data": true}, "SmartFailing": {"data": false}, "SmartNumBadSectors": {"data": 0}, "SmartPowerOnSeconds": {"data": 7200}, "SmartTemperature": {"data": 310.15}});
            let smart = ata(&drive).unwrap();
            assert_eq!(
                (smart.power_on_hours, smart.temperature_c),
                (Some(2), Some(37))
            );
            assert_eq!(smart.health, Some(DiskHealth::Good));
            drive["SmartFailing"]["data"] = json!(true);
            assert!(matches!(
                ata(&drive).unwrap().health,
                Some(DiskHealth::Critical { .. })
            ));
            assert!(ata(&json!({})).is_err());
        }
    }
}

/// On Linux nobody has to be an administrator for it.
const ASK: &str = if cfg!(windows) {
    " - run as administrator to read it"
} else {
    ""
};

/// Enriches a disk list with predictive-failure readings and SMART counters
/// where possible. Unmatched disks keep an explicit "Unknown" reason.
pub fn enrich(disks: &mut [DiskInfo]) {
    let map = read_storage_map();
    for disk in disks.iter_mut() {
        let (health, index) = map.health_for(disk);
        disk.health = health;
        disk.smart = index.map(|i| map.smart_for(i)).unwrap_or_default();
        // Volumes without a label: show the drive model instead of nothing.
        if disk.name.trim().is_empty()
            && let Some(model) = index.and_then(|i| map.model_for(i))
        {
            disk.name = model.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_model::DiskKind;

    fn disk(mount: &str, name: &str) -> DiskInfo {
        DiskInfo {
            id: mount.to_owned(),
            name: name.to_owned(),
            mount: mount.to_owned(),
            kind: DiskKind::Ssd,
            file_system: "NTFS".to_owned(),
            total_bytes: 100,
            free_bytes: 50,
            used_bytes: 50,
            health: DiskHealth::Unknown {
                reason: "test".to_owned(),
            },
            smart: DiskSmart::default(),
        }
    }

    #[test]
    fn matches_a_volume_to_its_physical_drive() {
        let map = StorageMap {
            predict: vec![(1, DiskHealth::Good)],
            predict_queried: true,
            volume_to_drive: vec![("C:".to_owned(), 1), ("E:".to_owned(), 1)],
            ..StorageMap::default()
        };
        let (health, index) = map.health_for(&disk("C:\\", "TEAM TM8FPD512G"));
        assert_eq!(health, DiskHealth::Good);
        assert_eq!(index, Some(1));
        // The same drive serves E:.
        let (health, _) = map.health_for(&disk("E:\\", "TEAM TM8FPD512G"));
        assert_eq!(health, DiskHealth::Good);
    }

    #[test]
    fn falls_back_to_the_drive_model_name() {
        let map = StorageMap {
            predict: vec![(
                0,
                DiskHealth::Critical {
                    reason: "SMART predicts a drive failure".to_owned(),
                },
            )],
            predict_queried: true,
            drives: vec![DriveModel {
                index: 0,
                model: "ST1000LM035-1RK172".to_owned(),
            }],
            ..StorageMap::default()
        };
        let (health, index) = map.health_for(&disk("D:\\", "ST1000LM035-1RK172"));
        assert!(matches!(health, DiskHealth::Critical { .. }));
        assert_eq!(index, Some(0));
    }

    #[test]
    fn unmatched_volumes_are_unknown_with_a_reason() {
        let map = StorageMap {
            predict_queried: true,
            ..StorageMap::default()
        };
        let (health, index) = map.health_for(&disk("F:\\", "Mystery Disk"));
        match health {
            DiskHealth::Unknown { reason } => assert!(!reason.is_empty()),
            other => panic!("expected unknown, got {other:?}"),
        }
        assert_eq!(index, None);
    }

    #[test]
    fn a_drive_without_a_reading_is_unknown_not_good() {
        let map = StorageMap {
            predict_queried: true,
            volume_to_drive: vec![("C:".to_owned(), 1)],
            ..StorageMap::default()
        };
        let (health, index) = map.health_for(&disk("C:\\", "Disk"));
        assert!(matches!(health, DiskHealth::Unknown { .. }));
        assert_eq!(index, Some(1));
    }

    #[test]
    fn smart_merges_counters_and_prediction() {
        let map = StorageMap {
            predict: vec![(
                0,
                DiskHealth::Critical {
                    reason: "fail".to_owned(),
                },
            )],
            counters: vec![(
                0,
                DiskSmart {
                    temperature_c: Some(41),
                    wear_percent: Some(12),
                    power_on_hours: Some(900),
                    ..DiskSmart::default()
                },
            )],
            ..StorageMap::default()
        };
        let smart = map.smart_for(0);
        assert_eq!(smart.temperature_c, Some(41));
        assert_eq!(smart.wear_percent, Some(12));
        assert_eq!(smart.power_on_hours, Some(900));
        assert_eq!(smart.predict_failure, Some(true));
        // Drives with no reading get an empty record, never a fake one.
        assert!(map.smart_for(7).is_empty());
    }

    #[test]
    fn parses_wmi_identifiers() {
        assert_eq!(physical_drive_index("\\\\.\\PHYSICALDRIVE2"), Some(2));
        assert_eq!(physical_drive_index("SCSI\\DISK&VEN_NVME\\5&4E31"), None);
        // What WMI really returns for association endpoints.
        assert_eq!(
            physical_drive_index(
                r#"\\PC\root\cimv2:Win32_DiskDrive.DeviceID="\\\\.\\PHYSICALDRIVE1""#
            ),
            Some(1)
        );
        assert_eq!(
            quoted_device_id(r#"\\PC\root\cimv2:Win32_LogicalDisk.DeviceID="C:""#),
            Some("C:".to_owned())
        );
        assert_eq!(
            quoted_device_id(
                r#"\\PC\root\cimv2:Win32_DiskPartition.DeviceID="Disk #1, Partition #0""#
            ),
            Some("Disk #1, Partition #0".to_owned())
        );
        assert_eq!(partition_drive_index("Disk #1, Partition #3"), Some(1));
        assert_eq!(
            quoted_device_id("Win32_LogicalDisk (DeviceID = \"C:\")"),
            Some("C:".to_owned())
        );
        assert_eq!(volume_root("c:\\"), Some("C:".to_owned()));
        assert_eq!(volume_root("\\\\server\\share"), None);
    }
}
