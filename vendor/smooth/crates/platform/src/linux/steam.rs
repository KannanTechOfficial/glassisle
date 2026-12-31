use smooth_core::feeds::vdf;
use std::path::{Path, PathBuf};

/// Steam itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Steam {
    /// Its program.
    pub exe: String,
    /// It runs, and somebody is signed in.
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub id: u32,
    /// Empty if Steam does not say it anywhere that can be read. The picture shows it then.
    pub name: String,
    /// Its files are here.
    pub installed: bool,
    /// Seconds since 1970; 0 for never.
    pub played: i64,
    /// The high picture of the library, and the wide one.
    pub tall: Option<PathBuf>,
    pub wide: Option<PathBuf>,
}

impl Game {
    fn look(&mut self, root: &Path) {
        let dir = root.join(format!("appcache/librarycache/{}", self.id));
        self.tall = picture(&dir, &["library_600x900.jpg", "library_capsule.jpg"]);
        self.wide = picture(&dir, &["library_header.jpg", "header.jpg"]);
    }
    fn read(text: &str) -> Option<Game> {
        let one = |k: &str| vdf(text, k).into_iter().next();
        let no = ["Steamworks", "Proton ", "Steam Linux Runtime"];
        let name = one("name").filter(|n| !no.iter().any(|s| n.starts_with(s)))?;
        Some(Game { id: one("appid")?.parse().ok()?, name, installed: true, played: one("LastPlayed").and_then(|t| t.parse().ok()).unwrap_or(0), tall: None, wide: None })
    }
}

/// Where Steam keeps its things, also if it is in a box of its own.
pub(crate) fn root() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let all = [".local/share/Steam", ".steam/steam", ".steam/debian-installation", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"];
    all.iter().map(|d| home.join(d)).find(|d| d.join("steamapps").is_dir())
}
/// The folders with games.
pub(crate) fn libs() -> Vec<PathBuf> {
    let Some(root) = root() else { return vec![] };
    let more = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut all = vec![root];
    all.extend(vdf(&more, "path").into_iter().map(PathBuf::from));
    let mut seen = std::collections::HashSet::new();
    all.retain(|p| std::fs::canonicalize(p).is_ok_and(|p| seen.insert(p)));
    all
}
/// `None`: it is not installed.
pub fn now() -> Option<Steam> {
    root()?;
    // It writes down its number, and that it is there.
    let pid = std::env::var_os("HOME").and_then(|h| std::fs::read_to_string(PathBuf::from(h).join(".steam/steam.pid")).ok()).and_then(|p| p.trim().parse::<u32>().ok());
    let online = pid.is_some_and(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|n| n.trim().starts_with("steam")));
    Some(Steam { exe: "steam".into(), online })
}
/// All that are installed, by name, then those that were played without being here now, the last one first.
pub fn games() -> Vec<Game> {
    let Some(root) = root() else { return vec![] };
    let mut all: Vec<Game> = vec![];
    for f in libs().iter().flat_map(|l| std::fs::read_dir(l.join("steamapps"))).flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
            continue;
        }
        let Some(mut g) = std::fs::read_to_string(f.path()).ok().and_then(|t| Game::read(&t)) else { continue };
        if !all.iter().any(|a| a.id == g.id) {
            g.look(&root);
            all.push(g);
        }
    }
    // The file of whoever was signed in last.
    let users = std::fs::read_dir(root.join("userdata")).into_iter().flatten().flatten().map(|e| e.path().join("config/localconfig.vdf"));
    let last = users.filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).max().map(|x| x.1);
    let times = last.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| smooth_core::feeds::played(&t)).unwrap_or_default();
    for g in &mut all {
        g.played = g.played.max(times.get(&g.id).copied().unwrap_or(0));
    }
    all.sort_by_cached_key(|g| g.name.to_lowercase());
    let mut others: Vec<Game> = times.iter().filter(|t| *t.1 > 0 && !all.iter().any(|a| a.id == *t.0)).map(|(id, played)| Game { id: *id, name: String::new(), installed: false, played: *played, tall: None, wide: None }).collect();
    others.iter_mut().for_each(|g| g.look(&root));
    others.retain(|g| g.tall.is_some());
    others.sort_by_key(|g| std::cmp::Reverse(g.played));
    all.extend(others);
    all
}
/// One of these, in the folder itself or in one with a long name in it.
pub(crate) fn picture(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let folders: Vec<PathBuf> = std::iter::once(dir.to_path_buf()).chain(std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).take(16)).collect();
    names.iter().find_map(|name| folders.iter().map(|f| f.join(name)).find(|p| p.is_file()))
}
#[cfg(test)]
#[test]
fn a_game_and_what_is_none() {
    let of = |name: &str| Game::read(&format!("\"AppState\"\n{{\n\t\"appid\"\t\"620\"\n\t\"name\"\t\"{name}\"\n}}"));
    assert_eq!(of("Portal 2").map(|g| (g.id, g.installed)), Some((620, true)));
    assert_eq!(of("Proton 9.0"), None);
}
