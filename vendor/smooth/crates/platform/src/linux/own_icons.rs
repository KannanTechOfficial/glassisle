//! GlassIsle's own icons: a pebble of glass, dark or light as the bar is, with a sign of two layers on it. Drawn here for what
//! belongs to the system. Other programs keep their own sign, which is theirs, on the same pebble.
use crate::image::Pixels;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// How the set is called where an icon theme is chosen.
pub const NAME: &str = "GlassIsle";
static DARK: AtomicBool = AtomicBool::new(true);
/// `true`: it was the other way round before.
pub fn dark(on: bool) -> bool {
    DARK.swap(on, Relaxed) != on
}

/// Icon names it is for, its two colours, and its sign. `B`: the layer behind, `F`: the one in front, `L`: lines.
const SIGNS: &[(&[&str], &str, &str, &str)] = &[
    (&["preferences-system", "systemsettings", "plasmazones-settings", "preferences-other"], "#8ab4ff", "#4b6bff", r##"<path L opacity=".4" d="M37 46H91M37 64H91M37 82H91"/><circle F cx="75" cy="46" r="9.5"/><circle F cx="51" cy="64" r="9.5"/><circle F cx="79" cy="82" r="9.5"/>"##),
    (&["plasmadiscover", "app-center", "org.gnome.Software", "system-software-install"], "#6fe3c4", "#12a594", r##"<path L opacity=".45" d="M50 55V48a14 14 0 0 1 28 0V55"/><path B d="M36 54H92L88 88a8 8 0 0 1-8 7H48a8 8 0 0 1-8-7Z"/><path F d="M64 60 68 70 78 74 68 78 64 88 60 78 50 74 60 70Z"/>"##),
    (&["org.kde.dolphin", "system-file-manager", "org.gnome.Nautilus", "folder-manager"], "#ffd36e", "#ff9f2e", r##"<path B d="M35 46a7 7 0 0 1 7-7H55l8 8H86a7 7 0 0 1 7 7V74H35Z"/><path F d="M35 60a6 6 0 0 1 6-6H87a6 6 0 0 1 6 6V82a8 8 0 0 1-8 8H43a8 8 0 0 1-8-8Z"/>"##),
    (&["utilities-terminal", "org.kde.konsole", "org.gnome.Terminal", "konsole"], "#7ef0a8", "#1fbf75", r##"<path L d="M40 46 58 64 40 82"/><path L opacity=".45" d="M66 82H90"/>"##),
    (&["kate", "kwrite", "accessories-text-editor", "org.gnome.gedit", "org.gnome.TextEditor", "gvim", "vim"], "#7cc7ff", "#2f80ff", r##"<rect B x="38" y="34" width="44" height="58" rx="9"/><path L stroke-width="5" d="M48 50H70M48 62H62"/><path F d="M88 48a6 6 0 0 1 0 9L66 80 55 84 59 73 80 48a6 6 0 0 1 8 0Z"/>"##),
    (&["accessories-calculator", "org.gnome.Calculator", "kcalc"], "#ffb38a", "#ff6b3d", r##"<rect B x="36" y="36" width="25" height="25" rx="8"/><rect B x="67" y="36" width="25" height="25" rx="8"/><rect B x="36" y="67" width="25" height="25" rx="8"/><path F d="M75 67H84a8 8 0 0 1 8 8V84a8 8 0 0 1-8 8H75a8 8 0 0 1-8-8V75a8 8 0 0 1 8-8Z"/>"##),
    (&["utilities-system-monitor", "org.gnome.SystemMonitor", "htop", "btop"], "#ff9ecb", "#f0438a", r##"<rect B x="34" y="38" width="60" height="52" rx="12"/><path L d="M34 66H50L58 50 70 78 77 66H94"/>"##),
    (&["com.github.wwmm.easyeffects", "multimedia-volume-control", "calf"], "#c7a6ff", "#7c4dff", r##"<path L stroke-width="8" opacity=".42" d="M42 40V88M64 40V88M86 40V88"/><circle F cx="42" cy="72" r="9"/><circle F cx="64" cy="52" r="9"/><circle F cx="86" cy="66" r="9"/>"##),
    (&["klipper", "edit-paste"], "#a5b4fc", "#6366f1", r##"<rect B x="38" y="40" width="52" height="54" rx="10"/><rect F x="51" y="33" width="26" height="15" rx="7"/><path L stroke-width="5" d="M50 62H78M50 75H68"/>"##),
    (&["preferences-desktop-emoticons", "face-smile"], "#ffe27a", "#ffb300", r##"<circle B cx="64" cy="64" r="30"/><circle F cx="54" cy="57" r="5"/><circle F cx="74" cy="57" r="5"/><path L d="M50 72a16 16 0 0 0 28 0"/>"##),
    (&["spectacle", "org.gnome.Screenshot", "applets-screenshooter"], "#67e8f9", "#0ea5e9", r##"<path L opacity=".5" d="M36 50V44a8 8 0 0 1 8-8H50M78 36H84a8 8 0 0 1 8 8V50M92 78V84a8 8 0 0 1-8 8H78M50 92H44a8 8 0 0 1-8-8V78"/><circle F cx="64" cy="64" r="13"/>"##),
    (&["guvcview", "camera-web", "camera-photo", "org.gnome.Cheese"], "#67e8f9", "#0ea5e9", r##"<path B d="M42 46H50L56 38H72L78 46H86a8 8 0 0 1 8 8V82a8 8 0 0 1-8 8H42a8 8 0 0 1-8-8V54a8 8 0 0 1 8-8Z"/><circle F cx="64" cy="67" r="13"/>"##),
    (&["showfoto", "gwenview", "org.gnome.eog", "org.gnome.Loupe", "multimedia-photo-viewer"], "#ffa3d1", "#a855f7", r##"<rect B x="34" y="38" width="60" height="52" rx="11"/><circle F cx="78" cy="53" r="6"/><path F d="M40 84 55 62 66 76 73 68 88 84Z"/>"##),
    (&["okular", "org.gnome.Evince", "document-viewer"], "#ff9a9a", "#ef4444", r##"<path B d="M46 34H70L86 50V86a8 8 0 0 1-8 8H50a8 8 0 0 1-8-8V42Z"/><path F d="M70 34 86 50H76a6 6 0 0 1-6-6Z"/><path L stroke-width="5" d="M53 64H75M53 77H68"/>"##),
    (&["hwinfo", "dialog-information", "org.kde.kinfocenter"], "#93c5fd", "#3b82f6", r##"<circle B cx="64" cy="64" r="30"/><circle F cx="64" cy="50" r="5"/><path L d="M64 62V80"/>"##),
    (&["help-browser", "org.gnome.Yelp"], "#fdba74", "#f97316", r##"<circle B cx="64" cy="64" r="30"/><path L d="M54 56a10 10 0 1 1 14 9c-3 2-4 3-4 7"/><circle F cx="64" cy="83" r="4.5"/>"##),
    (&["kfind", "system-search"], "#a7f3d0", "#10b981", r##"<circle B cx="59" cy="59" r="22"/><path L d="M75 75 90 90"/><circle cx="59" cy="59" r="22" L/>"##),
    (&["kmenuedit"], "#c4b5fd", "#8b5cf6", r##"<rect B x="36" y="38" width="56" height="14" rx="7"/><rect F x="36" y="57" width="40" height="14" rx="7"/><rect B x="36" y="76" width="56" height="14" rx="7"/>"##),
    (&["kwalletmanager", "seahorse", "dialog-password"], "#fcd34d", "#f59e0b", r##"<rect B x="38" y="58" width="52" height="36" rx="10"/><path L d="M49 58V50a15 15 0 0 1 30 0V58"/><circle F cx="64" cy="75" r="6"/>"##),
    (&["partitionmanager", "gparted", "gnome-disks", "drive-harddisk", "timeshift"], "#a5f3fc", "#06b6d4", r##"<path B d="M64 34a30 30 0 1 0 30 30H64Z"/><path F d="M71 32a26 26 0 0 1 25 25H71Z"/>"##),
    (&["firmware-updater", "icon", "cpu", "jockey"], "#86efac", "#16a34a", r##"<path L stroke-width="6" opacity=".45" d="M52 32V42M64 32V42M76 32V42M52 86V96M64 86V96M76 86V96M32 52H42M32 64H42M32 76H42M86 52H96M86 64H96M86 76H96"/><rect B x="42" y="42" width="44" height="44" rx="10"/><rect F x="53" y="53" width="22" height="22" rx="6"/>"##),
    (&["desktop-security-center", "security-high"], "#6ee7b7", "#059669", r##"<path B d="M64 32 90 42V62c0 17-11 28-26 34C49 90 38 79 38 62V42Z"/><path L d="M52 63 61 72 77 55"/>"##),
    (&["preferences-system-bluetooth", "bluetooth"], "#93c5fd", "#2563eb", r##"<circle B cx="64" cy="64" r="31"/><path L stroke-width="6" d="M52 53 76 75 64 86V42L76 53 52 75"/>"##),
    (&["input-keyboard", "ibus-setup", "fcitx"], "#d8b4fe", "#9333ea", r##"<rect B x="32" y="44" width="64" height="42" rx="10"/><path L stroke-width="6" d="M44 57H45M57 57H58M70 57H71M83 57H84M50 73H78"/>"##),
    (&["location-services-active", "mark-location"], "#fda4af", "#e11d48", r##"<path B d="M64 32a24 24 0 0 1 24 24c0 17-16 30-24 40-8-10-24-23-24-40A24 24 0 0 1 64 32Z"/><circle F cx="64" cy="56" r="10"/>"##),
    (&["system-shutdown", "system-log-out"], "#fca5a5", "#dc2626", r##"<path L opacity=".45" d="M48 45a27 27 0 1 0 32 0"/><path L d="M64 34V62"/>"##),
    (&["preferences-desktop-theme", "kvantum", "slicksddm-customize", "preferences-desktop-color"], "#f9a8d4", "#ec4899", r##"<path B d="M64 34a30 30 0 1 0 2 60c5 0 6-5 4-9-3-6 1-11 7-11h8c6 0 9-4 9-10A30 30 0 0 0 64 34Z"/><circle F cx="50" cy="56" r="5.5"/><circle F cx="65" cy="48" r="5.5"/><circle F cx="80" cy="56" r="5.5"/>"##),
    (&["plasmazones-editor", "preferences-system-windows"], "#99f6e4", "#0d9488", r##"<rect B x="34" y="38" width="27" height="52" rx="8"/><rect F x="67" y="38" width="27" height="23" rx="8"/><rect B x="67" y="67" width="27" height="23" rx="8"/>"##),
    (&["org.kde.qrca", "view-barcode-qr"], "#cbd5e1", "#64748b", r##"<rect F x="36" y="36" width="24" height="24" rx="7"/><rect B x="68" y="36" width="24" height="24" rx="7"/><rect B x="36" y="68" width="24" height="24" rx="7"/><rect F x="68" y="68" width="10" height="10" rx="3"/><rect F x="82" y="82" width="10" height="10" rx="3"/>"##),
    (&["ark", "org.gnome.FileRoller", "file-roller", "package-x-generic"], "#fde68a", "#d97706", r##"<path B d="M38 54H90V84a8 8 0 0 1-8 8H46a8 8 0 0 1-8-8Z"/><rect F x="34" y="38" width="60" height="17" rx="7"/><path L stroke-width="6" d="M57 68H71"/>"##),
    (&["office-calendar", "org.gnome.Calendar", "merkuro-calendar"], "#fda4af", "#f43f5e", r##"<rect B x="36" y="40" width="56" height="52" rx="11"/><path F d="M36 54V51a11 11 0 0 1 11-11H81a11 11 0 0 1 11 11V54Z"/><circle F cx="52" cy="70" r="5"/><circle F cx="70" cy="70" r="5"/>"##),
    (&["glassisle"], "#93c5fd", "#6d5dfc", r##"<rect B x="34" y="70" width="60" height="20" rx="10"/><rect F x="46" y="38" width="36" height="18" rx="9"/>"##),
];
/// Where a sign goes by the name of its program, and not by that of its icon.
const BY_ID: &[(&str, &str)] = &[("firmware-updater_firmware-updater", "firmware-updater"), ("glassisle", "glassisle"), ("btop", "btop"), ("htop", "htop")];

fn pebble(dark: bool) -> (&'static str, &'static str, &'static str, &'static str) {
    // From above to below, and the light on its edge.
    if dark {
        ("#34373f", "#1b1d22", "#ffffff", ".30")
    } else {
        ("#ffffff", "#e9ecf2", "#0b1020", ".10")
    }
}
fn svg(first: &str, second: &str, sign: &str, dark: bool) -> String {
    let (top, end, edge, light) = pebble(dark);
    let sign = sign.replace(" B ", r#" fill="url(#s)" opacity=".55" "#).replace(" F ", r#" fill="url(#s)" "#);
    let line = |own: bool| format!(r#" fill="none" stroke="url(#s)" stroke-linecap="round" stroke-linejoin="round"{}"#, if own { "" } else { r#" stroke-width="7.5""# });
    let sign: String = sign.split_inclusive('>').map(|t| t.replacen(" L", &line(t.contains("stroke-width")), 1)).collect();
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><defs><linearGradient id="p" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{end}"/></linearGradient><linearGradient id="s" gradientUnits="userSpaceOnUse" x1="36" y1="32" x2="92" y2="96"><stop offset="0" stop-color="{first}"/><stop offset="1" stop-color="{second}"/></linearGradient><linearGradient id="e" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{edge}" stop-opacity="{light}"/><stop offset="1" stop-color="{edge}" stop-opacity=".08"/></linearGradient></defs><rect x="4" y="4" width="120" height="120" rx="42" fill="url(#p)"/><rect x="5" y="5" width="118" height="118" rx="41" fill="none" stroke="url(#e)" stroke-width="2"/><g transform="translate(64 64) scale(1.42) translate(-64 -64)">{sign}</g></svg>"##
    )
}
/// The own sign of a program: by its id, or by the name of its icon.
pub fn sign(id: &str, icon: &str, size: u32) -> Option<Pixels> {
    let icon = BY_ID.iter().find(|b| b.0 == id).map_or(icon, |b| b.1);
    let (_, a, b, s) = SIGNS.iter().find(|s| s.0.contains(&icon))?;
    crate::image::svg_text(svg(a, b, s, DARK.load(Relaxed)).as_bytes(), size)
}
/// What is the sign of somebody else, on the pebble.
pub fn on_pebble(own: &Pixels, full: f32, size: u32) -> Option<Pixels> {
    let mut out = crate::image::svg_text(svg("#000", "#000", "", DARK.load(Relaxed)).as_bytes(), size)?;
    // What fills its square already becomes a pebble itself; everything else lies on one.
    let whole = full > 0.8 && [0.04, 0.96].iter().all(|a| {
        [0.22, 0.78].iter().all(|b| {
            let solid = |x: f32, y: f32| own.bgra[((y * own.h as f32) as usize * own.w as usize + (x * own.w as f32) as usize) * 4 + 3] > 200;
            solid(*a, *b) && solid(*b, *a)
        })
    });
    let side = size as f32 * if whole { 0.9375 } else { 0.8 };
    let from = (size as f32 - side) / 2.0;
    let (w, h) = (own.w as f32, own.h as f32);
    let k = w.max(h) / side;
    let at = |x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= own.w as i32 || y >= own.h as i32 {
            return [0.0; 4];
        }
        let i = (y as usize * own.w as usize + x as usize) * 4;
        std::array::from_fn(|n| f32::from(own.bgra[i + n]))
    };
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let (px, py) = ((x as f32 + 0.5 - from) * k - (w.max(h) - w) / 2.0 - 0.5, (y as f32 + 0.5 - from) * k - (w.max(h) - h) / 2.0 - 0.5);
            let (fx, fy) = (px.floor(), py.floor());
            let (dx, dy) = (px - fx, py - fy);
            let (a, b, c, d) = (at(fx as i32, fy as i32), at(fx as i32 + 1, fy as i32), at(fx as i32, fy as i32 + 1), at(fx as i32 + 1, fy as i32 + 1));
            // Never more than the pebble there is.
            let room = f32::from(out.bgra[i + 3]) / 255.0;
            let s: [f32; 4] = std::array::from_fn(|n| ((a[n] * (1.0 - dx) + b[n] * dx) * (1.0 - dy) + (c[n] * (1.0 - dx) + d[n] * dx) * dy) * room);
            for n in 0..4 {
                out.bgra[i + n] = (s[n] + f32::from(out.bgra[i + n]) * (1.0 - s[3] / 255.0)).round().min(255.0) as u8;
            }
        }
    }
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_sign_can_be_drawn() {
        let empty = crate::image::svg_text(svg("#000", "#000", "", true).as_bytes(), 64).unwrap();
        for (names, ..) in SIGNS {
            let p = sign("", names[0], 64).unwrap_or_else(|| panic!("{names:?}"));
            assert!(p.bgra != empty.bgra, "{names:?}");
        }
        let all: Vec<_> = SIGNS.iter().flat_map(|s| s.0).collect();
        assert_eq!(all.len(), all.iter().collect::<std::collections::HashSet<_>>().len(), "one sign for each name");
        assert!(sign("google-chrome", "google-chrome", 64).is_none());
    }
}
