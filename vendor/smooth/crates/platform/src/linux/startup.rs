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

/// Whether it is for Plasma. Others are never started here, so there is nothing to switch.
fn here(only: &str, not: &str) -> bool {
    let has = |l: &str| l.split(';').any(|d| d == "KDE");
    (only.is_empty() || has(only)) && !has(not)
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
            if out.iter().any(|e| e.mark == mark) || get("NoDisplay") == "true" || get("Name").is_empty() || !here(&get("OnlyShowIn"), &get("NotShowIn")) {
                continue;
            }
            let on = get("Hidden") != "true" && get("X-GNOME-Autostart-enabled") != "false";
            out.push(Entry { name: crate::util::spoken(&text, "Desktop Entry", "Name").unwrap_or_default(), exe: crate::apps::program(&get("Exec")), command: get("Exec"), on, everybody: place == Place::Everybody, place, mark });
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// Switch it on or off. One for everybody gets a copy of the user that stands in for it, so nothing of the system is touched.
pub fn set(e: &Entry, on: bool) -> bool {
    let own = crate::util::config_dir().join("autostart").join(&e.mark);
    let from = if e.place == Place::Own { own.clone() } else { std::path::Path::new("/etc/xdg/autostart").join(&e.mark) };
    let Ok(text) = std::fs::read_to_string(from) else { return false };
    let _ = std::fs::create_dir_all(own.parent().unwrap_or(&own));
    smooth_core::store::write_atomic(&own, marked(&text, on).as_bytes()).is_ok()
}
fn marked(text: &str, on: bool) -> String {
    let mut inside = false;
    let mut out = String::new();
    for l in text.lines() {
        if inside && (l.starts_with("Hidden=") || l.starts_with("X-GNOME-Autostart-enabled=")) {
            continue;
        }
        out.push_str(l);
        out.push('\n');
        if l.starts_with('[') {
            inside = l.trim() == "[Desktop Entry]";
            if inside {
                out.push_str(if on { "Hidden=false\n" } else { "Hidden=true\n" });
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    #[test]
    fn only_the_mark_changes() {
        let t = "[Desktop Entry]\nName=A\nHidden=false\nExec=a\n[Desktop Action x]\nHidden=1\n";
        assert_eq!(super::marked(t, false), "[Desktop Entry]\nHidden=true\nName=A\nExec=a\n[Desktop Action x]\nHidden=1\n");
    }
}
