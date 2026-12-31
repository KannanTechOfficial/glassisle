//! Still pictures of windows, as KWin takes them for its own programs. It only does so for programs whose `.desktop` file asks for
//! it, with `X-KDE-DBUS-Restricted-Interfaces`.
use crate::image::Pixels;
use std::collections::HashMap;
use std::io::Read;
use zbus::blocking::Connection;
use zbus::zvariant::{Fd, OwnedValue, Value};

/// So much of it is kept at most, in each direction: for a preview, and for the switchers with a depth.
pub const MOST: u32 = 560;
pub const LARGE: u32 = 1200;

/// What it is asked through.
pub fn bus() -> Option<Connection> {
    Connection::session().ok()
}
/// The picture of a window by what KWin calls it. Waits for it. A window that is put away has none.
pub fn window(c: &Connection, uuid: &str, most: u32) -> Option<Pixels> {
    let (mut from, to) = std::io::pipe().ok()?;
    let options: HashMap<&str, Value> = [("include-decoration", true), ("include-shadow", false), ("include-cursor", false), ("native-resolution", false)].map(|(k, v)| (k, Value::from(v))).into();
    // It has to be read meanwhile: a pipe does not hold a whole picture.
    let read = std::thread::spawn(move || {
        let mut all = vec![];
        from.read_to_end(&mut all).map(|_| all)
    });
    let said = c.call_method(Some("org.kde.KWin"), "/org/kde/KWin/ScreenShot2", Some("org.kde.KWin.ScreenShot2"), "CaptureWindow", &(uuid, options, Fd::from(&to)));
    drop(to);
    let all = read.join().ok()?.ok()?;
    let body = said.ok()?;
    let body = body.body();
    let about: HashMap<String, OwnedValue> = body.deserialize().ok()?;
    let of = |k: &str| u32::try_from(about.get(k)?).ok();
    small(&all, of("width")?, of("height")?, of("stride")?, most)
}
/// Every dot is the middle of those it stands for. BGRA, as it comes.
fn small(all: &[u8], w: u32, h: u32, line: u32, most: u32) -> Option<Pixels> {
    if w == 0 || h == 0 || line < w * 4 || all.len() < (line as usize).checked_mul(h as usize)? {
        return None;
    }
    let by = w.max(h).div_ceil(most).max(1);
    let (tw, th) = ((w / by).max(1), (h / by).max(1));
    let mut bgra = Vec::with_capacity((tw * th * 4) as usize);
    for y in 0..th {
        for x in 0..tw {
            let mut sum = [0_u32; 4];
            let mut n = 0;
            for yy in (y * by..(y + 1) * by).take_while(|v| *v < h) {
                for xx in (x * by..(x + 1) * by).take_while(|v| *v < w) {
                    let at = yy as usize * line as usize + xx as usize * 4;
                    (0..4).for_each(|i| sum[i] += u32::from(all[at + i]));
                    n += 1;
                }
            }
            bgra.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Some(Pixels { w: tw, h: th, bgra })
}
#[cfg(test)]
#[test]
fn a_large_picture_gets_smaller() {
    let (w, h) = (1200, 600);
    let p = small(&vec![200; w * h * 4 + h * 8], w as u32, h as u32, w as u32 * 4 + 8, MOST).expect("it fits");
    assert_eq!((p.w, p.h, p.bgra.len(), p.bgra[0]), (400, 200, 400 * 200 * 4, 200));
    assert!(small(&[0; 10], 4, 4, 16, MOST).is_none());
}
