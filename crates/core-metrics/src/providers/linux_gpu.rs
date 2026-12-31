// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Graphics cards on Linux, from what their kernel drivers write into `/sys`
//! and, for the load, into `/proc/<pid>/fdinfo`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use core_model::{GpuSnapshot, Metric};

use super::GpuProvider;

fn number(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The folders `card0`, `card1` of the cards themselves, not of their outputs.
fn cards() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix("card")
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|entry| entry.path())
        .collect();
    all.sort();
    all
}

/// The name out of the list of PCI devices every distribution has.
fn name_of(list: &str, vendor: &str, device: &str) -> Option<String> {
    let mut maker = None;
    for line in list.lines() {
        if line.starts_with('#') || line.starts_with("\t\t") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            if let Some(maker) = maker
                && let Some(name) = rest.strip_prefix(device)
            {
                let name = name.trim();
                // `Raptor Lake-P [Iris Xe Graphics]`: the name people know.
                let known = name
                    .split_once('[')
                    .and_then(|(_, rest)| rest.split_once(']'))
                    .map_or(name, |(known, _)| known);
                return Some(format!("{maker} {known}"));
            }
        } else if maker.is_some() {
            return None;
        } else if line.starts_with(vendor) {
            maker = Some(match vendor {
                "8086" => "Intel",
                "1002" => "AMD",
                "10de" => "NVIDIA",
                _ => line[vendor.len()..].trim(),
            });
        }
    }
    None
}

pub struct Card {
    name: String,
    device: PathBuf,
    card: PathBuf,
    hwmon: Option<PathBuf>,
    load: Option<super::gpu_load::GpuLoad>,
}

impl Card {
    /// The card with the most memory of its own, else the first one.
    pub fn find() -> Option<Self> {
        let card = cards()
            .into_iter()
            .max_by_key(|card| number(&card.join("device/mem_info_vram_total")).unwrap_or(0))?;
        let device = card.join("device");
        let id = |file: &str| {
            std::fs::read_to_string(device.join(file))
                .map(|text| text.trim().trim_start_matches("0x").to_owned())
                .unwrap_or_default()
        };
        let list = ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        let name = name_of(&list, &id("vendor"), &id("device")).unwrap_or_else(|| "GPU".to_owned());
        let hwmon = std::fs::read_dir(device.join("hwmon"))
            .ok()
            .and_then(|mut all| all.next()?.ok())
            .map(|entry| entry.path());
        Some(Self {
            name,
            hwmon,
            load: super::gpu_load::GpuLoad::open(),
            device,
            card,
        })
    }

    fn sensor(&self, names: &[&str]) -> Option<u64> {
        let folder = self.hwmon.as_ref()?;
        names.iter().find_map(|name| number(&folder.join(name)))
    }
}

fn metric<T>(value: Option<T>, reason: &str) -> Metric<T> {
    value.map_or_else(|| Metric::unavailable(reason), Metric::available)
}

impl GpuProvider for Card {
    fn sample(&mut self) -> GpuSnapshot {
        let usage = number(&self.device.join("gpu_busy_percent"))
            .map(|busy| Metric::available(busy as f32))
            .or_else(|| self.load.as_mut().map(|load| load.sample().usage_percent));
        let own = number(&self.device.join("mem_info_vram_total")).filter(|total| *total > 0);
        let shared = "This graphics chip uses the memory of the computer";
        let clock = self
            .sensor(&["freq1_input"])
            .map(|hertz| (hertz / 1_000_000) as u32)
            .or_else(|| {
                ["gt/gt0/rps_act_freq_mhz", "gt_act_freq_mhz"]
                    .iter()
                    .find_map(|file| number(&self.card.join(file)))
                    .map(|mhz| mhz as u32)
            });
        let fan = self
            .sensor(&["pwm1"])
            .map(|value| (value * 100 / 255) as u32);
        GpuSnapshot {
            name: self.name.clone(),
            usage_percent: usage
                .unwrap_or_else(|| Metric::unavailable("The driver does not say how busy it is")),
            temperature_c: metric(
                self.sensor(&["temp1_input"]).map(|t| t as f32 / 1000.0),
                "It shares the sensor of the processor",
            ),
            power_watts: metric(
                self.sensor(&["power1_average", "power1_input"])
                    .map(|microwatts| microwatts as f32 / 1e6),
                "The driver does not report the power",
            ),
            memory_used_mb: metric(
                own.and_then(|_| number(&self.device.join("mem_info_vram_used")))
                    .map(|bytes| bytes / (1024 * 1024)),
                shared,
            ),
            memory_total_mb: metric(own.map(|bytes| bytes / (1024 * 1024)), shared),
            core_clock_mhz: metric(clock, "The driver does not report the clock"),
            memory_clock_mhz: metric(
                self.sensor(&["freq2_input"])
                    .map(|hertz| (hertz / 1_000_000) as u32),
                shared,
            ),
            fan_percent: metric(fan, "It has no fan of its own"),
        }
    }
}

/// The engines of all drivers, each always in its place.
const ENGINES: [&str; 11] = [
    "render",
    "copy",
    "video",
    "video-enhance",
    "compute",
    "gfx",
    "dma",
    "dec",
    "enc",
    "vcn_dec",
    "vcn_enc",
];

/// What one file of a program says: whose it is, and nanoseconds per engine.
fn parse(text: &str) -> Option<(String, [u64; ENGINES.len()])> {
    let mut client = None;
    let mut device = "";
    let mut times = [0; ENGINES.len()];
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key {
            "drm-client-id" => client = Some(value),
            "drm-pdev" => device = value,
            _ => {
                if let Some(at) = key
                    .strip_prefix("drm-engine-")
                    .and_then(|engine| ENGINES.iter().position(|name| *name == engine))
                {
                    times[at] = value.split_whitespace().next()?.parse().ok()?;
                }
            }
        }
    }
    client.map(|client| (format!("{device}/{client}"), times))
}

struct Seen {
    /// The files that belong to a graphics card, and when that was looked up.
    files: Vec<PathBuf>,
    at: Instant,
    clients: HashMap<String, [u64; ENGINES.len()]>,
    total: [u64; ENGINES.len()],
}

/// The files programs have open to a card. Those of other users stay unknown.
fn files() -> Vec<PathBuf> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let Ok(open) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for file in open.flatten() {
            if std::fs::read_link(file.path()).is_ok_and(|to| to.starts_with("/dev/dri")) {
                all.push(entry.path().join("fdinfo").join(file.file_name()));
            }
        }
    }
    all
}

/// How long each engine has worked since this was first asked, in steps of
/// 100 ns. A program that ends takes its numbers along, so what it did is
/// added up here.
pub fn running_times() -> Vec<u64> {
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    if cards().is_empty() {
        return Vec::new();
    }
    let mut seen = SEEN.lock().unwrap_or_else(|held| held.into_inner());
    if seen
        .as_ref()
        .is_none_or(|seen| seen.at.elapsed() > Duration::from_secs(8))
    {
        let old = seen.take();
        let (clients, total) = old.map_or_else(Default::default, |old| (old.clients, old.total));
        *seen = Some(Seen {
            files: files(),
            at: Instant::now(),
            clients,
            total,
        });
    }
    let Some(seen) = seen.as_mut() else {
        return Vec::new();
    };
    let now: BTreeMap<_, _> = seen
        .files
        .iter()
        .filter_map(|file| parse(&std::fs::read_to_string(file).ok()?))
        .collect();
    for (client, times) in &now {
        if let Some(before) = seen.clients.get(client) {
            for (at, time) in times.iter().enumerate() {
                seen.total[at] += time.saturating_sub(before[at]);
            }
        }
    }
    seen.clients = now.into_iter().collect();
    seen.total
        .iter()
        .map(|nanoseconds| nanoseconds / 100)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_driver_says() {
        let text = "pos:\t0\ndrm-driver:\ti915\ndrm-client-id:\t30\ndrm-pdev:\t0000:00:02.0\ndrm-engine-render:\t25662044495 ns\ndrm-engine-capacity-video:\t2\ndrm-engine-video:\t7 ns\n";
        let (client, times) = parse(text).unwrap();
        assert_eq!(client, "0000:00:02.0/30");
        assert_eq!((times[0], times[2]), (25_662_044_495, 7));
        assert!(parse("pos: 0").is_none());
    }

    #[test]
    fn finds_the_name_of_a_card() {
        let list = "# list\n1002  Advanced Micro Devices\n\ta7a0  Wrong\n8086  Intel Corporation\n\t1234  Other\n\ta7a0  Raptor Lake-P [Iris Xe Graphics]\n\t\t1028 0c03  Sub\n8087  Next\n";
        assert_eq!(
            name_of(list, "8086", "a7a0").unwrap(),
            "Intel Iris Xe Graphics"
        );
        assert_eq!(name_of(list, "8086", "ffff"), None);
    }
}
