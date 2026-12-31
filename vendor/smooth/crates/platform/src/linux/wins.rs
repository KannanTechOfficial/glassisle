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

/// Let KWin give a window a size, in the middle above the bar, or all the room there is. Its own way for that is a small script.
pub fn sized(uuid: &str, size: Option<(i32, i32)>) {
    let good = |c: char| c.is_ascii_hexdigit() || "-{}".contains(c);
    if !uuid.chars().all(good) {
        return;
    }
    let (w, h) = size.unwrap_or((0, 0));
    let id = uuid.trim_matches(['{', '}']);
    let script = format!(
        "for (const w of workspace.windowList()) {{ if (!String(w.internalId).includes('{id}')) continue; const a = workspace.clientArea(KWin.MaximizeArea, w); const full = {full}; if (full) {{ w.setMaximize(true, true); continue; }} w.setMaximize(false, false); const g = 12, W = Math.min({w}, a.width - 2 * g), H = Math.min({h}, a.height - 2 * g); w.frameGeometry = {{ x: Math.round(a.x + (a.width - W) / 2), y: Math.round(a.y + a.height - H - g), width: W, height: H }}; }}",
        full = size.is_none()
    );
    std::thread::spawn(move || {
        let run = || -> Option<()> {
            const TO: &str = "org.kde.KWin";
            const NAME: &str = "glassisle-size";
            let file = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("glassisle-size.js");
            std::fs::write(&file, script).ok()?;
            let c = zbus::blocking::Connection::session().ok()?;
            let n: i32 = c.call_method(Some(TO), "/Scripting", Some("org.kde.kwin.Scripting"), "loadScript", &(file.to_str()?, NAME)).ok()?.body().deserialize().ok()?;
            let ran = c.call_method(Some(TO), format!("/Scripting/Script{n}"), Some("org.kde.kwin.Script"), "run", &());
            std::thread::sleep(std::time::Duration::from_millis(500));
            let _ = c.call_method(Some(TO), "/Scripting", Some("org.kde.kwin.Scripting"), "unloadScript", &NAME);
            let _ = std::fs::remove_file(file);
            ran.ok().map(drop)
        };
        run();
    });
}
