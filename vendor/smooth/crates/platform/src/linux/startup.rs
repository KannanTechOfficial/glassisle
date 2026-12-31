#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Own,
    Everybody,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    /// What it starts, without quotes and arguments; may be empty.
    pub exe: String,
    pub command: String,
    pub on: bool,
    /// For everybody on this computer: only administrators can change it.
    pub everybody: bool,
    place: Place,
    /// Its name among the marks.
    mark: String,
}

/// What starts with the session.
pub fn list() -> Vec<Entry> {
    let own = crate::util::config_dir().join("autostart");
    let mut out: Vec<Entry> = vec![];
    for (dir, place) in [(own, Place::Own), ("/etc/xdg/autostart".into(), Place::Everybody)] {
        for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")) {
            let mark = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let get = |k: &str| crate::util::value(&text, "Desktop Entry", k).unwrap_or_default();
            // One of the user stands in for the one of the same name for everybody.
            if out.iter().any(|e| e.mark == mark) || get("NoDisplay") == "true" || get("Name").is_empty() {
                continue;
            }
            let on = get("Hidden") != "true" && get("X-GNOME-Autostart-enabled") != "false";
            out.push(Entry { name: get("Name"), exe: crate::apps::program(&get("Exec")), command: get("Exec"), on, everybody: place == Place::Everybody, place, mark });
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}
