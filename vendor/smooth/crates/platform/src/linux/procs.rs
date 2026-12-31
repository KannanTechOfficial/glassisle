use std::sync::Arc;

/// What stays the same.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fixed {
    /// Empty when Windows does not say.
    pub exe: String,
    pub user: String,
    pub description: String,
    pub arch: &'static str,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    /// With the number it says which one is meant: numbers are used again.
    pub created: i64,
    /// `explorer.exe`
    pub file: String,
    pub session: u32,
    pub threads: u32,
    /// 0–1 of the whole processor.
    pub cpu: f32,
    pub memory: u64,
    /// Bytes per second, read and written.
    pub disk: f64,
    /// Utility: 0–1 of a graphics card. Whoever makes the list fills it in.
    pub gpu: f32,
    pub suspended: bool,
    /// Windows gives it as little as possible.
    pub efficient: bool,
    pub fixed: Arc<Fixed>,
}

impl Proc {
    pub fn exe(&self) -> &str {
        &self.fixed.exe
    }
}

/// Some processes and all that they and those have started, themselves last. What is `spared` stays, with all it has started.
pub fn tree(all: &[Proc], pids: &[u32], spared: impl Fn(&Proc) -> bool) -> Vec<(u32, i64)> {
    let mut out: Vec<&Proc> = all.iter().filter(|p| pids.contains(&p.pid) && !spared(p)).collect();
    let mut k = 0;
    while let Some(p) = out.get(k).copied() {
        // A number may belong to a younger process than the one that started this.
        let more: Vec<&Proc> = all.iter().filter(|c| c.parent == p.pid && c.created >= p.created && !out.iter().any(|o| o.pid == c.pid) && !spared(c)).collect();
        out.extend(more);
        k += 1;
        if k > 5000 {
            break;
        }
    }
    out.into_iter().rev().map(|p| (p.pid, p.created)).collect()
}

/// Without these Windows stops at once, or signs everybody out.
const NEEDED: [&str; 9] = ["system", "registry", "secure system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe"];

pub fn needed(file: &str) -> bool {
    NEEDED.iter().any(|n| file.eq_ignore_ascii_case(n))
}

/// From the highest to the lowest, by the numbers they have on Windows.
pub const PRIORITIES: [u32; 6] = [0x100, 0x80, 0x8000, 0x20, 0x4000, 0x40];

/// Who is signed in.
#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub session: u32,
    pub name: String,
    pub active: bool,
    /// The one this program runs for.
    pub own: bool,
}

/// Which of `PRIORITIES` a process has.
pub fn priority(which: (u32, i64)) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", which.0)).ok()?;
    // The name may contain anything, so count from its end.
    let nice: i32 = stat.rsplit_once(')')?.1.split_whitespace().nth(16)?.parse().ok()?;
    Some(
        PRIORITIES[match nice {
            ..=-15 => 0,
            -14..=-8 => 1,
            -7..=-1 => 2,
            0 => 3,
            1..=10 => 4,
            _ => 5,
        }],
    )
}
/// The processors it may use and those there are, a bit for each.
pub fn affinity(which: (u32, i64)) -> Option<(usize, usize)> {
    let mask = |path: String| -> Option<usize> {
        let all = std::fs::read_to_string(path).ok()?;
        let list = all.lines().find_map(|l| l.strip_prefix("Cpus_allowed_list:")).unwrap_or(all.as_str()).trim().to_string();
        let mut m = 0;
        for part in list.split(',') {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            (a.parse::<usize>().ok()?..=b.parse().ok()?).filter(|n| *n < usize::BITS as usize).for_each(|n| m |= 1 << n);
        }
        Some(m)
    };
    Some((mask(format!("/proc/{}/status", which.0))?, mask("/sys/devices/system/cpu/online".into())?))
}

/// Ask programs to end, and make those end that have not after a while.
pub fn end(pids: Vec<u32>) {
    use rustix::process::{kill_process, pidfd_open, pidfd_send_signal, Pid, PidfdFlags, Signal};
    std::thread::spawn(move || {
        let own = std::process::id();
        let all: Vec<Pid> = pids.into_iter().filter(|p| *p > 1 && *p != own).filter_map(|p| Pid::from_raw(p as i32)).collect();
        // Held on to, since a number may belong to somebody else by then.
        let held: Vec<_> = all.iter().filter_map(|p| pidfd_open(*p, PidfdFlags::empty()).ok()).collect();
        for p in all {
            let _ = kill_process(p, Signal::TERM);
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
        for h in held {
            let _ = pidfd_send_signal(h, Signal::KILL);
        }
    });
}
