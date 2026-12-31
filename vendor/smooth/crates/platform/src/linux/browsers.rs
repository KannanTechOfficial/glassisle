use Family::*;

/// How a browser is spoken to on its command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Edge,
    /// Chrome and most that are made from it.
    Chrome,
    Opera,
    Firefox,
    SeaMonkey,
    /// Registered as a browser, but nothing is known about it.
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    /// What the setting `search.browser` holds.
    pub id: &'static str,
    pub name: &'static str,
    /// File names of the program, in small letters.
    exes: &'static [&'static str],
    /// Part of its path, in small letters, for names that others use too. Empty: any.
    path: &'static str,
    pub family: Family,
}

const fn kind(id: &'static str, name: &'static str, exes: &'static [&'static str], path: &'static str, family: Family) -> Kind {
    Kind { id, name, exes, path, family }
}

/// Those told apart by their path come before the ones with the same file name.
pub const KINDS: &[Kind] = &[
    kind("msedge", "Microsoft Edge", &["microsoft-edge", "microsoft-edge-stable", "msedge", "com.microsoft.edge"], "", Edge),
    kind("chromium", "Chromium", &["chromium", "chromium-browser", "org.chromium.chromium"], "", Chrome),
    kind("thorium", "Thorium", &["thorium", "thorium-browser"], "", Chrome),
    kind("chrome", "Google Chrome", &["google-chrome", "google-chrome-stable", "chrome", "com.google.chrome"], "", Chrome),
    kind("brave", "Brave", &["brave", "brave-browser", "brave-browser-stable", "com.brave.browser"], "", Chrome),
    kind("vivaldi", "Vivaldi", &["vivaldi", "vivaldi-stable", "com.vivaldi.vivaldi"], "", Chrome),
    kind("yandex", "Yandex Browser", &["yandex-browser", "yandex-browser-stable"], "", Chrome),
    kind("opera", "Opera", &["opera", "com.opera.opera"], "", Opera),
    kind("firefox", "Firefox", &["firefox", "firefox-esr", "org.mozilla.firefox", "firefox_firefox"], "", Firefox),
    kind("librewolf", "LibreWolf", &["librewolf", "io.gitlab.librewolf-community"], "", Firefox),
    kind("waterfox", "Waterfox", &["waterfox", "net.waterfox.waterfox"], "", Firefox),
    kind("zen", "Zen", &["zen", "zen-browser", "app.zen_browser.zen"], "", Firefox),
    kind("floorp", "Floorp", &["floorp", "one.ablaze.floorp"], "", Firefox),
    kind("mullvad", "Mullvad Browser", &["mullvad-browser"], "", Firefox),
    kind("palemoon", "Pale Moon", &["palemoon"], "", Firefox),
    kind("seamonkey", "SeaMonkey", &["seamonkey"], "", SeaMonkey),
];

/// What a program is, from its path.
pub fn kind_of(exe: &str) -> Option<&'static Kind> {
    let path = exe.to_lowercase().replace('/', "\\");
    let file = path.rsplit('\\').next()?;
    KINDS.iter().find(|k| k.exes.contains(&file) && path.contains(k.path))
}

/// The switch that opens a private window. Arc has none that is written down, so it is not here.
pub fn private_switch(f: Family) -> Option<&'static str> {
    match f {
        Family::Edge => Some("--inprivate"),
        Family::Chrome => Some("--incognito"),
        Family::Opera => Some("--private"),
        Family::Firefox => Some("-private-window"),
        Family::SeaMonkey => Some("-private"),
        Family::Other => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Browser {
    pub kind: &'static Kind,
    /// Full path of the program.
    pub exe: String,
    /// Windows opens web pages with it.
    pub default: bool,
}

/// Those that are here, that of Plasma first.
pub fn installed() -> Vec<Browser> {
    let first = super::run::ask("xdg-settings", &["get", "default-web-browser"]).unwrap_or_default();
    let first = first.trim().trim_end_matches(".desktop").to_string();
    let mut out: Vec<Browser> = vec![];
    for a in crate::apps::entries().into_iter().filter(|e| !e.hidden) {
        // One in a box of its own is started through another program, so its id says what it is.
        let boxed = a.exec.contains("flatpak");
        let exe = if boxed { a.id.clone() } else { crate::apps::program(&a.exec) };
        // A web page that was installed as an app is not one.
        let Some(kind) = kind_of(&exe).filter(|_| !a.exec.contains("--app")) else { continue };
        let default = a.id == first;
        match out.iter_mut().find(|b| b.kind.id == kind.id) {
            Some(b) => b.default |= default,
            None => out.push(Browser { kind, exe, default }),
        }
    }
    out.sort_by_key(|b| (!b.default, b.kind.name));
    out
}
/// A window of its own, with a page if there is one.
pub fn window_args(f: Family, url: Option<&str>) -> Vec<String> {
    let switch = match f {
        Family::Firefox | Family::SeaMonkey => "-new-window",
        _ => "--new-window",
    };
    std::iter::once(switch).chain(url).map(String::from).collect()
}
