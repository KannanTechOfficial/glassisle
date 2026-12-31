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
    kind("msedge", "Microsoft Edge", &["msedge.exe"], "", Edge),
    kind("chromium", "Chromium", &["chrome.exe", "chromium.exe"], "\\chromium\\", Chrome),
    kind("cent", "Cent Browser", &["chrome.exe"], "centbrowser", Chrome),
    kind("thorium", "Thorium", &["thorium.exe", "chrome.exe"], "thorium", Chrome),
    kind("chrome", "Google Chrome", &["chrome.exe"], "", Chrome),
    kind("brave", "Brave", &["brave.exe"], "", Chrome),
    kind("vivaldi", "Vivaldi", &["vivaldi.exe"], "", Chrome),
    kind("yandex", "Yandex Browser", &["browser.exe"], "yandex", Chrome),
    kind("iridium", "Iridium", &["iridium.exe"], "", Chrome),
    kind("comet", "Comet", &["comet.exe"], "", Chrome),
    kind("opera-gx", "Opera GX", &["opera.exe", "launcher.exe"], "opera gx", Opera),
    kind("opera", "Opera", &["opera.exe"], "", Opera),
    kind("opera", "Opera", &["launcher.exe"], "opera", Opera),
    kind("firefox", "Firefox", &["firefox.exe"], "", Firefox),
    kind("librewolf", "LibreWolf", &["librewolf.exe"], "", Firefox),
    kind("waterfox", "Waterfox", &["waterfox.exe"], "", Firefox),
    kind("zen", "Zen", &["zen.exe"], "", Firefox),
    kind("floorp", "Floorp", &["floorp.exe"], "", Firefox),
    kind("mullvad", "Mullvad Browser", &["mullvadbrowser.exe"], "", Firefox),
    kind("palemoon", "Pale Moon", &["palemoon.exe"], "", Firefox),
    kind("seamonkey", "SeaMonkey", &["seamonkey.exe"], "", SeaMonkey),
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
