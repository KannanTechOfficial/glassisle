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

/// Without these the session ends at once.
const NEEDED: [&str; 15] = [
    "systemd", "init", "(sd-pam)", "kwin_wayland", "kwin_wayland_wrapper", "kwin_x11", "startplasma-wayland", "ksmserver", "plasma_session", "dbus-daemon", "dbus-broker", "dbus-broker-launch", "sddm", "sddm-helper",
    // What the tests of the task manager call such a one.
    "csrss.exe",
];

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

/// The numbers of the kernel for one process.
#[derive(Debug, PartialEq, Default)]
pub(crate) struct Raw {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub state: char,
    /// Processor time so far, and when it was started, in the unit the kernel counts in.
    pub used: u64,
    pub started: u64,
    pub nice: i32,
    pub threads: u32,
    /// What it has in memory for itself alone.
    pub memory: u64,
}
fn raw(stat: &str, statm: &str) -> Option<Raw> {
    let (head, rest) = stat.rsplit_once(')')?;
    let (pid, name) = head.split_once(" (")?;
    let f: Vec<&str> = rest.split_whitespace().collect();
    let n = |k: usize| f.get(k)?.parse::<u64>().ok();
    let pages: Vec<u64> = statm.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let own = pages.get(1).copied().unwrap_or(0).saturating_sub(pages.get(2).copied().unwrap_or(0));
    Some(Raw { pid: pid.trim().parse().ok()?, parent: n(1)? as u32, name: name.into(), state: f.first()?.chars().next()?, used: n(11)? + n(12)?, started: n(19)?, nice: f.get(16)?.parse().ok()?, threads: n(17)? as u32, memory: own * rustix::param::page_size() as u64 })
}
fn one(pid: u32) -> Option<Raw> {
    raw(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?, &std::fs::read_to_string(format!("/proc/{pid}/statm")).unwrap_or_default())
}
pub(crate) fn all() -> Vec<Raw> {
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    pids.filter_map(one).collect()
}
/// Its program; empty when the system does not say.
pub(crate) fn path(pid: u32) -> String {
    let p = std::fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    // It was updated while it ran.
    p.trim_end_matches(" (deleted)").to_string()
}
/// Whether it starts programs that have nothing to do with it.
pub(crate) fn launcher(pid: u32) -> bool {
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    pid < 3 || pid == std::process::id() || ["systemd", "plasmashell", "krunner", "kwin_wayland", "dbus-daemon", "startplasma-way", "plasma_session"].contains(&name.trim())
}

/// Processes, with what they did since the last look.
#[derive(Default)]
pub struct List {
    before: std::collections::HashMap<(u32, u64), (u64, u64, Arc<Fixed>)>,
    whole: u64,
    at: Option<std::time::Instant>,
    names: std::collections::HashMap<u32, String>,
}
impl List {
    pub fn look(&mut self) -> Vec<Proc> {
        use std::os::unix::fs::MetadataExt;
        let whole = crate::stats::jiffies();
        let past = whole.saturating_sub(self.whole).max(1);
        let secs = self.at.map(|a| a.elapsed().as_secs_f64().max(0.05));
        if self.names.is_empty() {
            let all = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
            self.names = all.lines().filter_map(|l| Some((l.split(':').nth(2)?.parse().ok()?, l.split(':').next()?.to_string()))).collect();
        }
        let mut before = std::collections::HashMap::new();
        let mut out = vec![];
        for r in all() {
            // Threads of the kernel are not anybody's programs.
            if r.parent == 2 || r.pid == 2 {
                continue;
            }
            let dir = format!("/proc/{}", r.pid);
            let Ok(uid) = std::fs::metadata(&dir).map(|m| m.uid()) else { continue };
            // Only those of the user say so.
            let io = std::fs::read_to_string(format!("{dir}/io")).unwrap_or_default();
            let bytes: u64 = io.lines().filter_map(|l| l.strip_prefix("read_bytes: ").or(l.strip_prefix("write_bytes: "))?.parse::<u64>().ok()).sum();
            let old = self.before.remove(&(r.pid, r.started));
            let fixed = old.as_ref().map(|o| o.2.clone()).unwrap_or_else(|| {
                let exe = path(r.pid);
                Arc::new(Fixed { exe, user: self.names.get(&uid).cloned().unwrap_or_else(|| uid.to_string()), description: String::new(), arch: std::env::consts::ARCH })
            });
            let cpu = old.as_ref().filter(|_| secs.is_some()).map_or(0.0, |o| r.used.saturating_sub(o.0) as f32 / past as f32);
            let disk = old.as_ref().zip(secs).map_or(0.0, |(o, s)| bytes.saturating_sub(o.1) as f64 / s);
            // The kernel keeps only fifteen letters of a name.
            let file = fixed.exe.rsplit('/').next().filter(|f| r.name.len() >= 15 && f.starts_with(&r.name)).unwrap_or(&r.name).to_string();
            before.insert((r.pid, r.started), (r.used, bytes, fixed.clone()));
            out.push(Proc { pid: r.pid, parent: r.parent, created: r.started as i64, file, session: uid, threads: r.threads, cpu, memory: r.memory, disk, gpu: 0.0, suspended: matches!(r.state, 'T' | 't'), efficient: r.nice >= 10 || idle(r.pid), fixed });
        }
        (self.before, self.whole, self.at) = (before, whole, Some(std::time::Instant::now()));
        out
    }
}
/// It runs only while nobody else wants to.
fn idle(pid: u32) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // The policy is the 41st, and 5 is the one for that.
    stat.rsplit_once(')').and_then(|r| r.1.split_whitespace().nth(38)) == Some("5")
}
fn is_there(which: (u32, i64)) -> bool {
    one(which.0).is_some_and(|r| r.started as i64 == which.1)
}

/// The one with this number now.
pub fn which(pid: u32) -> Option<(u32, i64)> {
    one(pid).map(|r| (r.pid, r.started as i64))
}
/// The file name of its program.
pub fn file_of(pid: u32) -> String {
    path(pid).rsplit('/').next().unwrap_or_default().to_string()
}

/// End a process. It may save what it has; if it is still there after a while it is made to. `false` if that is not allowed.
pub fn end(which: (u32, i64)) -> bool {
    end_all(vec![which])
}
pub fn end_all(which: Vec<(u32, i64)>) -> bool {
    use rustix::process::{pidfd_open, pidfd_send_signal, Pid, PidfdFlags, Signal};
    let own = std::process::id();
    let mut held = vec![];
    let mut good = true;
    for w in which.into_iter().filter(|w| w.0 > 1 && w.0 != own) {
        // Held on to first, then looked at: a number may belong to somebody else by now.
        let Some(h) = Pid::from_raw(w.0 as i32).and_then(|p| pidfd_open(p, PidfdFlags::empty()).ok()) else { continue };
        if !is_there(w) {
            continue;
        }
        match pidfd_send_signal(&h, Signal::TERM) {
            Ok(()) => held.push(h),
            Err(e) => good &= e == rustix::io::Errno::SRCH,
        }
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for h in held {
            let _ = pidfd_send_signal(h, Signal::KILL);
        }
    });
    good
}

/// Do something with all threads of a process; if the user may not, the system asks for a password.
fn change(which: (u32, i64), program: &'static str, args: Vec<String>) -> bool {
    if !is_there(which) {
        return false;
    }
    std::thread::spawn(move || {
        let all: Vec<&str> = args.iter().map(String::as_str).collect();
        if !super::run::tell(program, &all) {
            super::run::tell("pkexec", &[&[program], all.as_slice()].concat());
        }
    });
    true
}
fn threads(pid: u32) -> Vec<String> {
    std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}
/// Give it only what nobody else wants, or as much as others again.
pub fn set_efficient(which: (u32, i64), on: bool) -> bool {
    change(which, "chrt", vec!["-a".into(), if on { "-i" } else { "-o" }.into(), "-p".into(), "0".into(), which.0.to_string()])
}
pub fn set_priority(which: (u32, i64), class: u32) -> bool {
    const NICE: [i32; 6] = [-20, -10, -5, 0, 5, 19];
    let Some(n) = PRIORITIES.iter().position(|p| *p == class) else { return false };
    let mut args = vec!["-n".to_string(), NICE[n].to_string(), "-p".into()];
    // Each thread has its own.
    args.extend(threads(which.0));
    change(which, "renice", args)
}
pub fn set_affinity(which: (u32, i64), mask: usize) -> bool {
    mask != 0 && change(which, "taskset", vec!["-a".into(), "-p".into(), format!("{mask:x}"), which.0.to_string()])
}
/// The window with everything about a file.
pub fn properties(path: &str) -> bool {
    let uri = format!("file://{}", crate::files::encoded(path));
    super::run::tell("busctl", &["--user", "call", "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItemProperties", "ass", "1", &uri, ""])
}
pub fn users() -> Vec<User> {
    let said = super::run::ask("loginctl", &["list-sessions", "--json=short"]).unwrap_or_default();
    let all: Vec<serde_json::Value> = serde_json::from_str(&said).unwrap_or_default();
    let own = rustix::process::getuid().as_raw();
    let mut out: Vec<User> = vec![];
    for s in all.iter().filter(|s| s["class"] == "user") {
        let Some(uid) = s["uid"].as_u64().map(|u| u as u32).filter(|u| !out.iter().any(|o| o.session == *u)) else { continue };
        out.push(User { session: uid, name: s["user"].as_str().unwrap_or_default().into(), active: !s["seat"].is_null(), own: uid == own });
    }
    out
}
/// What Windows calls that: programs go on, and somebody has to sign in again.
pub fn disconnect(session: u32) -> bool {
    session == rustix::process::getuid().as_raw() && super::run::tell("loginctl", &["lock-session"])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_may_contain_anything() {
        let r = raw("42 (a) b (c) S 7 42 42 0 -1 4194560 1 2 3 4 50 25 0 0 20 5 9 0 1234 1 2", "100 30 10 1 0 5 0").unwrap();
        assert_eq!((r.pid, r.parent, r.name.as_str(), r.state), (42, 7, "a) b (c", 'S'));
        assert_eq!((r.used, r.nice, r.threads, r.started), (75, 5, 9, 1234));
        assert_eq!(r.memory, 20 * rustix::param::page_size() as u64);
    }
    #[test]
    fn this_one_is_there() {
        let mut l = List::default();
        l.look();
        let own = l.look().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(own.memory > 0 && !own.exe().is_empty() && is_there((own.pid, own.created)));
        assert!(!is_there((own.pid, own.created + 1)));
    }
}
