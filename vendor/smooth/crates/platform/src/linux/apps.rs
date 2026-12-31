use crate::image::Pixels;
use smooth_core::removal::Remove;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The name Windows knows it by, valid under `shell:AppsFolder`; a `steam:` link for games.
    pub id: String,
    pub name: String,
    /// The program behind the shortcut, if there is one.
    pub target: String,
    /// That program starts other apps too, and only the arguments of the shortcut say which.
    pub shared: bool,
    /// The folder of a package or a game.
    pub place: String,
    /// The folder it is in, in the Start menu of Windows. Only found out when asked for.
    pub folder: String,
    pub remove: Remove,
}

/// The folders with what Plasma lists under its applications, the most important first.
fn data_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let more = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut out = vec![own, home.join(".local/share/flatpak/exports/share")];
    out.extend(more.split(':').map(PathBuf::from));
    out.extend(["/var/lib/flatpak/exports/share", "/var/lib/snapd/desktop"].map(PathBuf::from));
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.clone()));
    out
}

/// What is said about an application in its file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Its file without `.desktop`.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub exec: String,
    pub path: PathBuf,
    /// What its windows call themselves, if that is not the name of the file.
    pub class: String,
    pub hidden: bool,
}

fn entry(id: String, path: PathBuf) -> Option<Entry> {
    let text = std::fs::read_to_string(&path).ok()?;
    let get = |k: &str| crate::util::value(&text, "Desktop Entry", k).unwrap_or_default();
    if get("Type") != "Application" || get("Hidden") == "true" {
        return None;
    }
    let has = |list: String| list.split(';').any(|d| d == "KDE");
    let (only, not) = (get("OnlyShowIn"), get("NotShowIn"));
    let hidden = get("NoDisplay") == "true" || !only.is_empty() && !has(only) || has(not);
    Some(Entry { id, name: get("Name"), icon: get("Icon"), exec: get("Exec"), path, class: get("StartupWMClass"), hidden })
}

/// Every application there is a file for, also those that do not want to be listed: their windows need a name and an icon too.
pub fn entries() -> Vec<Entry> {
    let mut out: BTreeMap<String, Option<Entry>> = BTreeMap::new();
    for root in data_dirs().iter().map(|d| d.join("applications")) {
        let mut left = vec![root.clone()];
        while let Some(dir) = left.pop() {
            for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
                if p.is_dir() {
                    left.push(p);
                } else if p.extension().is_some_and(|e| e == "desktop") {
                    // Folders are part of the name, with a line instead of the slash.
                    let id = p.strip_prefix(&root).map(|r| r.with_extension("").to_string_lossy().replace('/', "-")).unwrap_or_default();
                    out.entry(id.clone()).or_insert_with(|| entry(id, p));
                }
            }
        }
    }
    out.into_values().flatten().collect()
}

/// The program an `Exec` line starts.
pub fn program(exec: &str) -> String {
    let mut words = exec.split_whitespace().map(|w| w.trim_matches('"')).skip_while(|w| *w == "env" || w.contains('='));
    words.next().unwrap_or_default().to_string()
}

/// The applications to choose from, by name.
pub fn list() -> Vec<App> {
    let mut all: Vec<App> = entries().into_iter().filter(|e| !e.hidden && !e.name.is_empty()).map(|e| App { target: program(&e.exec), id: e.id, name: e.name, ..Default::default() }).collect();
    all.sort_by_key(|a| a.name.to_lowercase());
    all
}

/// Every picture of an icon theme, by its name.
#[derive(Default)]
struct Theme {
    files: HashMap<String, Vec<(u32, PathBuf)>>,
}
/// So large is one that can be drawn in any size.
const ANY: u32 = 4096;

impl Theme {
    fn read(name: &str) -> (Theme, Vec<String>) {
        let (mut t, mut parents) = (Theme::default(), vec![]);
        for root in icon_dirs().iter().map(|d| d.join(name)) {
            let Ok(index) = std::fs::read_to_string(root.join("index.theme")) else { continue };
            let get = |g: &str, k: &str| crate::util::value(&index, g, k);
            if parents.is_empty() {
                parents = get("Icon Theme", "Inherits").unwrap_or_default().split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
            }
            for dir in get("Icon Theme", "Directories").unwrap_or_default().split(',').filter(|d| !d.is_empty()) {
                // Those for lists and buttons have one colour only.
                if dir.contains("symbolic") {
                    continue;
                }
                let size: u32 = get(dir, "Size").and_then(|s| s.parse().ok()).unwrap_or(0) * get(dir, "Scale").and_then(|s| s.parse().ok()).unwrap_or(1);
                for p in std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten().map(|e| e.path()) {
                    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|_| ext == "svg" || ext == "svgz" || ext == "png") else { continue };
                    // A drawing for a small size has fewer lines than one for a large one.
                    let size = if ext == "png" || size <= 24 { size } else { ANY + size };
                    t.files.entry(stem).or_default().push((size, p));
                }
            }
        }
        (t, parents)
    }
    fn best(&self, name: &str, size: u32) -> Option<&PathBuf> {
        let all = self.files.get(name)?;
        let enough = all.iter().filter(|f| f.0 >= size).min_by_key(|f| f.0);
        enough.or_else(|| all.iter().max_by_key(|f| f.0)).map(|f| &f.1)
    }
}

fn icon_dirs() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".icons")];
    out.extend(data_dirs().iter().map(|d| d.join("icons")));
    out
}

/// The theme that is chosen in Plasma, those it builds upon, and the one everybody has.
fn themes() -> &'static [Theme] {
    static ALL: OnceLock<Vec<Theme>> = OnceLock::new();
    ALL.get_or_init(|| {
        let set = |f: &str| crate::util::value(&std::fs::read_to_string(crate::util::config_dir().join(f)).unwrap_or_default(), "Icons", "Theme");
        let first = set("kdeglobals").or_else(|| set("kdedefaults/kdeglobals")).unwrap_or_else(|| "breeze".into());
        let (mut names, mut out) = (vec![first], vec![]);
        let mut n = 0;
        while n < names.len() && n < 8 {
            let (t, parents) = Theme::read(&names[n]);
            out.push(t);
            for p in parents {
                if p != "hicolor" && !names.contains(&p) {
                    names.push(p);
                }
            }
            n += 1;
        }
        out.push(Theme::read("hicolor").0);
        out
    })
}

fn icon_file(name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(name.into()).filter(|p: &PathBuf| p.is_file());
    }
    // Some write the ending down as well.
    let name = ["png", "svg", "xpm"].iter().find_map(|e| name.strip_suffix(e)?.strip_suffix('.')).unwrap_or(name);
    themes().iter().find_map(|t| t.best(name, size)).cloned().or_else(|| {
        let near = data_dirs().into_iter().map(|d| d.join("pixmaps")).flat_map(|d| ["svg", "png"].map(|e| d.join(format!("{name}.{e}"))));
        near.into_iter().find(|p| p.is_file())
    })
}

/// Slow the first time. `key`: an application, the name of an icon, or a file.
pub fn icon(key: &str, size: u32) -> Option<Pixels> {
    static ALL: OnceLock<HashMap<String, String>> = OnceLock::new();
    let named = ALL.get_or_init(|| entries().into_iter().map(|e| (e.id, e.icon)).collect());
    let path = named.get(key).filter(|i| !i.is_empty()).and_then(|i| icon_file(i, size)).or_else(|| icon_file(key, size))?;
    let path = path.to_string_lossy();
    if path.ends_with(".svg") || path.ends_with(".svgz") {
        crate::image::svg(&path, size)
    } else {
        crate::image::load(&path, size).ok()
    }
}

/// What is pinned to the task manager of Plasma, as names of applications.
pub fn pinned() -> Vec<String> {
    let all = std::fs::read_to_string(crate::util::config_dir().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let known = |id: &str| id.strip_suffix(".desktop").unwrap_or(id).to_string();
    let named = all.lines().find_map(|l| l.strip_prefix("launchers=")).unwrap_or_default().split(',');
    named
        .filter_map(|l| {
            let l = l.split('?').next()?;
            match l {
                "preferred://filemanager" => super::run::ask("xdg-mime", &["query", "default", "inode/directory"]).map(|i| known(i.trim())),
                "preferred://browser" => super::run::ask("xdg-settings", &["get", "default-web-browser"]).map(|i| known(i.trim())),
                _ => l.strip_prefix("applications:").map(known),
            }
        })
        .filter(|i| !i.is_empty())
        .collect()
}

/// Start an application the way Plasma does, so that it belongs to the session and not to us.
pub fn launch(id: &str) {
    super::run::start(if id.contains('/') { ("xdg-open", vec![id.into()]) } else { ("gtk-launch", vec![id.into()]) });
}
/// An address, a file or a folder, in whatever is meant for it.
pub fn open(what: &str) {
    super::run::start(("xdg-open", vec![what.into()]));
}
/// A page of the system settings, or all of them.
pub fn settings(page: &str) {
    super::run::start(("systemsettings", if page.is_empty() { vec![] } else { vec![page.into()] }));
}

/// Which application a window belongs to, by what it calls itself, and its name.
pub fn owner(window: &str) -> Option<(String, String)> {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    let all = ALL.get_or_init(entries);
    let id = window.strip_suffix(".desktop").unwrap_or(window);
    let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_lowercase();
    let is = |a: &str| !a.is_empty() && a.eq_ignore_ascii_case(id);
    let found = all.iter().find(|e| e.id == id).or_else(|| all.iter().find(|e| is(&e.id) || is(&e.class)));
    found.or_else(|| all.iter().find(|e| last(&e.id) == last(id))).map(|e| (e.id.clone(), e.name.clone()))
}
