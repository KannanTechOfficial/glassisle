use crate::image::Pixels;
use smooth_core::removal::Remove;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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
    Some(Entry { id, name: crate::util::spoken(&text, "Desktop Entry", "Name").unwrap_or_default(), icon: get("Icon"), exec: get("Exec"), path, class: get("StartupWMClass"), hidden })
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
    words(exec).into_iter().find(|w| w != "env" && !w.contains('=')).unwrap_or_default()
}
/// The parts of a command. What stands between quotes stays together.
pub fn words(line: &str) -> Vec<String> {
    let (mut out, mut one, mut quote) = (vec![], None::<String>, None);
    let mut all = line.chars();
    while let Some(c) = all.next() {
        match c {
            '\\' if quote != Some('\'') => one.get_or_insert_default().extend(all.next()),
            _ if quote == Some(c) => quote = None,
            '"' | '\'' if quote.is_none() => {
                quote = Some(c);
                one.get_or_insert_default();
            }
            _ if c.is_whitespace() && quote.is_none() => out.extend(one.take()),
            _ => one.get_or_insert_default().push(c),
        }
    }
    out.extend(one);
    out
}
#[cfg(test)]
mod word_tests {
    #[test]
    fn what_is_quoted_stays_together() {
        assert_eq!(super::words(r#"env A=1 "/opt/My App/run" --x 'a b' c\ d """#), ["env", "A=1", "/opt/My App/run", "--x", "a b", "c d", ""]);
        assert_eq!(super::program(r#"env A=1 "/opt/My App/run" %U"#), "/opt/My App/run");
    }
}

/// The applications to choose from, by name.
pub fn list() -> Vec<App> {
    let mut all: Vec<App> = entries().into_iter().filter(|e| !e.hidden && !e.name.is_empty()).map(|e| App { target: program(&e.exec), id: e.id, name: e.name, remove: Remove::List, ..Default::default() }).collect();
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
fn themes() -> Arc<Vec<Theme>> {
    let mut known = THEMES.lock().unwrap_or_else(|e| e.into_inner());
    known.get_or_insert_with(|| {
        // What the first one lacks, that of the desktop has.
        let (mut names, mut out) = (vec![theme(), desktop_theme()], vec![]);
        names.dedup();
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
        // On pebbles of our own belongs the sign a program came with, not what a theme has made of it.
        out.insert(if ours() { 0 } else { out.len() }, Theme::read("hicolor").0);
        Arc::new(out)
    })
    .clone()
}
/// The one GlassIsle has for itself, if it is to be another one than that of Plasma.
static OWN: Mutex<String> = Mutex::new(String::new());
pub fn prefer(theme: &str) {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = theme.into();
}
/// Icon themes that have pictures of applications.
pub fn icon_themes() -> Vec<String> {
    let mut all: Vec<String> = icon_dirs().iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).filter(|e| {
        let index = std::fs::read_to_string(e.path().join("index.theme")).unwrap_or_default();
        crate::util::value(&index, "Icon Theme", "Hidden").as_deref() != Some("true") && index.contains("Context=Applications")
    }).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    // The others are the same for dark and light windows.
    all.retain(|n| n != "hicolor" && !["-dark", "-light", "-Dark", "-Light"].iter().any(|e| n.ends_with(e)));
    all.sort();
    all.dedup();
    all
}
/// Whether the icons are those GlassIsle draws.
fn ours() -> bool {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) == super::own_icons::NAME
}
fn theme() -> String {
    let own = OWN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if own.is_empty() || own.contains('/') || !icon_dirs().iter().any(|d| d.join(&own).join("index.theme").is_file()) {
        desktop_theme()
    } else {
        own
    }
}
fn desktop_theme() -> String {
    let set = |f: &str| crate::util::value(&std::fs::read_to_string(crate::util::config_dir().join(f)).unwrap_or_default(), "Icons", "Theme");
    set("kdeglobals").or_else(|| set("kdedefaults/kdeglobals")).unwrap_or_else(|| "breeze".into())
}
static THEMES: Mutex<Option<Arc<Vec<Theme>>>> = Mutex::new(None);
static KNOWN: Mutex<Option<Arc<Vec<Entry>>>> = Mutex::new(None);
/// The icon of each application, by its name.
static NAMED: Mutex<Option<Arc<HashMap<String, String>>>> = Mutex::new(None);

/// Another one after something was installed or removed, and with another icon theme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sign([String; 2], Vec<Option<std::time::SystemTime>>);
pub fn sign() -> Sign {
    Sign([theme(), OWN.lock().unwrap_or_else(|e| e.into_inner()).clone()], data_dirs().iter().map(|d| std::fs::metadata(d.join("applications")).and_then(|m| m.modified()).ok()).collect())
}
/// The list of all pictures of the icon themes is long, and seldom needed again.
pub fn rest() {
    *THEMES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// Read everything anew the next time.
pub fn forget() {
    *THEMES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *NAMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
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

/// What a file is, by the end of its name, such as `text-plain`; and the picture for all of that kind.
fn kind_of(path: &str) -> [String; 2] {
    static KINDS: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    if std::path::Path::new(path).is_dir() {
        return ["folder".into(), "inode-directory".into()];
    }
    let kinds = KINDS.get_or_init(|| {
        let read = |d: PathBuf| std::fs::read_to_string(d.join("mime/globs2")).unwrap_or_default();
        let mut out = HashMap::new();
        for line in data_dirs().into_iter().map(read).collect::<String>().lines() {
            // `50:text/plain:*.txt`, the most likely one first.
            let mut part = line.splitn(4, ':').skip(1);
            if let (Some(mime), Some(end)) = (part.next(), part.next().and_then(|g| g.strip_prefix("*."))) {
                out.entry(end.to_lowercase()).or_insert_with(|| mime.to_string());
            }
        }
        out
    });
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    let mime = name.match_indices('.').find_map(|(i, _)| kinds.get(&name[i + 1..]));
    let Some(mime) = mime else { return ["text-x-generic".into(), "unknown".into()] };
    [mime.replace('/', "-"), format!("{}-x-generic", mime.split('/').next().unwrap_or("text"))]
}
/// The picture of somebody that Plasma shows: the newest of the places where it may be, and since when.
pub fn own_face() -> Option<(String, std::time::SystemTime)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let all = [home.join(".face.icon"), home.join(".face"), PathBuf::from("/var/lib/AccountsService/icons").join(std::env::var_os("USER").unwrap_or_default())];
    let there = all.into_iter().filter(|p| p.is_file()).filter_map(|p| Some((p.to_string_lossy().into_owned(), std::fs::metadata(&p).ok()?.modified().ok()?)));
    there.reduce(|a, b| if b.1 > a.1 { b } else { a })
}

/// Slow the first time. `key`: an application, the name of an icon, or a file.
pub fn icon(key: &str, size: u32) -> Option<Pixels> {
    let named = NAMED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| Arc::new(entries().into_iter().map(|e| (e.id, e.icon)).collect())).clone();
    if ours() {
        let sign = super::own_icons::sign(key, named.get(key).map_or(key, String::as_str), size);
        if sign.is_some() {
            return sign;
        }
    }
    // A file somebody made shows itself if it is a picture, and otherwise what it is.
    let file = key.starts_with('/') && !named.contains_key(key);
    let kind = if file { kind_of(key) } else { Default::default() };
    if kind[0].starts_with("image-") {
        if let Ok(p) = crate::image::load(key, size) {
            return Some(p);
        }
    }
    let path = if file {
        kind.iter().map(String::as_str).chain(["text-x-generic"]).find_map(|k| icon_file(k, size))?
    } else {
        named.get(key).filter(|i| !i.is_empty()).and_then(|i| icon_file(i, size)).or_else(|| icon_file(key, size))?
    };
    let path = path.to_string_lossy();
    let vector = path.ends_with(".svg") || path.ends_with(".svgz");
    let paint = |size| if vector { crate::image::svg(&path, size) } else { crate::image::load(&path, size).ok() };
    if ours() && named.contains_key(key) {
        let all = paint(size * 2)?;
        let (cx, cy, long, full) = inside(&all)?;
        return super::own_icons::on_pebble(&cut(&all, cx, cy, long), full, size);
    }
    even(size, paint)
}
/// A square of a picture.
fn cut(p: &Pixels, cx: f32, cy: f32, side: u32) -> Pixels {
    let (left, top) = ((cx - side as f32 / 2.0).round() as i32, (cy - side as f32 / 2.0).round() as i32);
    let mut out = Pixels { w: side, h: side, bgra: vec![0; (side * side * 4) as usize] };
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let (fx, fy) = (x + left, y + top);
            if fx >= 0 && fy >= 0 && fx < p.w as i32 && fy < p.h as i32 {
                let (to, from) = (((y * side as i32 + x) * 4) as usize, ((fy * p.w as i32 + fx) * 4) as usize);
                out.bgra[to..to + 4].copy_from_slice(&p.bgra[from..from + 4]);
            }
        }
    }
    out
}

/// Some icons fill their picture, others have air around them. Side by side all of them are to look equally large.
/// `paint`: the same icon, as large as it is asked for.
fn even(size: u32, paint: impl Fn(u32) -> Option<Pixels>) -> Option<Pixels> {
    let first = paint(size)?;
    let Some((_, _, long, full)) = inside(&first) else { return Some(first) };
    let part = long as f32 / first.w.max(first.h) as f32;
    // A sign that small is meant to be so.
    if part < 0.5 {
        return Some(first);
    }
    // A square looks larger than a circle that is as wide.
    let fill = if full > 0.9 { 0.92 } else { 1.0 };
    let p = paint((size as f32 * fill / part).round() as u32)?;
    let Some((cx, cy, long, _)) = inside(&p) else { return Some(first) };
    let side = (long as f32 / fill).round().max(1.0) as i32;
    let (left, top) = ((cx - side as f32 / 2.0).round() as i32, (cy - side as f32 / 2.0).round() as i32);
    let mut out = Pixels { w: side as u32, h: side as u32, bgra: vec![0; (side * side * 4) as usize] };
    for y in 0..side {
        for x in 0..side {
            let (fx, fy) = (x + left, y + top);
            if fx >= 0 && fy >= 0 && fx < p.w as i32 && fy < p.h as i32 {
                let (to, from) = (((y * side + x) * 4) as usize, ((fy * p.w as i32 + fx) * 4) as usize);
                out.bgra[to..to + 4].copy_from_slice(&p.bgra[from..from + 4]);
            }
        }
    }
    Some(out)
}
/// The middle of what can be seen of a picture, how long its longer side is, and how much of that rectangle is filled.
/// Soft shadows do not count.
fn inside(p: &Pixels) -> Option<(f32, f32, u32, f32)> {
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (p.w, p.h, 0, 0, 0u32);
    for (i, _) in p.bgra.as_chunks::<4>().0.iter().enumerate().filter(|(_, c)| c[3] > 110) {
        let (x, y) = (i as u32 % p.w, i as u32 / p.w);
        (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1), n + 1);
    }
    let (w, h) = (x1.checked_sub(x0)?, y1.checked_sub(y0)?);
    (n > 0).then(|| ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, w.max(h), n as f32 / (w * h) as f32))
}
#[cfg(test)]
mod icons {
    use super::*;
    /// A filled square that leaves `air` of its size free on each side.
    fn square(size: u32, air: f32) -> Pixels {
        let a = (size as f32 * air).round() as u32;
        let on = |v: u32| v >= a && v < size - a;
        Pixels { w: size, h: size, bgra: (0..size * size).flat_map(|i| [if on(i % size) && on(i / size) { 255 } else { 0 }; 4]).collect() }
    }
    #[test]
    fn icons_look_equally_large() {
        let part = |air: f32| {
            let p = even(96, |s| Some(square(s, air))).unwrap();
            inside(&p).unwrap().2 as f32 / p.w as f32
        };
        assert!((part(0.0) - part(0.1)).abs() < 0.03, "{} {}", part(0.0), part(0.1));
        // Nothing there, and a small sign: as they are.
        assert_eq!(even(96, |s| Some(square(s, 0.5))).unwrap().w, 96);
        assert!((part(0.3) - 0.4).abs() < 0.03);
    }
}

/// What is pinned to the task manager of Plasma, as names of applications.
pub fn pinned() -> Vec<String> {
    let read = |f: std::path::PathBuf| std::fs::read_to_string(f).unwrap_or_default();
    // With its panels taken away, their part of it is kept elsewhere.
    let all = read(crate::util::config_dir().join("plasma-org.kde.plasma.desktop-appletsrc")) + &read(crate::util::data_dir().join("kde-before/panels"));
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
    use std::os::unix::fs::PermissionsExt;
    let program = |p: &str| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if id.starts_with('/') && program(id) {
        return super::run::start((id, vec![]));
    }
    let how = |id: &str| if id.contains('/') { ("xdg-open", vec![id.to_string()]) } else { ("gtk-launch", vec![id.to_string()]) };
    // GlassIsle: the utility counts the frames of games, if that is wanted. To look for games takes a moment.
    if let Some(config) = super::frames::config() {
        let id = id.to_string();
        std::thread::spawn(move || {
            let (program, args) = how(&id);
            super::run::start(if super::frames::plays(&id) { super::frames::counted(&config, program, args) } else { (program, args) });
        });
        return;
    }
    super::run::start(how(id));
}
/// Its folder, with the file marked in it.
pub fn reveal(path: &str) {
    let uri = format!("file://{}", crate::files::encoded(path));
    let args = ["--user", "call", "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", "ass", "1", &uri, ""];
    if !super::run::tell("busctl", &args) {
        open(&std::path::Path::new(path).parent().map_or(path.into(), |p| p.to_string_lossy()));
    }
}
/// An address, a file or a folder, in whatever is meant for it.
pub fn open(what: &str) {
    super::run::start(("xdg-open", vec![what.into()]));
}
/// Choose a part of the screen. It is saved in the folder of Spectacle, and offered once it is there.
pub fn screenshot() {
    // Without our own panel, which is closing just now.
    super::run::start(("sh", vec!["-c".into(), "sleep 0.35; exec spectacle --region --background --nonotify".into()]));
}
/// A program with what to do.
pub fn run(exe: &str, args: Vec<String>) {
    // What is in a box of its own goes by its name.
    if !exe.contains('/') && exe.matches('.').count() > 1 {
        return super::run::start(("flatpak", [vec!["run".into(), exe.into()], args].concat()));
    }
    super::run::start((exe, args));
}
/// Open files with this application.
pub fn open_with(id: &str, files: Vec<String>) {
    super::run::start(("gtk-launch", [vec![id.into()], files].concat()));
}
/// The same with the rights of the administrator. The system asks for the password.
pub fn admin(id: &str) {
    let command = if id.starts_with('/') { Some(id.to_string()) } else { list().into_iter().find(|a| a.id == id).map(|a| a.target).filter(|t| !t.is_empty()) };
    let Some(command) = command else { return };
    let mut args = vec!["env".to_string()];
    args.extend(["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "DISPLAY", "XAUTHORITY"].iter().filter_map(|k| Some(format!("{k}={}", std::env::var(k).ok()?))));
    args.push(command);
    super::run::start(("pkexec", args));
}
/// Where a command can be typed.
pub fn run_dialog() {
    super::run::start(("krunner", vec![]));
}
/// What the shop of Plasma says about an application. It can be removed there.
pub fn shop(id: &str) {
    super::run::start(("plasma-discover", vec!["--application".into(), format!("{id}.desktop")]));
}
/// A page of the utility window. `false` if that is not installed.
pub fn control(page: &str) -> bool {
    let own = std::env::current_exe().ok().and_then(|me| Some(me.parent()?.join("glassisle-utility")));
    let found = own.filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).or_else(|| crate::tasks::program("glassisle-utility"));
    let Some(program) = found else { return false };
    super::run::start((&program, vec!["--page".into(), page.into()]));
    true
}
/// A page of the system settings, or all of them.
pub fn settings(page: &str) {
    super::run::start(("systemsettings", if page.is_empty() { vec![] } else { vec![page.into()] }));
}

/// Which application a window belongs to, by what it calls itself, and its name.
pub fn owner(window: &str) -> Option<(String, String)> {
    let all = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| Arc::new(entries())).clone();
    // Some are called that themselves, as `org.telegram.desktop` is.
    if let Some(e) = all.iter().find(|e| e.id == window) {
        return Some((e.id.clone(), e.name.clone()));
    }
    let id = window.strip_suffix(".desktop").unwrap_or(window);
    let last = |s: &str| s.rsplit('.').next().unwrap_or(s).to_lowercase();
    let is = |a: &str| !a.is_empty() && a.eq_ignore_ascii_case(id);
    let found = all.iter().find(|e| e.id == id).or_else(|| all.iter().find(|e| is(&e.id) || is(&e.class)));
    found.or_else(|| all.iter().find(|e| last(&e.id) == last(id))).map(|e| (e.id.clone(), e.name.clone()))
}

/// Files that were opened lately, the last one first: name and path.
pub fn recent(max: usize) -> Vec<(String, String)> {
    let all = std::fs::read_to_string(crate::util::share_dir().join("recently-used.xbel")).unwrap_or_default();
    let mut v = lately(&all);
    v.retain(|(_, p)| std::path::Path::new(p).is_file());
    v.truncate(max);
    v.into_iter().map(|(_, p)| (p.rsplit('/').next().unwrap_or_default().to_string(), p)).collect()
}
/// When and which, from the list all programs share.
fn lately(xbel: &str) -> Vec<(String, String)> {
    let one = |b: &str| {
        let head = b.split('>').next()?;
        let of = |k: &str| Some(head.split_once(&format!(" {k}=\""))?.1.split('"').next()?.to_string());
        let path = of("href")?.strip_prefix("file://").map(|p| super::files::decoded(&p.replace("&amp;", "&").replace("&apos;", "'")))?;
        Some((of("visited").max(of("modified"))?, path))
    };
    let mut v: Vec<_> = xbel.split("<bookmark").skip(1).filter_map(one).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}
#[cfg(test)]
mod lately_tests {
    #[test]
    fn the_last_one_first() {
        let x = r#"<xbel><bookmark href="file:///a%20b.txt" added="2026-01-01T00:00:00Z" modified="2026-01-02T00:00:00Z" visited="2026-01-02T00:00:00Z"><title>x</title></bookmark>
<bookmark href="https://x.org" modified="2026-03-01T00:00:00Z"></bookmark><bookmark href="file:///c&amp;d" modified="2026-02-01T00:00:00Z" visited="2026-01-01T00:00:00Z"/></xbel>"#;
        let paths: Vec<_> = super::lately(x).into_iter().map(|v| v.1).collect();
        assert_eq!(paths, ["/c&d", "/a b.txt"]);
    }
}
