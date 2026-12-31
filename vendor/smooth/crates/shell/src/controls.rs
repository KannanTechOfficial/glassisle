//! GlassIsle: the settings of the system are pages of the utility window. Which one is there for an address of Windows
//! (`ms-settings:…`) or a page of Plasma (`kcm_…`).

/// The first that fits counts. The pages are those in `routes.ts` of the utility.
const PAGES: &[(&str, &str)] = &[
    ("bluetooth", "control/bluetooth"),
    ("connecteddevices", "control/bluetooth"),
    ("nightlight", "control/night"),
    ("nighttime", "control/night"),
    ("personalization-lockscreen", "control/lock"),
    ("screenlocker", "control/lock"),
    ("smserver", "control/lock"),
    ("signinoptions", "control/lock"),
    ("personalization", "control/looks"),
    ("colors", "control/looks"),
    ("wallpaper", "control/looks"),
    ("lookandfeel", "control/looks"),
    ("cursortheme", "control/looks"),
    ("kcm_icons", "control/looks"),
    ("kcm_fonts", "control/looks"),
    ("animations", "control/looks"),
    ("multitasking", "control/windows"),
    ("virtualdesktops", "control/windows"),
    ("kwin_effects", "control/windows"),
    ("kcm_workspace", "control/windows"),
    ("connectabledevices", "control/screens"),
    ("display", "control/screens"),
    ("kscreen", "control/screens"),
    ("easeofaccess-keyboard", "control/keyboard"),
    ("keyboard", "control/keyboard"),
    ("mouse", "control/mouse"),
    ("touchpad", "control/mouse"),
    ("easeofaccess", "control/access"),
    ("kcm_access", "control/access"),
    ("printer", "control/printers"),
    ("sound", "control/sound"),
    ("volume", "control/sound"),
    ("pulseaudio", "control/sound"),
    ("notifications", "widgetAlerts"),
    ("power", "control/battery"),
    ("battery", "control/battery"),
    ("network", "control/network"),
    ("mobile_wi", "control/network"),
    ("hotspot", "control/hotspot"),
    ("proxy", "control/network"),
    ("startupapps", "startup"),
    ("autostart", "startup"),
    ("defaultapps", "control/defaults"),
    ("componentchooser", "control/defaults"),
    ("region", "control/time"),
    ("dateandtime", "control/time"),
    ("clock", "control/time"),
    ("yourinfo", "control/users"),
    ("users", "control/users"),
    ("about", "control/about"),
    ("storage", "disks"),
    ("disks", "disks"),
    ("ms-settings:taskbar", "widgetBar"),
    ("firewall", "control/firewall"),
    ("windowsdefender", "control/firewall"),
    ("ms-settings:privacy", "control/permissions"),
    ("windowsupdate", "control/updates"),
    ("kcm_updates", "control/updates"),
    ("device_automounter", "control/drives"),
    ("services.msc", "services"),
    ("taskmgr.exe", "processes"),
];

/// On Windows these open the settings of Windows as before: our page has less than what the link is there for.
const OF_WINDOWS: &[&str] = &["windowsupdate", "notifications", "privacy", "hotspot", "signinoptions", "yourinfo", "defaultapps", "lockscreen", "windowsdefender", "disks", "services.msc", "taskmgr.exe"];

/// The page for an address, if there is one. `ms-settings:` alone means all of them.
pub fn page(address: &str) -> Option<&'static str> {
    let address = address.trim();
    if matches!(address, "ms-settings:" | "kcm_landingpage") {
        return Some("control/network");
    }
    // An address on the web may have any of these words in it.
    if !(address.starts_with("ms-settings") || address.starts_with("kcm_") || matches!(address, "services.msc" | "taskmgr.exe" | "windowsdefender:")) {
        return None;
    }
    if cfg!(windows) && OF_WINDOWS.iter().any(|w| address.contains(w)) {
        return None;
    }
    PAGES.iter().find(|p| address.contains(p.0)).map(|p| p.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_bar_links_to_has_a_page() {
        for (address, there) in [
            ("ms-settings:network-wifi", "control/network"),
            ("ms-settings-connectabledevices:devicediscovery", "control/screens"),
            ("ms-settings:personalization-background", "control/looks"),
            ("ms-settings:easeofaccess-keyboard", "control/keyboard"),
            ("ms-settings:easeofaccess", "control/access"),
            ("ms-settings:powersleep", "control/battery"),
            ("kcm_nightlight", "control/night"),
            ("kcm_kwin_virtualdesktops", "control/windows"),
            ("kcm_about-distro", "control/about"),
            ("ms-settings:", "control/network"),
        ] {
            assert_eq!(page(address), Some(there), "{address}");
        }
        assert_eq!(page("ms-settings:privacy-notifications"), if cfg!(windows) { None } else { Some("widgetAlerts") });
        // Nothing of ours is there for these.
        assert_eq!(page("kcm_tablet"), None);
        assert_eq!(page("https://example.org/about/network"), None);
    }
}
