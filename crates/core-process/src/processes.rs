// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Live process list, End task and priority.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessesToUpdate, System};

/// Processes Windows can't survive without; End task is refused for them.
const CRITICAL: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "memory compression",
    "secure system",
    // Linux: without these the session ends at once.
    "systemd",
    "init",
    "(sd-pam)",
    "kwin_wayland",
    "kwin_wayland_wr",
    "kwin_x11",
    "gnome-shell",
    "xorg",
    "startplasma-way",
    "ksmserver",
    "plasma_session",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-lau",
    "sddm",
    "sddm-helper",
    "gdm3",
    "systemd-logind",
    "systemd-journal",
    "systemd-udevd",
];

pub fn is_critical(name: &str, pid: u32) -> bool {
    let name = name.to_ascii_lowercase();
    // Linux cuts names after 15 letters, and the list has them that way.
    let short = name.get(..15).filter(|_| !cfg!(windows));
    pid <= 4 || CRITICAL.contains(&name.as_str()) || short.is_some_and(|s| CRITICAL.contains(&s))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
    /// Share of the whole CPU (0-100), like Task Manager.
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub disk_read_per_sec: u64,
    pub disk_write_per_sec: u64,
    /// Unix seconds.
    pub start_time: u64,
    /// Windows needs it; End task is refused.
    pub critical: bool,
}

/// Process priority classes offered in the UI (no Realtime: it can starve
/// the whole system).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

/// Keeps a `System` between samples so CPU and disk rates have a baseline.
pub struct ProcessMonitor {
    system: System,
    cpus: f32,
    last: Instant,
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let mut system = System::new().unwrap_or_else(|_| unreachable!("System::new never fails"));
        system.refresh_cpu_all();
        system.refresh_processes(ProcessesToUpdate::All, true);
        let cpus = system.cpus().len().max(1) as f32;
        Self {
            system,
            cpus,
            last: Instant::now(),
        }
    }

    /// Refreshes and returns every process.
    pub fn sample(&mut self) -> Vec<ProcessInfo> {
        self.system.refresh_processes(ProcessesToUpdate::All, true);
        let seconds = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        let mut list: Vec<ProcessInfo> = self
            .system
            .processes()
            .iter()
            // Linux lists the threads of a program as well.
            .filter(|(_, process)| process.thread_kind().is_none())
            .map(|(pid, process)| {
                let name = name_of(process);
                let disk = process.disk_usage();
                let pid = pid.as_u32();
                ProcessInfo {
                    pid,
                    parent_pid: process.parent().map(Pid::as_u32),
                    critical: is_critical(&name, pid),
                    name,
                    exe: process.exe().map(|path| path.display().to_string()),
                    cpu_percent: (process.cpu_usage() / self.cpus).clamp(0.0, 100.0),
                    memory_bytes: process.memory(),
                    disk_read_per_sec: (disk.read_bytes as f64 / seconds) as u64,
                    disk_write_per_sec: (disk.written_bytes as f64 / seconds) as u64,
                    start_time: process.start_time(),
                }
            })
            .collect();
        list.sort_by_key(|process| std::cmp::Reverse(process.memory_bytes));
        list
    }

    /// Ends a process. Refuses critical processes and this app itself.
    pub fn kill(&mut self, pid: u32) -> Result<String, String> {
        if pid == std::process::id() {
            return Err("That's this app. Close it from the title bar instead.".to_owned());
        }
        self.system
            .refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
        let process = self
            .system
            .process(Pid::from_u32(pid))
            .ok_or("The process has already exited.")?;
        let name = name_of(process);
        if is_critical(&name, pid) {
            return Err(format!(
                "{name} is a core {} process; ending it would crash or sign out the computer.",
                if cfg!(windows) { "Windows" } else { "Linux" }
            ));
        }
        if process.kill() {
            Ok(name)
        } else {
            Err(format!(
                "{} refused to end {name}. It may belong to another user or need administrator rights.",
                if cfg!(windows) {
                    "Windows"
                } else {
                    "The system"
                }
            ))
        }
    }
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Sets a process's priority class.
#[cfg(windows)]
fn set_priority(pid: u32, priority: Priority) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_SET_INFORMATION,
        SetPriorityClass,
    };
    let class = match priority {
        Priority::Idle => IDLE_PRIORITY_CLASS,
        Priority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
        Priority::Normal => NORMAL_PRIORITY_CLASS,
        Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        Priority::High => HIGH_PRIORITY_CLASS,
    };
    // SAFETY: the handle is checked and closed.
    unsafe {
        let handle = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if handle.is_null() {
            return Err("Couldn't open the process. It may need administrator rights.".to_owned());
        }
        let ok = SetPriorityClass(handle, class);
        CloseHandle(handle);
        if ok == 0 {
            return Err("Windows refused the priority change.".to_owned());
        }
    }
    Ok(())
}

/// The same for all processes of a program. Each is tried, whatever happens to
/// the others.
#[cfg(windows)]
pub fn set_priorities(pids: &[u32], priority: Priority) -> Result<(), String> {
    let results: Vec<_> = pids
        .iter()
        .map(|pid| set_priority(*pid, priority))
        .collect();
    results.into_iter().collect()
}

/// The nice value stands for the class. Everybody may lower a priority; to
/// raise one, Linux asks for the password of an administrator.
#[cfg(not(windows))]
pub fn set_priorities(pids: &[u32], priority: Priority) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let nice = match priority {
        Priority::Idle => "19",
        Priority::BelowNormal => "10",
        Priority::Normal => "0",
        Priority::AboveNormal => "-5",
        Priority::High => "-10",
    };
    // Each thread has a priority of its own. All in one go: the password is asked for once.
    let mut threads: Vec<String> = Vec::new();
    for pid in pids {
        let own = std::fs::read_dir(format!("/proc/{pid}/task"));
        let before = threads.len();
        threads.extend(
            own.into_iter()
                .flatten()
                .flatten()
                .filter_map(|thread| thread.file_name().into_string().ok()),
        );
        if threads.len() == before {
            threads.push(pid.to_string());
        }
    }
    let run = |command: &mut Command| {
        command
            .args(["-n", nice, "-p"])
            .args(&threads)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if run(&mut Command::new("renice")) || run(Command::new("pkexec").arg("renice")) {
        Ok(())
    } else {
        Err("The priority was not changed. Raising one needs administrator rights.".to_owned())
    }
}

/// Linux cuts names after 15 letters; the file of the program has all of it.
fn name_of(process: &sysinfo::Process) -> String {
    let name = process.name().to_string_lossy().to_string();
    if cfg!(windows) || name.len() < 15 {
        return name;
    }
    process
        .exe()
        .and_then(|exe| exe.file_name())
        .map(|file| file.to_string_lossy().to_string())
        .filter(|file| file.starts_with(&name))
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_processes_are_protected() {
        assert!(is_critical("csrss.exe", 600));
        assert!(is_critical("LSASS.EXE", 700));
        assert!(is_critical("anything", 4));
        assert!(!is_critical("chrome.exe", 1234));
    }

    #[cfg(not(windows))]
    #[test]
    fn long_names_are_protected_too() {
        for name in [
            "kwin_wayland_wrapper",
            "startplasma-wayland",
            "dbus-broker-launch",
            "systemd-journald",
        ] {
            assert!(is_critical(name, 900), "{name}");
        }
        assert!(!is_critical("kwin_wayland-is-not-this", 900));
    }

    #[test]
    fn sample_lists_this_test_process() {
        let mut monitor = ProcessMonitor::new();
        let list = monitor.sample();
        assert!(list.iter().any(|process| process.pid == std::process::id()));
        assert!(list.iter().all(|process| process.cpu_percent <= 100.0));
    }

    #[test]
    fn refuses_to_kill_itself_or_critical() {
        let mut monitor = ProcessMonitor::new();
        assert!(monitor.kill(std::process::id()).is_err());
        assert!(monitor.kill(4).is_err());
    }
}
