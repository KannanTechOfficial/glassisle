pub use crate::gpu::Gpu;
pub use smooth_core::stats::{By, Instance, Process};
use std::collections::{HashMap, HashSet};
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
    cards: crate::gpu::Cards,
    drives: HashMap<String, (u64, Instant)>,
    /// Processor time of each process, what it is, and that of all together.
    each: HashMap<Instance, (u64, String)>,
    whole: u64,
    each_at: Option<Instant>,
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
        if ask.disk_activity {
            self.activity(&mut s.disks);
        } else {
            self.drives.clear();
        }
        if ask.gpu {
            s.gpus = self.cards.sample(ask.celsius, &ask.card);
        } else {
            self.cards.rest();
        }
        s
    }
    /// How much of the graphics cards each process used, by the last `sample`.
    pub fn graphics(&self) -> HashMap<u32, f32> {
        self.cards.programs()
    }
    fn activity(&mut self, disks: &mut [Disk]) {
        let (mounts, stats, now) = (mounts(), read("/proc/diskstats"), Instant::now());
        let mut seen = HashMap::new();
        for d in disks {
            let Some(drive) = mounts.iter().find(|m| m.1 == d.at).and_then(|m| drive_of(&m.0)) else { continue };
            let Some((_, _, ticks)) = counted(&stats, &drive) else { continue };
            if let Some((was, at)) = self.drives.get(&drive) {
                d.busy = (ticks.saturating_sub(*was) as f64 / 1000.0 / (now - *at).as_secs_f64().max(0.05)).min(1.0) as f32;
            }
            seen.insert(drive, (ticks, now));
        }
        self.drives = seen;
    }
    /// Forget the times of the processes, so that looking again starts fresh.
    pub fn clear_top(&mut self) {
        (self.each, self.whole, self.each_at) = Default::default();
    }
    /// The hungriest programs, with the processes that work for them. `windows`: which have a window.
    pub fn top(&mut self, n: usize, by: By, windows: &HashSet<u32>) -> Vec<Process> {
        if self.each_at.is_some_and(|t| t.elapsed().as_secs() > 5) {
            self.clear_top();
        }
        let whole = jiffies();
        let past = whole.saturating_sub(self.whole).max(1);
        let fresh = self.each_at.is_none();
        let mut seen = HashMap::new();
        let mut samples = vec![];
        for p in crate::procs::all() {
            // Threads of the kernel are not programs.
            if p.parent == 2 || p.pid == 2 {
                continue;
            }
            let id = Instance { pid: p.pid, started: p.started };
            let old = self.each.remove(&id);
            let cpu = old.as_ref().filter(|_| !fresh).map_or(0.0, |o| p.used.saturating_sub(o.0) as f32 / past as f32);
            let exe = old.map(|o| o.1).unwrap_or_else(|| Some(crate::procs::path(p.pid)).filter(|e| !e.is_empty()).unwrap_or(p.name));
            seen.insert(id, (p.used, exe.clone()));
            // What starts programs is not what they work for.
            let parent = if crate::procs::launcher(p.parent) { 0 } else { p.parent };
            samples.push(smooth_core::stats::Sample { id, parent, exe, cpu, memory: p.memory });
        }
        (self.each, self.whole, self.each_at) = (seen, whole, Some(Instant::now()));
        let gpu = |all: &[Instance]| self.cards.program(&all.iter().map(|i| i.pid).collect::<Vec<_>>());
        smooth_core::stats::top(&samples, windows, n, by, gpu)
    }
}

/// Time of all processors together, in the unit the kernel counts in.
pub(crate) fn jiffies() -> u64 {
    read("/proc/stat").lines().next().unwrap_or_default().split_whitespace().skip(1).take(8).filter_map(|n| n.parse::<u64>().ok()).sum()
}
/// All memory of the computer, in bytes.
pub(crate) fn memory() -> u64 {
    read("/proc/meminfo").split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) << 10
}
/// Which device is mounted where; each only once.
pub(crate) fn mounts() -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let all = read("/proc/self/mounts");
    let one = |l: &str| {
        let mut f = l.split_whitespace();
        Some((f.next()?.to_string(), f.next()?.replace("\\040", " ")))
    };
    all.lines().filter_map(one).filter(|(d, _)| d.starts_with("/dev/") && !d.starts_with("/dev/loop") && seen.insert(d.clone())).collect()
}
/// `/dev/nvme0n1p2` is on `nvme0n1`, and one that is encrypted on whatever is below it.
pub(crate) fn drive_of(dev: &str) -> Option<String> {
    let real = std::fs::canonicalize(dev).ok()?;
    let mut name = real.file_name()?.to_string_lossy().into_owned();
    for _ in 0..4 {
        let dir = std::fs::canonicalize(format!("/sys/class/block/{name}")).ok()?;
        if dir.join("partition").exists() {
            return Some(dir.parent()?.file_name()?.to_string_lossy().into_owned());
        }
        match std::fs::read_dir(dir.join("slaves")).ok().and_then(|mut d| d.next()?.ok()) {
            Some(below) => name = below.file_name().to_string_lossy().into_owned(),
            None => return Some(name),
        }
    }
    Some(name)
}
/// Bytes read and written, and milliseconds at work.
pub(crate) fn counted(diskstats: &str, drive: &str) -> Option<(u64, u64, u64)> {
    let f: Vec<&str> = diskstats.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.get(2) == Some(&drive))?;
    let n = |k: usize| f.get(k)?.parse::<u64>().ok();
    Some((n(5)? * 512, n(9)? * 512, n(12)?))
}
/// The network adapters there are to choose from.
pub fn adapters() -> Vec<Adapter> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "lo").collect();
    v.sort();
    v.into_iter().map(|n| Adapter { id: n.clone(), name: n }).collect()
}

/// Whether a list may offer to end it: not what the session itself needs, and of what belongs to the system only what has a window.
pub fn may_end(p: &Process) -> bool {
    let own = std::env::current_exe().unwrap_or_default();
    let name = p.exe.rsplit('/').next().unwrap_or_default();
    p.exe.starts_with('/') && std::path::Path::new(&p.exe) != own && !crate::procs::needed(name) && (p.window || !p.exe.starts_with("/usr/lib/systemd") && !p.exe.contains("/libexec/"))
}
/// End a program and all that works for it.
pub fn end(p: &Process) -> bool {
    may_end(p) && crate::procs::end_all(p.all.iter().map(|i| (i.pid, i.started as i64)).collect())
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
