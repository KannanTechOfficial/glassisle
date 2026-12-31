#[derive(Clone, Debug, PartialEq, Default)]
pub struct Machine {
    pub processor: Processor,
    pub memory: Memory,
    pub drives: Vec<Drive>,
    pub graphics: Vec<Graphics>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Processor {
    pub name: String,
    /// In MHz.
    pub base: u32,
    pub now: u32,
    pub cores: u32,
    pub logical: u32,
    /// Level 1 to 3, in bytes.
    pub cache: [u64; 3],
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Seconds since it was switched on.
    pub up: u64,
}

/// In bytes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Memory {
    pub available: u64,
    pub cached: u64,
    pub committed: u64,
    pub limit: u64,
    pub paged: u64,
    pub fixed: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Drive {
    pub number: u32,
    /// `C: E:`
    pub letters: String,
    pub model: String,
    /// `None` when the drive does not say.
    pub solid: Option<bool>,
    pub size: u64,
    /// 0–1.
    pub busy: f32,
    /// Bytes per second.
    pub read: f64,
    pub write: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Graphics {
    pub name: String,
    /// The busiest of its parts, as Task Manager counts, 0–1.
    pub busy: f32,
    pub used: u64,
    pub total: u64,
    /// In degrees Celsius.
    pub heat: Option<f32>,
}

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}
fn number(p: impl AsRef<Path>) -> Option<u64> {
    read(p).parse().ok()
}
/// `48K`
fn size(t: &str) -> u64 {
    let n = t.trim_end_matches(['K', 'M']).parse::<u64>().unwrap_or(0);
    n << if t.ends_with('M') { 20 } else { 10 }
}
fn cpus() -> Vec<std::path::PathBuf> {
    let all = std::fs::read_dir("/sys/devices/system/cpu").into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| p.file_name().and_then(|n| n.to_str()?.strip_prefix("cpu")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).collect()
}
fn processor() -> Processor {
    let info = read("/proc/cpuinfo");
    let name = info.lines().find_map(|l| l.strip_prefix("model name")).and_then(|l| l.split_once(':')).map(|l| l.1.trim().replace("(R)", "").replace("(TM)", "")).unwrap_or_default();
    let mut p = Processor { name, ..Default::default() };
    let (mut cores, mut caches) = (HashSet::new(), HashSet::new());
    for c in cpus() {
        p.logical += 1;
        cores.insert((read(c.join("topology/physical_package_id")), read(c.join("topology/core_id"))));
        p.base = p.base.max(number(c.join("cpufreq/base_frequency")).unwrap_or(0) as u32 / 1000);
        for i in std::fs::read_dir(c.join("cache")).into_iter().flatten().flatten().map(|e| e.path()) {
            let (level, shared) = (number(i.join("level")).unwrap_or(0) as usize, read(i.join("shared_cpu_list")));
            // Several processors have some of them in common.
            if (1..=3).contains(&level) && caches.insert((level, read(i.join("type")), shared)) {
                p.cache[level - 1] += size(&read(i.join("size")));
            }
        }
    }
    p.cores = cores.len() as u32;
    p
}

struct Before {
    ticks: u64,
    read: u64,
    written: u64,
    at: Instant,
}
/// Looks at the computer, and knows how it was the last time.
pub struct Watch {
    processor: Processor,
    before: HashMap<String, Before>,
}
impl Default for Watch {
    fn default() -> Self {
        Self::new()
    }
}
impl Watch {
    pub fn new() -> Watch {
        Watch { processor: processor(), before: HashMap::new() }
    }
    /// `cards`: they have been looked at already.
    pub fn look(&mut self, cards: &[crate::gpu::Gpu]) -> Machine {
        let mut p = self.processor.clone();
        let clocks: Vec<u64> = cpus().iter().filter_map(|c| number(c.join("cpufreq/scaling_cur_freq"))).collect();
        p.now = (clocks.iter().sum::<u64>() / clocks.len().max(1) as u64 / 1000) as u32;
        p.processes = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit())).count() as u32;
        // `0.52 0.58 0.59 3/2121 12345`
        p.threads = read("/proc/loadavg").split('/').nth(1).and_then(|r| r.split(' ').next()?.parse().ok()).unwrap_or(0);
        p.handles = read("/proc/sys/fs/file-nr").split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        p.up = read("/proc/uptime").split('.').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let info = read("/proc/meminfo");
        let kb = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')?.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) << 10;
        let memory = Memory { available: kb("MemAvailable"), cached: kb("Cached") + kb("Buffers"), committed: kb("Committed_AS"), limit: kb("MemTotal") + kb("SwapTotal"), paged: kb("SReclaimable"), fixed: kb("SUnreclaim") + kb("KernelStack") + kb("PageTables") };
        let mut graphics: Vec<_> = cards.to_vec();
        graphics.sort_by_key(|g| g.id);
        let graphics = graphics.into_iter().map(|g| Graphics { name: g.name, busy: g.load, used: g.used, total: g.total, heat: g.celsius }).collect();
        Machine { processor: p, memory, drives: self.drives(), graphics }
    }
    fn drives(&mut self) -> Vec<Drive> {
        let mounts = crate::stats::mounts();
        let stats = read("/proc/diskstats");
        let mut names: Vec<String> = std::fs::read_dir("/sys/block").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        // Not those that are made of files or memory.
        names.retain(|n| Path::new(&format!("/sys/block/{n}/device")).exists() && number(format!("/sys/block/{n}/size")).unwrap_or(0) > 0);
        names.sort();
        let mut out = vec![];
        for (k, n) in names.iter().enumerate() {
            let dir = format!("/sys/block/{n}");
            let letters: Vec<String> = mounts.iter().filter(|(dev, _)| crate::stats::drive_of(dev).as_deref() == Some(n)).map(|(_, at)| at.rsplit('/').find(|p| !p.is_empty()).unwrap_or("/").to_string()).collect();
            let mut d = Drive {
                number: k as u32,
                letters: letters.join(" "),
                model: read(format!("{dir}/device/model")),
                solid: number(format!("{dir}/queue/rotational")).map(|r| r == 0),
                size: number(format!("{dir}/size")).unwrap_or(0) * 512,
                ..Default::default()
            };
            if let Some((read, written, ticks)) = crate::stats::counted(&stats, n) {
                let now = Before { ticks, read, written, at: Instant::now() };
                if let Some(b) = self.before.get(n) {
                    let past = (now.at - b.at).as_secs_f64().max(0.05);
                    d.busy = (ticks.saturating_sub(b.ticks) as f64 / 1000.0 / past).min(1.0) as f32;
                    (d.read, d.write) = (read.saturating_sub(b.read) as f64 / past, written.saturating_sub(b.written) as f64 / past);
                }
                self.before.insert(n.clone(), now);
            }
            out.push(d);
        }
        out
    }
}
