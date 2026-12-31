use smooth_core::Rect;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    /// The app's own id if it has one.
    pub aumid: String,
    pub exe: String,
    pub pid: u32,
    pub minimized: bool,
    pub monitor: isize,
}

/// Utility: where a window is on the desktop, or will be when it is back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// What one sees of it, and all of it with the invisible edges that are there to be grabbed.
    pub seen: Rect,
    pub whole: Rect,
    pub maximised: bool,
    pub minimised: bool,
    /// The size of a unit on its screen, 1 being 96 dots per inch.
    pub scale: f32,
}

/// Where a window ends up when it is dropped somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub monitor: isize,
    /// What will be seen of it, on the desktop.
    pub seen: Rect,
    /// Its real place, which includes the invisible edges that are there to be grabbed.
    place: Rect,
    maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Something appeared, disappeared, moved between desktops, was dropped somewhere or minimised.
    List,
    /// Another process took the foreground.
    Foreground,
    /// The window in front moved or changed size; only with `FOLLOW`.
    Moved,
    /// A taskbar window of Explorer was shown.
    Taskbar,
    /// A window like the one Windows shows the volume in; which one.
    Bubble(isize),
}

/// The process of the desktop itself.
pub fn is_shell(pid: u32) -> bool {
    pid == 0 || std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|n| n.trim() == "plasmashell")
}
