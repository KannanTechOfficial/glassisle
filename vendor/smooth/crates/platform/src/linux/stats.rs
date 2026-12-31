pub use crate::gpu::Gpu;
pub use smooth_core::stats::{By, Instance, Process};
use std::collections::HashSet;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    /// Drives have none here; those that are told apart by one are made up.
    pub letter: char,
    /// Where it is mounted.
    pub at: String,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}

impl Disk {
    /// What tells it apart: a letter if it has one, as in the pictures that are painted for comparison, or where it is mounted.
    pub fn short(&self) -> String {
        if self.at.is_empty() {
            format!("{}:", self.letter)
        } else {
            self.at.rsplit('/').find(|n| !n.is_empty()).unwrap_or("/").to_string()
        }
    }
    /// The folder that has all of it.
    pub fn root(&self) -> String {
        self.at.clone()
    }
    pub fn name(&self) -> String {
        let label = if self.label.is_empty() { smooth_core::i18n::tr("Disk") } else { &self.label };
        format!("{label} {}", smooth_core::i18n::together(format!("({})", self.short())))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    /// Seconds since Windows was started.
    pub uptime: i64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    /// The name of the network adapter that was asked for, if it is there.
    pub adapter: String,
    /// The one that stands for all comes first.
    pub gpus: Vec<Gpu>,
}

/// What is wanted besides the load of the processor, the memory and the traffic.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub disks: bool,
    pub disk_activity: bool,
    /// Which network adapter; empty for the one that leads to the internet.
    pub adapter: String,
    pub gpu: bool,
    /// The name of a graphics card; empty for the busiest.
    pub card: String,
    pub celsius: bool,
    /// The programs that take the most of something, and which processes have a window.
    pub top: Option<(By, HashSet<u32>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Adapter {
    pub id: String,
    pub name: String,
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Remembers the counters of the last look: most numbers are the difference between two.
#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    net: Option<(Instant, u64, u64)>,
}

impl Sampler {
    pub fn sample(&mut self, ask: &Ask) -> Stats {
        let mut s = Stats { adapter: ask.adapter.clone(), ..Default::default() };
        let line = read("/proc/stat");
        let t: Vec<u64> = line.lines().next().unwrap_or_default().split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
        if t.len() >= 8 {
            // Guests are counted among the users already.
            let (all, idle) = (t[..8].iter().sum::<u64>(), t[3] + t[4]);
            let (past, rest) = (all.saturating_sub(self.cpu.0), idle.saturating_sub(self.cpu.1));
            if self.cpu.0 > 0 && past > 0 {
                s.cpu = 1.0 - (rest as f32 / past as f32).min(1.0);
            }
            self.cpu = (all, idle);
        }
        let memory = read("/proc/meminfo");
        let kb = |k: &str| memory.lines().find_map(|l| l.strip_prefix(k)?.trim_start_matches(':').split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) * 1024;
        s.mem_total = kb("MemTotal");
        s.mem_used = s.mem_total.saturating_sub(kb("MemAvailable"));
        s.uptime = read("/proc/uptime").split('.').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        // Only what goes out of this computer: not the bridges and pairs of containers.
        let real = |n: &str| std::path::Path::new(&format!("/sys/class/net/{n}/device")).exists();
        let (mut down, mut up) = (0, 0);
        for l in read("/proc/net/dev").lines().skip(2) {
            let Some((name, rest)) = l.split_once(':') else { continue };
            let name = name.trim();
            let v: Vec<u64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if v.len() > 8 && if ask.adapter.is_empty() { real(name) } else { name == ask.adapter } {
                (down, up) = (down + v[0], up + v[8]);
            }
        }
        let now = Instant::now();
        if let Some((at, d, u)) = self.net {
            let past = (now - at).as_secs_f64().max(0.1);
            (s.down, s.up) = (down.saturating_sub(d) as f64 / past, up.saturating_sub(u) as f64 / past);
        }
        self.net = Some((now, down, up));
        if ask.disks {
            s.disks = disks();
        }
        s
    }
}

/// The drives with files of the user, that of the system first. Each only once, wherever it is mounted.
pub fn disks() -> Vec<Disk> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for l in read("/proc/self/mounts").lines() {
        let mut f = l.split_whitespace();
        let (Some(dev), Some(at), Some(kind)) = (f.next(), f.next(), f.next()) else { continue };
        let at = at.replace("\\040", " ");
        let system = ["/boot", "/snap", "/var/lib", "/var/snap"].iter().any(|p| at.starts_with(p));
        if !dev.starts_with("/dev/") || dev.starts_with("/dev/loop") || system || kind == "squashfs" || !seen.insert(dev.to_string()) {
            continue;
        }
        let Ok(v) = rustix::fs::statvfs(at.as_str()) else { continue };
        let label = if at == "/" { String::new() } else { at.rsplit('/').next().unwrap_or_default().to_string() };
        out.push(Disk { letter: '/', at, label, free: v.f_bavail * v.f_frsize, total: v.f_blocks * v.f_frsize, busy: 0.0 });
    }
    out.sort_by_key(|d| !d.label.is_empty());
    out
}
