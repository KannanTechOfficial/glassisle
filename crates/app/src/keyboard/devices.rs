// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The thread that listens on Linux. Wayland tells no program the keys that are
//! meant for another one, so they are read where the kernel offers them, in
//! `/dev/input`. Only members of the group `input` may do that; the app takes
//! no rights of its own and says so if they are missing.
//!
//! As on Windows (`input.rs`): only while somebody looks, mice only while the
//! mouse is shown, at most 125 times a second, and a key that is not shown is
//! dropped the moment it is read (see `parse`).

use std::fs::File;
use std::io::{PipeWriter, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use super::parse::{
    CAPS_LOCK, Input, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, MOUSE_X1, MOUSE_X2, NUM_LOCK, PAUSE,
    Tracker, WHEEL_DOWN, WHEEL_UP,
};

/// Time to let input pile up before it is read.
const BATCH: Duration = Duration::from_millis(8);
/// How often new devices are looked for, and the lights of the lock keys.
const LOOK: Timespec = Timespec {
    tv_sec: 2,
    tv_nsec: 0,
};
const NONBLOCK: i32 = rustix::fs::OFlags::NONBLOCK.bits() as i32;
/// `struct input_event`: two numbers for the time, then type, code and value.
const EVENT: usize = 2 * size_of::<usize>() + 8;

/// One thing a device says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Key(u16, bool),
    Tick(u16),
}

/// The number of a key here for that of the kernel (`input-event-codes.h`). The
/// first 83 and F11 and F12 are the scan codes themselves.
fn code_of(kernel: u16) -> Option<u16> {
    Some(match kernel {
        1..=83 | 87 | 88 => kernel,
        96 => 0xE01C,
        97 => 0xE01D,
        98 => 0xE035,
        99 => 0xE037,
        100 => 0xE038,
        102 => 0xE047,
        103 => 0xE048,
        104 => 0xE049,
        105 => 0xE04B,
        106 => 0xE04D,
        107 => 0xE04F,
        108 => 0xE050,
        109 => 0xE051,
        110 => 0xE052,
        111 => 0xE053,
        119 => PAUSE,
        125 => 0xE05B,
        126 => 0xE05C,
        127 => 0xE05D,
        0x110 => MOUSE_LEFT,
        0x111 => MOUSE_RIGHT,
        0x112 => MOUSE_MIDDLE,
        // Side and back, extra and forward.
        0x113 | 0x116 => MOUSE_X1,
        0x114 | 0x115 => MOUSE_X2,
        _ => return None,
    })
}

fn read_event(event: &[u8]) -> Option<Said> {
    let rest = event.get(EVENT - 8..EVENT)?;
    let short = |at: usize| u16::from_ne_bytes([rest[at], rest[at + 1]]);
    let value = i32::from_ne_bytes(rest[4..8].try_into().ok()?);
    match (short(0), short(2)) {
        // 2 is a key that repeats.
        (1, key) if value != 2 => code_of(key).map(|code| Said::Key(code, value != 0)),
        (2, 8) if value != 0 => Some(Said::Tick(if value > 0 { WHEEL_UP } else { WHEEL_DOWN })),
        _ => None,
    }
}

/// The keyboards and mice in what `/proc/bus/input/devices` says.
fn devices_in(text: &str, keyboards: bool, mice: bool) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| line.strip_prefix("H: Handlers="))
        .filter(|names| {
            let mut names = names.split_whitespace();
            names.any(|n| keyboards && n == "kbd" || mice && n.starts_with("mouse"))
        })
        .filter_map(|names| names.split_whitespace().find(|n| n.starts_with("event")))
        .map(|name| PathBuf::from("/dev/input").join(name))
        .collect()
}

fn devices(keyboards: bool, mice: bool) -> Vec<PathBuf> {
    let text = std::fs::read_to_string("/proc/bus/input/devices").unwrap_or_default();
    devices_in(&text, keyboards, mice)
}

fn open(path: &PathBuf) -> std::io::Result<File> {
    File::options().read(true).custom_flags(NONBLOCK).open(path)
}

/// Why the keys cannot be shown, if they cannot.
pub fn refused() -> Option<String> {
    let all = devices(true, false);
    if all.is_empty() || all.iter().any(|path| open(path).is_ok()) {
        return None;
    }
    Some(
        "Your account may not read the keyboard. Run \u{201c}sudo usermod -aG input $USER\u{201d} and sign in again. Every program you start can read the keys then."
            .to_owned(),
    )
}

/// Whether the light of a lock key is on.
fn light(code: u16) -> bool {
    let end = match code {
        CAPS_LOCK => "::capslock",
        NUM_LOCK => "::numlock",
        _ => "::scrolllock",
    };
    std::fs::read_dir("/sys/class/leds")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(end))
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("brightness")).ok())
        .any(|said| said.trim() != "0")
}

/// A running listener; dropping it stops the thread.
pub struct Listener {
    stop: Option<PipeWriter>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// Listens for the `shown` keys and buttons and calls `send` when one of
    /// them changes.
    pub fn start(shown: Vec<u16>, send: impl Fn(Input) + Send + 'static) -> Option<Self> {
        let mice = shown.iter().any(|code| *code >= MOUSE_LEFT);
        let keyboards = shown.iter().any(|code| *code < MOUSE_LEFT);
        Self::on(shown, move || devices(keyboards, mice), send)
    }

    fn on(
        shown: Vec<u16>,
        list: impl Fn() -> Vec<PathBuf> + Send + 'static,
        send: impl Fn(Input) + Send + 'static,
    ) -> Option<Self> {
        let (until, stop) = std::io::pipe().ok()?;
        let thread = std::thread::Builder::new()
            .name("keyboard-overlay".to_owned())
            .spawn(move || listen(&mut Tracker::new(shown), &until, &list, &send))
            .ok()?;
        Some(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // The other end hears that this one is gone.
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn listen(
    tracker: &mut Tracker,
    until: &std::io::PipeReader,
    list: &dyn Fn() -> Vec<PathBuf>,
    send: &dyn Fn(Input),
) {
    let mut open_now: Vec<(PathBuf, File)> = Vec::new();
    let mut buffer = vec![0u8; 64 * EVENT];
    loop {
        // What was plugged in since.
        for path in list() {
            if !open_now.iter().any(|(known, _)| *known == path)
                && let Ok(file) = open(&path)
            {
                open_now.push((path, file));
            }
        }
        let locks: Vec<u16> = tracker.locks().collect();
        for code in locks {
            tracker.read_lock(code, light(code));
        }
        if let Some(input) = tracker.take() {
            send(input);
        }
        // Until nothing happens for a while.
        loop {
            let mut waits: Vec<PollFd> = std::iter::once(PollFd::new(until, PollFlags::IN))
                .chain(
                    open_now
                        .iter()
                        .map(|(_, file)| PollFd::new(file, PollFlags::IN)),
                )
                .collect();
            match poll(&mut waits, Some(&LOOK)) {
                Ok(0) => break,
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => return,
                Ok(_) => {}
            }
            if !waits[0].revents().is_empty() {
                return;
            }
            drop(waits);
            std::thread::sleep(BATCH);
            let before = open_now.len();
            open_now.retain_mut(|(_, file)| drain(file, &mut buffer, tracker));
            if open_now.len() != before {
                // Nothing of it will ever be let go.
                tracker.release_lost(|_| false);
            }
            if let Some(input) = tracker.take() {
                send(input);
            }
            if open_now.len() != before {
                break;
            }
        }
    }
}

/// Reads all there is. Whether the device is still there.
fn drain(file: &mut File, buffer: &mut [u8], tracker: &mut Tracker) -> bool {
    loop {
        match file.read(buffer) {
            Ok(0) => return false,
            Ok(read) => {
                for said in buffer[..read].chunks_exact(EVENT).filter_map(read_event) {
                    match said {
                        Said::Key(code, down) => tracker.press(code, down),
                        Said::Tick(code) => tracker.tick(code),
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return true,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::mpsc::channel;

    use super::super::parse::KEYS;
    use super::*;

    fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut all = vec![0u8; EVENT - 8];
        all.extend(kind.to_ne_bytes());
        all.extend(code.to_ne_bytes());
        all.extend(value.to_ne_bytes());
        all
    }

    #[test]
    fn every_key_that_can_be_shown_has_a_number_of_the_kernel() {
        let known: Vec<u16> = (0..0x120).filter_map(code_of).collect();
        let missing: Vec<&u16> = KEYS.iter().filter(|key| !known.contains(key)).collect();
        assert!(missing.is_empty(), "{missing:x?}");
        assert_eq!(read_event(&event(1, 17, 1)), Some(Said::Key(0x11, true)));
        assert_eq!(read_event(&event(1, 17, 2)), None);
        assert_eq!(read_event(&event(2, 8, -1)), Some(Said::Tick(WHEEL_DOWN)));
        assert_eq!(read_event(&event(2, 0, 5)), None);
    }

    #[test]
    fn keyboards_and_mice_are_told_apart() {
        let text = "N: Name=\"A\"\nH: Handlers=sysrq kbd event3 leds \n\nH: Handlers=mouse0 event5 \n\nH: Handlers=event7 \n";
        let names = |k, m| -> Vec<String> {
            let all = devices_in(text, k, m);
            all.iter().map(|p| p.display().to_string()).collect()
        };
        assert_eq!(names(true, false), ["/dev/input/event3"]);
        assert_eq!(names(false, true), ["/dev/input/event5"]);
    }

    #[test]
    fn a_device_is_heard_and_a_key_that_is_not_shown_is_not() {
        let name = format!("glassisle-event-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&path);
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        let mut device = File::options().read(true).write(true).open(&path).unwrap();
        let (to, from) = channel();
        let listed = path.clone();
        let listener = Listener::on(
            vec![0x11, MOUSE_LEFT],
            move || vec![listed.clone()],
            move |input| drop(to.send(input)),
        );
        let next = || from.recv_timeout(Duration::from_secs(5));
        device
            .write_all(&[event(1, 18, 1), event(1, 17, 1)].concat())
            .unwrap();
        assert_eq!(next().unwrap().down, [0x11]);
        device.write_all(&event(1, 17, 0)).unwrap();
        assert!(next().unwrap().down.is_empty());
        drop(listener);
        std::fs::remove_file(path).unwrap();
        assert!(from.recv_timeout(Duration::from_secs(1)).is_err());
    }
}
