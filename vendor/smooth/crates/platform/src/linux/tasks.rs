#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub name: String,
    /// More words to find it by.
    pub words: String,
    /// `ms-settings:…`, or the place of an item of the control panel.
    pub open: String,
    /// Its sign in the icon font, if it has one there.
    pub icon: Option<char>,
    /// What it belongs to, if that is not the settings app.
    pub area: String,
}

/// Every page of the system settings of Plasma.
pub fn all() -> Vec<Task> {
    let pages = crate::apps::entries().into_iter().filter(|e| e.id.starts_with("kcm_") && !e.name.is_empty());
    pages.map(|e| Task { name: e.name, words: e.id[4..].replace('_', " "), open: e.id, icon: None, area: String::new() }).collect()
}
/// A folder or a file somebody has typed, and whether it is a folder.
pub fn place(q: &str) -> Option<(String, bool)> {
    let q = q.trim();
    let full = match q.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", std::env::var("HOME").ok()?),
        None => q.to_string(),
    };
    let at = std::path::Path::new(&full);
    (full.starts_with('/') && at.exists()).then(|| (full.clone(), at.is_dir()))
}
/// A program somebody has typed the name of.
pub fn program(q: &str) -> Option<String> {
    if q.len() < 2 || q.contains(['/', ' ']) {
        return None;
    }
    std::env::var("PATH").ok()?.split(':').map(|d| std::path::Path::new(d).join(q)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}
