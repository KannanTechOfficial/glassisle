#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gpu {
    /// What Windows calls it until it starts again.
    pub id: u64,
    pub name: String,
    /// 0–1.
    pub load: f32,
    pub used: u64,
    pub total: u64,
    /// Not every one tells it.
    pub celsius: Option<f32>,
}

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}
struct Card {
    /// Where it is plugged in, such as `0000:00:02.0`.
    slot: String,
    name: String,
    device: PathBuf,
}
/// What it is called in the list every distribution has.
fn called(vendor: &str, device: &str) -> Option<String> {
    let all = std::fs::read("/usr/share/misc/pci.ids").or_else(|_| std::fs::read("/usr/share/hwdata/pci.ids")).ok()?;
    let all = String::from_utf8_lossy(&all);
    let (vendor, device) = (vendor.trim_start_matches("0x"), device.trim_start_matches("0x"));
    let mut lines = all.lines().skip_while(|l| !l.starts_with(vendor));
    let maker = lines.next()?.split_whitespace().nth(1)?.to_string();
    let start = format!("\t{device}  ");
    let full = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix(&start))?;
    // `Raptor Lake-P [Iris Xe Graphics]`: what is in brackets is what it is sold as.
    let sold = full.split_once('[').and_then(|(_, r)| r.split(']').next()).unwrap_or(full);
    Some(format!("{maker} {sold}"))
}
fn cards() -> Vec<Card> {
    let mut v: Vec<PathBuf> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.retain(|p| p.file_name().and_then(|n| n.to_str()?.strip_prefix("card")).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())));
    v.sort();
    let one = |p: PathBuf| {
        let device = p.join("device");
        let slot = std::fs::canonicalize(&device).ok()?.file_name()?.to_string_lossy().into_owned();
        let (vendor, id) = (read(device.join("vendor")), read(device.join("device")));
        Some(Card { slot, name: called(&vendor, &id).unwrap_or_else(|| "GPU".into()), device })
    };
    v.into_iter().filter_map(one).collect()
}

/// One program at one card, as the kernel counts it for each file it has open there.
#[derive(Debug, PartialEq, Default)]
struct Client {
    slot: String,
    id: String,
    memory: u64,
    /// Nanoseconds each part was at work, or how much of all its cycles.
    engines: Vec<(String, u64, Option<u64>)>,
}
fn client(text: &str) -> Option<Client> {
    let mut c = Client::default();
    let mut totals: HashMap<&str, u64> = HashMap::new();
    let mut cycles: Vec<(&str, u64)> = vec![];
    let number = |v: &str| v.split_whitespace().next()?.parse::<u64>().ok();
    let bytes = |v: &str| {
        let mut w = v.split_whitespace();
        let n = w.next()?.parse::<u64>().ok()?;
        Some(n * match w.next() {
            Some("KiB") => 1 << 10,
            Some("MiB") => 1 << 20,
            _ => 1,
        })
    };
    for (k, v) in text.lines().filter_map(|l| l.split_once(':')) {
        let v = v.trim();
        if k == "drm-pdev" {
            c.slot = v.into();
        } else if k == "drm-client-id" {
            c.id = v.into();
        } else if k.starts_with("drm-engine-capacity-") {
        } else if let Some(e) = k.strip_prefix("drm-engine-") {
            c.engines.push((e.into(), number(v)?, None));
        } else if let Some(e) = k.strip_prefix("drm-total-cycles-") {
            totals.insert(e, number(v)?);
        } else if let Some(e) = k.strip_prefix("drm-cycles-") {
            cycles.push((e, number(v)?));
        } else if k.starts_with("drm-resident-") || k.starts_with("drm-memory-") {
            c.memory += bytes(v).unwrap_or(0);
        }
    }
    c.engines.extend(cycles.into_iter().map(|(e, n)| (e.to_string(), n, totals.get(e).copied())));
    (!c.id.is_empty()).then_some(c)
}
/// All programs of this user that draw with a card. Those of others, and KWin, keep it to themselves.
fn clients() -> Vec<(u32, Client)> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = p.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        for f in std::fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten() {
            if !std::fs::read_link(f.path()).is_ok_and(|l| l.starts_with("/dev/dri")) {
                continue;
            }
            if let Some(c) = client(&read(p.path().join("fdinfo").join(f.file_name()))) {
                // The same one may be open several times, also in a helper.
                if seen.insert((c.slot.clone(), c.id.clone())) {
                    out.push((pid, c));
                }
            }
        }
    }
    out
}

/// Remembers how it was the last time.
#[derive(Default)]
pub struct Cards {
    all: Option<Vec<Card>>,
    before: HashMap<(String, String, String), (u64, Option<u64>)>,
    at: Option<Instant>,
    programs: HashMap<u32, f32>,
}
impl Cards {
    pub fn rest(&mut self) {
        (self.before, self.at, self.programs) = Default::default();
    }
    pub fn sample(&mut self, celsius: bool, wanted: &str) -> Vec<Gpu> {
        let now = Instant::now();
        let past = self.at.replace(now).map(|t| (now - t).as_nanos() as f64);
        let mut before = HashMap::new();
        let mut parts: HashMap<(String, String), f32> = HashMap::new();
        let mut memory: HashMap<String, u64> = HashMap::new();
        self.programs.clear();
        for (pid, c) in clients() {
            *memory.entry(c.slot.clone()).or_default() += c.memory;
            let mut most = 0.0_f32;
            for (e, n, total) in c.engines {
                let key = (c.slot.clone(), c.id.clone(), e.clone());
                if let (Some(past), Some(was)) = (past, self.before.get(&key)) {
                    let of = total.zip(was.1).map_or(past, |(t, w)| t.saturating_sub(w) as f64).max(1.0);
                    let load = (n.saturating_sub(was.0) as f64 / of).min(1.0) as f32;
                    most = most.max(load);
                    *parts.entry((c.slot.clone(), e)).or_default() += load;
                }
                before.insert(key, (n, total));
            }
            *self.programs.entry(pid).or_default() += most;
        }
        self.before = before;
        let all = self.all.get_or_insert_with(cards);
        let nvidia = if all.iter().any(|c| read(c.device.join("vendor")) == "0x10de") { nvidia() } else { vec![] };
        let mut out: Vec<Gpu> = vec![];
        for (n, c) in all.iter().enumerate() {
            let own = |f: &str| read(c.device.join(f)).parse::<u64>().ok();
            // The busiest part counts, as in Task Manager.
            let busiest = parts.iter().filter(|p| p.0 .0 == c.slot).map(|p| *p.1).fold(0.0, f32::max).min(1.0);
            let mut g = Gpu { id: n as u64 + 1, name: c.name.clone(), load: own("gpu_busy_percent").map_or(busiest, |p| p as f32 / 100.0), ..Default::default() };
            g.used = own("mem_info_vram_used").unwrap_or_else(|| memory.get(&c.slot).copied().unwrap_or(0));
            // Without memory of its own it takes what it needs from that of the computer.
            g.total = own("mem_info_vram_total").unwrap_or_else(crate::stats::memory);
            if celsius {
                let sensor = std::fs::read_dir(c.device.join("hwmon")).ok().and_then(|mut d| d.next()?.ok());
                g.celsius = sensor.and_then(|s| read(s.path().join("temp1_input")).parse::<f32>().ok()).map(|t| t / 1000.0);
            }
            if let Some(v) = nvidia.iter().find(|v| c.slot.to_lowercase().ends_with(&v.0)) {
                (g.name, g.load, g.used, g.total, g.celsius) = (v.1.name.clone(), v.1.load, v.1.used, v.1.total, v.1.celsius);
            }
            out.push(g);
        }
        // The one that stands for all comes first.
        out.sort_by(|a, b| (b.name == wanted).cmp(&(a.name == wanted)).then(b.load.total_cmp(&a.load)).then(a.id.cmp(&b.id)));
        out
    }
    /// How much of a card each process used, by the last `sample`.
    pub fn programs(&self) -> HashMap<u32, f32> {
        self.programs.clone()
    }
    pub fn program(&self, pids: &[u32]) -> f32 {
        pids.iter().filter_map(|p| self.programs.get(p)).sum::<f32>().min(1.0)
    }
}
/// Their driver tells it only through a program of its own.
fn nvidia() -> Vec<(String, Gpu)> {
    let said = super::run::ask("nvidia-smi", &["--query-gpu=pci.bus_id,name,utilization.gpu,memory.used,memory.total,temperature.gpu", "--format=csv,noheader,nounits"]).unwrap_or_default();
    let one = |l: &str| {
        let f: Vec<&str> = l.split(',').map(str::trim).collect();
        let n = |k: usize| f.get(k)?.parse::<f32>().ok();
        let slot = f.first()?.to_lowercase();
        // It writes more zeros in front.
        let slot = slot.get(slot.len().checked_sub(12)?..)?.to_string();
        Some((slot, Gpu { id: 0, name: f.get(1)?.to_string(), load: n(2).unwrap_or(0.0) / 100.0, used: (n(3)? as u64) << 20, total: (n(4)? as u64) << 20, celsius: n(5) }))
    };
    said.lines().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_kernel_counts_is_understood() {
        let c = client("pos:\t0\ndrm-driver:\ti915\ndrm-client-id:\t127\ndrm-pdev:\t0000:00:02.0\ndrm-resident-system0:\t2 MiB\ndrm-engine-render:\t500 ns\ndrm-engine-capacity-video:\t2\n").unwrap();
        assert_eq!((c.slot.as_str(), c.id.as_str(), c.memory), ("0000:00:02.0", "127", 2 << 20));
        assert_eq!(c.engines, [("render".to_string(), 500, None)]);
        let xe = client("drm-client-id: 3\ndrm-pdev: a\ndrm-cycles-rcs: 10\ndrm-total-cycles-rcs: 40\n").unwrap();
        assert_eq!(xe.engines, [("rcs".to_string(), 10, Some(40))]);
        assert_eq!(client("pos: 0\nflags: 02\n"), None);
    }
}
