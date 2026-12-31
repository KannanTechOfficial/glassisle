// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The state of a voice chat call, for the dot among the keys.
//!
//! The widgets program knows it (a separate program; only window messages
//! pass between them). While the dot is wanted there is a message-only window
//! of class `UtilityVoiceView` here. The app posts `UtilityVoiceAsk` to the
//! widgets' host window, and they post `UtilityVoiceState` back, at once and
//! on every change. The number is untrusted: range-checked, and used for the
//! drawing only. Nothing is polled.

use serde::Serialize;

/// 0 no call, 1 open and silent, 2 talking, 3 muted, 4 deafened.
pub fn state_of(number: usize) -> Option<u8> {
    u8::try_from(number).ok().filter(|state| *state <= 4)
}

/// What the windows are told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Voice {
    pub state: u8,
    /// The widgets run; without them there is no state.
    pub widgets: bool,
}

#[cfg(any(windows, target_os = "linux"))]
pub use imp::{Listener, widgets_running};

/// On Linux the widgets keep a small file while they run: the number of the
/// call and that of their process.
#[cfg(target_os = "linux")]
mod imp {
    use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
    use std::time::Duration;

    const LOOK: Duration = Duration::from_millis(250);

    fn read(said: &str, runs: impl Fn(u32) -> bool) -> Option<u8> {
        let (state, process) = said.trim().split_once(' ')?;
        let process = process.parse().ok()?;
        super::state_of(state.parse().ok()?).filter(|_| runs(process))
    }

    fn state() -> Option<u8> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR")?;
        let file = std::path::Path::new(&folder).join("glassisle-voice");
        let runs = |process| std::path::Path::new(&format!("/proc/{process}")).exists();
        read(&std::fs::read_to_string(file).ok()?, runs)
    }

    pub fn widgets_running() -> bool {
        state().is_some()
    }

    /// Looks while it is there; dropping it ends that.
    pub struct Listener {
        _until: Sender<()>,
    }

    impl Listener {
        pub fn start(send: impl Fn(u8) + Send + 'static) -> Option<Self> {
            let (until, ended) = channel::<()>();
            std::thread::Builder::new()
                .name("keyboard-voice".to_owned())
                .spawn(move || {
                    let mut last = 0;
                    loop {
                        let now = state().unwrap_or(0);
                        if now != last {
                            last = now;
                            send(now);
                        }
                        if ended.recv_timeout(LOOK) != Err(RecvTimeoutError::Timeout) {
                            return;
                        }
                    }
                })
                .ok()?;
            Some(Self { _until: until })
        }
    }

    #[cfg(test)]
    #[test]
    fn only_a_call_of_widgets_that_run_counts() {
        assert_eq!(read("3 77\n", |p| p == 77), Some(3));
        assert_eq!(read("3 77", |_| false), None);
        assert_eq!(read("9 77", |_| true), None);
        assert_eq!(read("", |_| true), None);
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
    use windows::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, PROCESS_SYNCHRONIZE};
    use windows::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, FindWindowExW, GWLP_USERDATA, GetWindowLongPtrW,
        GetWindowThreadProcessId, HWND_MESSAGE, IsWindow, MSG, MSGFLT_ALLOW, MWMO_INPUTAVAILABLE,
        MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostMessageW,
        PostThreadMessageW, QS_ALLINPUT, RegisterClassW, RegisterWindowMessageW, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_APP, WNDCLASSW,
    };
    use windows::core::{PCWSTR, w};

    const STOP: u32 = WM_APP + 1;
    /// How often a host that cannot be waited on is looked for, while the dot
    /// shows something.
    const LOOK_MS: u32 = 2_000;

    /// The widgets' host window: the real one, not a trial's (user data 1).
    fn host() -> Option<HWND> {
        let mut after = None;
        loop {
            // Safe: walks the top-level windows of one class.
            let window =
                unsafe { FindWindowExW(None, after, w!("SmoothShellHost"), PCWSTR::null()) }
                    .ok()?;
            // Safe: reads a number stored with a window.
            if unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } == 0 {
                return Some(window);
            }
            after = Some(window);
        }
    }

    pub fn widgets_running() -> bool {
        host().is_some()
    }

    /// Tells the widgets that the view came or went.
    fn ask(message: u32) {
        if let Some(host) = host() {
            // Safe: posts a plain message. Refused is as good as not there.
            let _ = unsafe { PostMessageW(Some(host), message, WPARAM(0), LPARAM(0)) };
        }
    }

    /// The widgets that sent the state, to clear the dot if they crash.
    struct Sender {
        window: HWND,
        /// Signalled when their program ends; none if it may not be opened.
        process: Option<HANDLE>,
    }

    impl Sender {
        fn of(window: HWND) -> Self {
            let mut id = 0;
            // Safe: `id` lives during the call.
            unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
            // Safe: a handle that can only be waited on, closed on drop.
            let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.ok();
            Self { window, process }
        }
    }

    impl Drop for Sender {
        fn drop(&mut self) {
            if let Some(process) = self.process {
                // Safe: our own handle, closed once.
                let _ = unsafe { CloseHandle(process) };
            }
        }
    }

    /// The view; dropping it destroys the window and says so to the widgets.
    pub struct Listener {
        thread_id: u32,
        thread: Option<JoinHandle<()>>,
    }

    impl Listener {
        /// Calls `said` with each state the widgets report.
        pub fn start(said: impl Fn(u8) + Send + 'static) -> Option<Self> {
            let (ready, started) = mpsc::channel();
            let thread = std::thread::Builder::new()
                .name("keyboard-voice".to_owned())
                .spawn(move || run(&said, &ready))
                .ok()?;
            match started.recv() {
                Ok(thread_id) => Some(Self {
                    thread_id,
                    thread: Some(thread),
                }),
                Err(_) => {
                    let _ = thread.join();
                    None
                }
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // Safe: posts a plain message to our own thread.
            let posted =
                unsafe { PostThreadMessageW(self.thread_id, STOP, WPARAM(0), LPARAM(0)) }.is_ok();
            if posted && let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    unsafe extern "system" fn view(
        window: HWND,
        message: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> windows::Win32::Foundation::LRESULT {
        // Safe: the arguments Windows passed in.
        unsafe { DefWindowProcW(window, message, w, l) }
    }

    fn run(said: &dyn Fn(u8), ready: &mpsc::Sender<u32>) {
        let class = w!("UtilityVoiceView");
        // Safe: names and procedure live as long as the program; registering
        // the class a second time fails and changes nothing.
        let (state_message, ask_message) = unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(view),
                lpszClassName: class,
                ..Default::default()
            });
            (
                RegisterWindowMessageW(w!("UtilityVoiceState")),
                RegisterWindowMessageW(w!("UtilityVoiceAsk")),
            )
        };
        // Safe: a message-only window, used and destroyed on this thread.
        let Ok(window) = (unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }) else {
            return;
        };
        let mut message = MSG::default();
        // Safe: lets this one message through from a program that does not
        // run as administrator, then makes the queue exist.
        unsafe {
            let _ = ChangeWindowMessageFilterEx(window, state_message, MSGFLT_ALLOW, None);
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
        }
        ask(ask_message);

        let mut state = 0;
        let mut sender: Option<Sender> = None;
        'wait: loop {
            let process: Vec<HANDLE> = sender.iter().filter_map(|s| s.process).collect();
            let timeout = match &sender {
                Some(s) if s.process.is_none() => LOOK_MS,
                _ => u32::MAX,
            };
            // Safe: waits on this thread's queue and a handle it owns.
            let woke = unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(&process),
                    timeout,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            // The widgets ended without saying so.
            let ended = !process.is_empty() && woke == WAIT_OBJECT_0;
            let gone = sender.as_ref().is_some_and(|s| {
                // Safe: asks whether a handle still names a window.
                ended || (s.process.is_none() && !unsafe { IsWindow(Some(s.window)) }.as_bool())
            });
            if gone {
                sender = None;
                state = 0;
                said(0);
            }
            // Safe: the message loop of this thread.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == STOP {
                    break 'wait;
                }
                if message.hwnd != window || message.message != state_message {
                    // Safe: the message just retrieved.
                    unsafe { DispatchMessageW(&message) };
                    continue;
                }
                let Some(new) = super::state_of(message.wParam.0) else {
                    continue;
                };
                // Only believed while there are widgets to have sent it.
                let Some(from) = host() else {
                    continue;
                };
                // Remembered only while the dot shows something.
                sender = (new != 0).then(|| Sender::of(from));
                if new != state {
                    state = new;
                    said(new);
                }
            }
        }
        // Safe: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(window) };
        // The widgets find no view now and stop sending.
        ask(ask_message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_five_states_are_taken() {
        for number in 0..=4 {
            assert_eq!(state_of(number), Some(number as u8));
        }
        for number in [5, 255, 256, 258, usize::MAX] {
            assert_eq!(state_of(number), None, "{number}");
        }
    }

    /// Creates the real window. With the widgets running it asks them.
    #[test]
    #[cfg(windows)]
    #[ignore = "talks to the widgets on a desktop session"]
    fn the_view_comes_and_goes() {
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, HWND_MESSAGE};
        use windows::core::{PCWSTR, w};
        let find = || {
            // Safe: looks for a message-only window by class.
            unsafe {
                FindWindowExW(
                    Some(HWND_MESSAGE),
                    None,
                    w!("UtilityVoiceView"),
                    PCWSTR::null(),
                )
            }
        };
        let listener = Listener::start(|_| {}).expect("listening");
        assert!(find().is_ok());
        drop(listener);
        assert!(find().is_err());
    }
}
