//! Utility: where Windows has the icons of the desktop, and how far apart. A folder of ours is as large as one of them and lies
//! in the same grid. Explorer is asked for it, in its own words; only `make_room` ever moves an icon.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;

/// All in pixels of the desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    /// From one icon to the next.
    pub cell: (i32, i32),
    /// The picture of an icon, on a screen of 96 dpi.
    pub icon: i32,
    /// Windows closes gaps by itself: nothing of ours can lie between the icons.
    pub auto: bool,
    /// Where each icon is, by the path it stands for.
    pub icons: Vec<(String, (i32, i32))>,
}

/// The view of the desktop, and what turns its places into those of the screen.
fn view() -> Result<(IFolderView2, (i32, i32))> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let at = VARIANT::from(CSIDL_DESKTOP as i32);
        let desktop = windows.FindWindowSW(&at, &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let list = crate::deskicons::list().ok_or(Error::from(E_FAIL))?;
        let mut p = POINT::default();
        let _ = ClientToScreen(list, &mut p);
        Ok((view.cast()?, (p.x, p.y)))
    }
}
pub fn read() -> Option<Grid> {
    unsafe {
        let (v, from) = view().ok()?;
        let mut cell = POINT::default();
        v.GetSpacing(&mut cell).ok()?;
        let (mut mode, mut icon) = (FOLDERVIEWMODE::default(), 0);
        v.GetViewModeAndIconSize(&mut mode, &mut icon).ok()?;
        let auto = v.GetCurrentFolderFlags().is_ok_and(|f| f & FWF_AUTOARRANGE.0 as u32 != 0);
        let folder: IShellFolder = v.GetFolder().ok()?;
        let mut icons = vec![];
        for n in 0..v.ItemCount(SVGIO_ALLVIEW).ok()? {
            let Ok(id) = v.Item(n) else { continue };
            let id: *mut ITEMIDLIST = id;
            let at = v.GetItemPosition(id);
            let mut name = STRRET::default();
            let path = folder.GetDisplayNameOf(id, SHGDN_FORPARSING, &mut name).and_then(|()| {
                let mut s = PWSTR::null();
                StrRetToStrW(&mut name, Some(id), &mut s)?;
                Ok(crate::util::take(s))
            });
            CoTaskMemFree(Some(id as _));
            if let (Ok(p), Ok(path)) = (at, path) {
                icons.push((path, (p.x + from.0, p.y + from.1)));
            }
        }
        Some(Grid { cell: (cell.x, cell.y), icon, auto, icons })
    }
}

/// What lies under a folder of ours goes to a free place: Windows puts new icons wherever there is room, and it knows nothing of
/// the folder. `moves`: which icons, by their path, and where their picture goes.
pub fn make_room(moves: &[(String, (i32, i32))]) {
    let Ok((v, from)) = view() else { return };
    unsafe {
        let Ok(folder) = v.GetFolder::<IShellFolder>() else { return };
        for (path, to) in moves {
            let mut id = std::ptr::null_mut();
            let name = path.rsplit('\\').next().unwrap_or(path);
            if folder.ParseDisplayName(HWND::default(), None, &HSTRING::from(name), None, &mut id, std::ptr::null_mut()).is_ok() {
                let at = POINT { x: to.0 - from.0, y: to.1 - from.1 };
                let _ = v.SelectAndPositionItems(1, &(id as *const ITEMIDLIST), Some(&at), SVSI_POSITIONITEM.0 as u32);
                CoTaskMemFree(Some(id as _));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Only looks.
    #[test]
    #[ignore = "needs a desktop with icons"]
    fn the_desktop_tells_where_its_icons_are() {
        let g = read().unwrap();
        eprintln!("cell {:?} icon {} auto {}", g.cell, g.icon, g.auto);
        for (p, at) in &g.icons {
            eprintln!("{at:?} mod {:?} .{}", (at.0.rem_euclid(g.cell.0), at.1.rem_euclid(g.cell.1)), p.rsplit('.').next().unwrap_or_default().chars().take(6).collect::<String>());
        }
        assert!(g.cell.0 > 20 && g.icon > 8);
    }
}
