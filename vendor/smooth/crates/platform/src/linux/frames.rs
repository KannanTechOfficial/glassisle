//! GlassIsle: games are started through MangoHud while the utility window counts their frames, and only then.
use std::path::{Path, PathBuf};

fn set(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}
/// What MangoHud has to do, if somebody wants the frames now.
pub(crate) fn config() -> Option<String> {
    let folder = set("XDG_CACHE_HOME").or_else(|| Some(set("HOME")?.join(".cache")))?.join("glassisle/frames");
    // The process that counts. What a crash has left behind does not.
    let who: u32 = std::fs::read_to_string(folder.join("on")).ok()?.trim().parse().ok()?;
    let name = std::fs::read_to_string(format!("/proc/{who}/comm")).ok()?;
    let there = std::env::split_paths(&std::env::var_os("PATH")?).any(|d| d.join("mangohud").is_file());
    let own = set("XDG_CONFIG_HOME").or_else(|| Some(set("HOME")?.join(".config")))?.join("MangoHud/MangoHud.conf").is_file();
    (name.starts_with("glassisle") && there).then(|| told(&folder, own)).flatten()
}
/// `own`: somebody has set MangoHud up, and wants to see it as it is set.
fn told(folder: &Path, own: bool) -> Option<String> {
    // Between its settings stands a comma.
    let folder = folder.to_str().filter(|f| !f.contains(','))?;
    // With `no_display` it does not write anything.
    let look = if own { "read_cfg" } else { "fps_only,alpha=0,background_alpha=0" };
    Some(format!("{look},output_folder={folder},autostart_log=1,log_interval=500"))
}
/// Whether that is a game, or something that starts them.
pub(crate) fn plays(id: &str) -> bool {
    let file = if id.ends_with(".desktop") { Some(PathBuf::from(id)) } else { super::apps::entries().into_iter().find(|e| e.id == id).map(|e| e.path) };
    let text = file.and_then(|f| std::fs::read_to_string(f).ok());
    id.starts_with("steam:") || text.is_some_and(|t| is_game(&crate::util::value(&t, "Desktop Entry", "Categories").unwrap_or_default()))
}
fn is_game(categories: &str) -> bool {
    categories.split(';').any(|c| c == "Game")
}
pub(crate) fn counted(config: &str, program: &str, args: Vec<String>) -> (&'static str, Vec<String>) {
    ("env", [vec![format!("MANGOHUD_CONFIG={config}"), "mangohud".into(), program.into()], args].concat())
}
/// Tell the utility window which process has the window in front.
pub fn front(pid: u32) {
    if let Some(folder) = set("XDG_RUNTIME_DIR") {
        let _ = std::fs::write(folder.join("glassisle-front"), format!("{pid} {}\n", std::process::id()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_games_are_counted() {
        assert!(is_game("Network;FileTransfer;Game;"));
        assert!(!is_game("GameTool;Utility;"));
        assert!(!is_game(""));
    }
    #[test]
    fn mangohud_is_told_where_to_write() {
        let c = told(Path::new("/home/a/.cache/glassisle/frames"), false).unwrap();
        assert!(c.contains("alpha=0") && c.contains("output_folder=/home/a/.cache/glassisle/frames,") && !c.contains("no_display"));
        assert!(told(Path::new("/a"), true).unwrap().starts_with("read_cfg,"));
        assert_eq!(told(Path::new("/a,b"), false), None);
        let (p, args) = counted("x=1", "gtk-launch", vec!["game".into()]);
        assert_eq!((p, args.join(" ")), ("env", "MANGOHUD_CONFIG=x=1 mangohud gtk-launch game".to_string()));
    }
}
