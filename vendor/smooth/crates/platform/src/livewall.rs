//! Utility: wallpapers that move, such as those of Wallpaper Engine and Lively. Windows knows nothing of them: they put a
//! window of their own behind the icons of the desktop, and the picture that is set in Windows lies unseen below it. So
//! what is there is taken from that window, as it is at this moment. Where that gives nothing, Wallpaper Engine says in its
//! settings what it shows on which screen.
use crate::image::{self, Pixels};
use crate::util::{hwnd, id, process_path};
use crate::wins::{class, is_shell, pid};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(h: HWND, dc: HDC, flags: u32) -> BOOL;
}
/// Also what a program draws with the graphics card.
const PW_RENDERFULLCONTENT: u32 = 2;

type Box4 = (i32, i32, i32, i32);

fn children(h: HWND) -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut out: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(add), LPARAM(&mut out as *mut _ as isize));
    }
    out
}
fn place(h: HWND) -> Option<Box4> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    let (w, high) = (r.right - r.left, r.bottom - r.top);
    // A wallpaper, and nothing small that some program keeps there.
    (unsafe { IsWindowVisible(h) }.as_bool() && w >= 480 && high >= 320).then_some((r.left, r.top, w, high))
}

/// The windows with a moving wallpaper in them: of the program itself, and the one of Explorer around it.
fn hosts() -> Vec<(HWND, Box4)> {
    let mut tops: Vec<HWND> = vec![];
    unsafe {
        tops.extend(FindWindowW(w!("Progman"), None).ok());
        let mut last = None;
        // Before Windows 11 24H2 they are beside it.
        while let Ok(h) = FindWindowExW(None, last, w!("WorkerW"), None) {
            if IsWindowVisible(h).as_bool() {
                tops.push(h);
            }
            last = Some(h);
            if tops.len() > 64 {
                break;
            }
        }
    }
    let mut out: Vec<(HWND, Box4)> = vec![];
    for top in tops {
        for h in children(top) {
            if is_shell(pid(h)) {
                continue;
            }
            // Only the outermost window of the program.
            let Ok(parent) = (unsafe { GetParent(h) }) else { continue };
            let Some(at) = place(h).filter(|_| is_shell(pid(parent))) else { continue };
            out.push((h, at));
            // Some draw into a window that only the one around it can give a picture of.
            if class(parent) == "WorkerW" && !out.iter().any(|o| o.0 == parent) {
                out.extend(place(parent).map(|at| (parent, at)));
            }
        }
    }
    out
}

fn picture(h: HWND, (w, high): (i32, i32)) -> Option<Pixels> {
    unsafe {
        if IsHungAppWindow(h).as_bool() || w <= 0 || high <= 0 || w as usize * high as usize > image::MOST_PIXELS / 2 {
            return None;
        }
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut out = None;
        if let Ok(b) = &made {
            let old = SelectObject(dc, (*b).into());
            if PrintWindow(h, dc, PW_RENDERFULLCONTENT).as_bool() {
                let _ = GdiFlush();
                let mut bgra = std::slice::from_raw_parts(bits as *const u8, (w * high * 4) as usize).to_vec();
                bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                out = Some(Pixels { w: w as u32, h: high as u32, bgra });
            }
            SelectObject(dc, old);
            let _ = DeleteObject((*b).into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}
/// Nothing but black is what a window gives that cannot be asked, and what a wallpaper is while it loads.
fn empty(p: &Pixels) -> bool {
    let step = (p.bgra.len() / 4 / 4096).max(1);
    p.bgra.as_chunks::<4>().0.iter().step_by(step).all(|p| p[0].max(p[1]).max(p[2]) < 4)
}
/// The part of a picture of the window `at` that lies on `screen`, if that has nearly all of it.
fn part(p: &Pixels, at: Box4, screen: Box4) -> Option<Pixels> {
    let (l, t) = (screen.0.max(at.0), screen.1.max(at.1));
    let (r, b) = ((screen.0 + screen.2).min(at.0 + at.2), (screen.1 + screen.3).min(at.1 + at.3));
    let (w, h) = (r - l, b - t);
    if w <= 0 || h <= 0 || (w as i64 * h as i64) * 10 < screen.2 as i64 * screen.3 as i64 * 9 {
        return None;
    }
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let from = (((t - at.1 + y) as usize) * p.w as usize + (l - at.0) as usize) * 4;
        bgra.extend_from_slice(p.bgra.get(from..from + w as usize * 4)?);
    }
    Some(Pixels { w: w as u32, h: h as u32, bgra })
}

/// What lies behind the icons at this moment, for as many screens as are asked about.
#[derive(Default)]
pub struct Live {
    windows: Vec<(HWND, Box4, Option<Option<Pixels>>)>,
    engine: Option<Option<Engine>>,
}
impl Live {
    pub fn new() -> Live {
        Live { windows: hosts().into_iter().map(|(h, at)| (h, at, None)).collect(), engine: None }
    }
    /// The screen `x, y, w, h` in its own size, or smaller. `None`: the picture of Windows is what is to be seen there.
    pub fn on(&mut self, screen: Box4) -> Option<Pixels> {
        for (h, at, p) in &mut self.windows {
            if part_of(*at, screen) {
                let p = p.get_or_insert_with(|| picture(*h, (at.2, at.3)).filter(|p| !empty(p)));
                if let Some(p) = p.as_ref().and_then(|p| part(p, *at, screen)).filter(|p| !empty(p)) {
                    return Some(p);
                }
            }
        }
        if self.windows.is_empty() {
            return None;
        }
        // It is there, but does not let anybody look.
        let file = self.engine.get_or_insert_with(Engine::find).as_ref()?.shows(screen)?;
        image::load(&file.to_string_lossy(), 1920).ok()
    }
    pub fn there(&self) -> bool {
        !self.windows.is_empty()
    }
}
fn part_of(at: Box4, screen: Box4) -> bool {
    at.0 < screen.0 + screen.2 && at.0 + at.2 > screen.0 && at.1 < screen.1 + screen.3 && at.1 + at.3 > screen.1
}
/// So much of what is shown as it takes to see that it has become something else.
pub fn glance() -> Option<Vec<u8>> {
    let mut l = Live::new();
    let all = crate::util::monitors();
    let seen: Vec<u8> = all.iter().filter_map(|m| l.on((m.x, m.y, m.w, m.h))).flat_map(|p| p.shrink(12, 7).bgra).collect();
    l.there().then_some(seen)
}
/// Is that another picture, or did only something in it move?
pub fn another(was: &[u8], is: &[u8]) -> bool {
    was.len() != is.len() || !is.is_empty() && was.iter().zip(is).map(|(a, b)| a.abs_diff(*b) as usize).sum::<usize>() / is.len() >= 7
}
/// Which windows they are. Costs next to nothing.
pub fn who() -> Vec<isize> {
    hosts().into_iter().map(|h| id(h.0)).collect()
}
pub fn exists(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}

/// Wallpaper Engine, by its settings.
struct Engine {
    config: serde_json::Value,
}
impl Engine {
    fn find() -> Option<Engine> {
        let dir = running(&["wallpaper64.exe", "wallpaper32.exe"])?.parent()?.to_path_buf();
        let text = std::fs::read_to_string(dir.join("config.json")).ok()?;
        Some(Engine { config: serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()? })
    }
    /// A still picture of what it has on that screen.
    fn shows(&self, screen: Box4) -> Option<PathBuf> {
        let names = crate::wallpaper::name_at(screen.0 + screen.2 / 2, screen.1 + screen.3 / 2);
        still(Path::new(&chosen(&self.config, &names?)?))
    }
}
/// The file chosen for a screen, by the name Windows has for it. Older settings only count the screens.
fn chosen(config: &serde_json::Value, screen: &str) -> Option<String> {
    let screen = screen.replace('\\', "/").to_lowercase();
    config.as_object()?.values().find_map(|user| {
        let general = user.get("general")?;
        let all = general.get("wallpaperconfig")?.get("selectedwallpapers")?.as_object()?;
        let number = general.get("user").and_then(|u| u.get("monitormap")).and_then(|m| m.as_object()).and_then(|m| m.iter().find(|(k, _)| k.to_lowercase() == screen)?.1.get("location")?.as_u64());
        let by_number = number.map(|n| format!("monitor{n}"));
        let one = all.iter().find(|(k, _)| k.to_lowercase() == screen || Some(k.to_lowercase()) == by_number).map(|e| e.1);
        // One for all of them.
        let one = one.or_else(|| all.values().next().filter(|_| all.len() == 1))?;
        Some(one.get("file")?.as_str()?.replace('/', "\\"))
    })
}
/// The picture that comes with a wallpaper, or the wallpaper itself if that is one.
fn still(file: &Path) -> Option<PathBuf> {
    let is = |p: &Path, kinds: &[&str]| p.extension().is_some_and(|e| kinds.contains(&e.to_string_lossy().to_lowercase().as_str())) && p.is_file();
    if is(file, &["jpg", "jpeg", "png", "bmp", "webp"]) {
        return Some(file.to_path_buf());
    }
    let dir = file.parent()?;
    let named = || {
        let v: serde_json::Value = serde_json::from_str(std::fs::read_to_string(dir.join("project.json")).ok()?.trim_start_matches('\u{feff}')).ok()?;
        // Only a file beside it, whatever is written there.
        Some(dir.join(Path::new(v.get("preview")?.as_str()?).file_name()?))
    };
    let usual = ["preview.jpg", "preview.png", "preview.gif"].map(|n| dir.join(n));
    named().into_iter().chain(usual).find(|p| is(p, &["jpg", "jpeg", "png", "gif", "webp"]))
}
/// Where a program is that runs now.
fn running(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|n| running_as(n)).and_then(process_path).map(PathBuf::from)
}
/// The number of a program that runs now, by its name in small letters.
pub fn running_as(wanted: &str) -> Option<u32> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more && found.is_none() {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase();
            if name == wanted {
                found = Some(e.th32ProcessID);
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide() -> Pixels {
        // Two screens side by side: the left one red, the right one blue.
        let line: Vec<u8> = (0..20).flat_map(|x| if x < 10 { [0, 0, 200, 255] } else { [200, 0, 0, 255] }).collect();
        Pixels { w: 20, h: 6, bgra: line.repeat(6) }
    }
    #[test]
    fn every_screen_gets_its_own_part() {
        let at = (-10, 0, 20, 6);
        let left = part(&wide(), at, (-10, 0, 10, 6)).unwrap();
        let right = part(&wide(), at, (0, 0, 10, 6)).unwrap();
        assert_eq!((left.w, left.h, &left.bgra[..4], &right.bgra[..4]), (10, 6, &[0, 0, 200, 255][..], &[200, 0, 0, 255][..]));
        assert!(part(&wide(), at, (5, 0, 10, 6)).is_none(), "half of a screen is not enough");
        assert!(!part_of(at, (10, 0, 10, 6)) && part_of(at, (9, 0, 10, 6)));
    }
    #[test]
    fn a_black_picture_is_none() {
        assert!(empty(&Pixels { w: 8, h: 8, bgra: [1, 2, 0, 255].repeat(64) }));
        assert!(!empty(&wide()));
    }
    #[test]
    fn what_moves_is_still_the_same_wallpaper() {
        let was = vec![100u8; 336];
        let mut is = was.clone();
        is[..40].fill(130);
        assert!(!another(&was, &is));
        assert!(another(&was, &[140; 336]) && another(&was, &[]) && !another(&[], &[]));
    }
    #[test]
    fn wallpaper_engine_says_what_it_shows_where() {
        let of = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        let new = of(
            r#"{"?installdirectory":"E:/x","me":{"general":{"wallpaperconfig":{"selectedwallpapers":{"//?/DISPLAY#AAA#1#{x}":{"file":"E:/w/1/scene.pkg"},"//?/DISPLAY#BBB#2#{x}":{"file":"E:/w/2/a.mp4"}}}}}}"#,
        );
        assert_eq!(chosen(&new, r"\\?\DISPLAY#bbb#2#{x}").as_deref(), Some(r"E:\w\2\a.mp4"));
        assert_eq!(chosen(&new, r"\\?\DISPLAY#CCC#3#{x}"), None, "two others are no answer");
        let old =
            of(r#"{"me":{"general":{"user":{"monitormap":{"//?/DISPLAY#AAA#1#{x}":{"location":1}}},"wallpaperconfig":{"selectedwallpapers":{"Monitor0":{"file":"a"},"Monitor1":{"file":"b"}}}}}}"#);
        assert_eq!(chosen(&old, r"\\?\DISPLAY#AAA#1#{x}").as_deref(), Some("b"));
        let one = of(r#"{"me":{"general":{"wallpaperconfig":{"selectedwallpapers":{"Monitor0":{"file":"a"}}}}}}"#);
        assert_eq!(chosen(&one, "?").as_deref(), Some("a"));
        for odd in ["{}", "[]", r#"{"me":{"general":{"user":{}}}}"#, r#"{"me":{"general":{"wallpaperconfig":{"selectedwallpapers":{}}}}}"#] {
            assert_eq!(chosen(&of(odd), "?"), None);
        }
    }
    #[test]
    fn a_still_picture_lies_beside_the_wallpaper() {
        let dir = std::env::temp_dir().join(format!("smooth-livewall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let film = dir.join("a.mp4");
        assert_eq!(still(&film), None);
        std::fs::write(dir.join("preview.gif"), "x").unwrap();
        assert_eq!(still(&film), Some(dir.join("preview.gif")));
        std::fs::write(dir.join("mine.jpg"), "x").unwrap();
        std::fs::write(dir.join("project.json"), r#"{"preview":"..\\..\\mine.jpg"}"#).unwrap();
        assert_eq!(still(&film), Some(dir.join("mine.jpg")), "never one from elsewhere");
        assert_eq!(still(&dir.join("mine.jpg")), Some(dir.join("mine.jpg")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
