// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Size, place and turn of every screen. A change that leaves the screen dark
//! goes back by itself.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Gdi::{
    CDS_NORESET, CDS_SET_PRIMARY, CDS_TEST, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_PRIMARY_DEVICE,
    DISPLAY_DEVICEW, DM_DISPLAYFREQUENCY, DM_DISPLAYORIENTATION, DM_PELSHEIGHT, DM_PELSWIDTH,
    DM_POSITION, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW,
};

use super::tools::{from_wide, wide};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section, trial};

const TURNS: [(&str, &str); 4] = [
    ("0", "Not turned"),
    ("1", "To the left"),
    ("2", "Upside down"),
    ("3", "To the right"),
];

struct Screen {
    /// `\\.\DISPLAY1`
    device: String,
    name: String,
    primary: bool,
    now: DEVMODEW,
}

fn empty() -> DEVMODEW {
    DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    }
}
fn mode(device: &str, which: u32) -> Option<DEVMODEW> {
    let (device, mut found) = (wide(device), empty());
    // SAFETY: the structure knows its size, the text outlives the call.
    let ok = unsafe { EnumDisplaySettingsW(device.as_ptr(), which, &raw mut found) };
    (ok != 0).then_some(found)
}
fn device(of: Option<&str>, n: u32) -> Option<DISPLAY_DEVICEW> {
    let of = of.map(wide);
    let mut found = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: as above.
    let ok = unsafe {
        EnumDisplayDevicesW(
            of.as_ref().map_or(null(), |t| t.as_ptr()),
            n,
            &raw mut found,
            0,
        )
    };
    (ok != 0).then_some(found)
}

fn screens() -> Vec<Screen> {
    (0..)
        .map_while(|n| device(None, n))
        .filter(|d| d.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0)
        .filter_map(|d| {
            let id = from_wide(&d.DeviceName);
            let monitor = device(Some(&id), 0).map(|m| from_wide(&m.DeviceString));
            Some(Screen {
                now: mode(&id, ENUM_CURRENT_SETTINGS)?,
                name: monitor
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| id.trim_start_matches(r"\\.\").to_owned()),
                primary: d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
                device: id,
            })
        })
        .collect()
}

fn size(m: &DEVMODEW) -> (u32, u32) {
    (m.dmPelsWidth, m.dmPelsHeight)
}
fn turn(m: &DEVMODEW) -> u32 {
    // SAFETY: for a display this side of the union counts.
    unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation }
}
fn place(m: &DEVMODEW) -> (i32, i32) {
    // SAFETY: as above.
    let at = unsafe { m.Anonymous1.Anonymous2.dmPosition };
    (at.x, at.y)
}
fn put(m: &mut DEVMODEW, (x, y): (i32, i32)) {
    m.Anonymous1.Anonymous2.dmPosition.x = x;
    m.Anonymous1.Anonymous2.dmPosition.y = y;
    m.dmFields |= DM_POSITION;
}

/// The sizes and rates it can do now, the largest first, each once.
fn modes(screen: &Screen) -> Vec<(u32, u32, u32)> {
    let all = (0..).map_while(|n| mode(&screen.device, n));
    let mut all: Vec<_> = all
        .filter(|m| m.dmBitsPerPel >= 32)
        .map(|m| (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency))
        .collect();
    all.sort_by_key(|(w, h, hz)| std::cmp::Reverse((w * h, *w, *hz)));
    all.dedup();
    all
}

pub fn page() -> Result<Page, String> {
    let all = screens();
    if all.is_empty() {
        return Err("No screen was found".to_owned());
    }
    let mut sections: Vec<Section> = trial::section().into_iter().collect();
    let first = all.iter().find(|s| s.primary);
    for s in &all {
        let id = |what: &str| format!("{what}:{}", s.device);
        let (now, can) = (size(&s.now), modes(s));
        let mut sizes: Vec<_> = can.iter().map(|m| (m.0, m.1)).collect();
        sizes.dedup();
        let named = |(w, h): (u32, u32)| (format!("{w}x{h}"), format!("{w} × {h}"));
        let rates = can
            .iter()
            .filter(|m| (m.0, m.1) == now)
            .map(|m| (m.2.to_string(), format!("{} Hz", m.2)));
        let mut rows = vec![
            Row::choice(
                id("size"),
                "Resolution",
                named(now).0,
                sizes.into_iter().map(named),
            ),
            Row::choice(
                id("rate"),
                "Refresh rate",
                s.now.dmDisplayFrequency.to_string(),
                rates,
            ),
            Row::choice(id("turn"), "Turned", turn(&s.now).to_string(), TURNS),
        ];
        if all.len() > 1 {
            rows.insert(0, Row::switch(id("first"), "Main screen", s.primary));
        }
        if let Some(f) = first.filter(|_| !s.primary) {
            let sides = [
                ("right", "Right of the main one"),
                ("left", "Left of it"),
                ("above", "Above it"),
                ("below", "Below it"),
            ];
            rows.push(Row::choice(
                id("side"),
                "Place",
                side(&f.now, &s.now),
                sides,
            ));
        }
        sections.push(Section::new(&s.name, rows));
    }
    Ok(Page {
        sections,
        live: trial::runs(),
    })
}

/// The main one is always at 0, 0.
fn side(first: &DEVMODEW, other: &DEVMODEW) -> &'static str {
    let ((x, y), (w, h)) = (place(other), size(first));
    match () {
        () if x >= w.cast_signed() => "right",
        () if y >= h.cast_signed() => "below",
        () if x + size(other).0.cast_signed() <= 0 => "left",
        () => "above",
    }
}
fn beside(first: (u32, u32), other: (u32, u32), side: &str) -> (i32, i32) {
    match side {
        "left" => (-other.0.cast_signed(), 0),
        "above" => (0, -other.1.cast_signed()),
        "below" => (0, first.1.cast_signed()),
        _ => (first.0.cast_signed(), 0),
    }
}

/// Sets several screens in one go. The first of a pair says which is the main one.
fn apply(wishes: &[(String, DEVMODEW, bool)]) -> Result<(), String> {
    // SAFETY: the texts and structures outlive the calls.
    unsafe {
        for (device, wish, _) in wishes {
            let device = wide(device);
            if ChangeDisplaySettingsExW(device.as_ptr(), wish, null_mut(), CDS_TEST, null())
                != DISP_CHANGE_SUCCESSFUL
            {
                return Err("The screen cannot do that".to_owned());
            }
        }
        for (device, wish, primary) in wishes {
            let device = wide(device);
            let how = CDS_UPDATEREGISTRY | CDS_NORESET | if *primary { CDS_SET_PRIMARY } else { 0 };
            ChangeDisplaySettingsExW(device.as_ptr(), wish, null_mut(), how, null());
        }
        if ChangeDisplaySettingsExW(null(), null(), null_mut(), 0, null()) != DISP_CHANGE_SUCCESSFUL
        {
            return Err("Windows could not change the screens".to_owned());
        }
    }
    Ok(())
}

pub fn act(what: &Use) -> Done {
    if what.row == "trial" {
        trial::answer(what.action)?;
        return done();
    }
    let all = screens();
    let Some((kind, id)) = what.row.split_once(':') else {
        return unknown();
    };
    let Some(s) = all.iter().find(|s| s.device == id) else {
        return unknown();
    };
    let whole =
        DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION | DM_POSITION;
    let before: Vec<_> = all
        .iter()
        .map(|s| {
            let mut mode = s.now;
            mode.dmFields = whole;
            (s.device.clone(), mode, s.primary)
        })
        .collect();
    let mut wish = s.now;
    let one = |wish: DEVMODEW| vec![(s.device.clone(), wish, false)];
    let wishes = match kind {
        "size" => {
            let best = modes(s)
                .into_iter()
                .find(|m| format!("{}x{}", m.0, m.1) == what.value);
            let Some((w, h, hz)) = best else {
                return unknown();
            };
            (wish.dmPelsWidth, wish.dmPelsHeight, wish.dmDisplayFrequency) = (w, h, hz);
            wish.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
            one(wish)
        }
        "rate" => {
            wish.dmDisplayFrequency = what.number()? as u32;
            wish.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
            one(wish)
        }
        "turn" => {
            let to = (what.number()? as u32).min(3);
            // Upright and lying change their sides.
            if (to + turn(&wish)) % 2 == 1 {
                (wish.dmPelsWidth, wish.dmPelsHeight) = (wish.dmPelsHeight, wish.dmPelsWidth);
            }
            wish.Anonymous1.Anonymous2.dmDisplayOrientation = to;
            wish.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
            one(wish)
        }
        "first" if s.primary => return done(),
        "first" => {
            // The main one is at 0, 0, so all of them move.
            let (x, y) = place(&s.now);
            all.iter()
                .map(|o| {
                    let (mut mode, at) = (o.now, place(&o.now));
                    mode.dmFields = 0;
                    put(&mut mode, (at.0 - x, at.1 - y));
                    (o.device.clone(), mode, o.device == s.device)
                })
                .collect()
        }
        "side" => {
            let Some(first) = all.iter().find(|o| o.primary) else {
                return unknown();
            };
            wish.dmFields = 0;
            put(
                &mut wish,
                beside(size(&first.now), size(&s.now), what.value),
            );
            one(wish)
        }
        _ => return unknown(),
    };
    apply(&wishes)?;
    trial::start(move || apply(&before));
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_found_where_it_was_put() {
        let of = |w: u32, h: u32| {
            let mut mode = empty();
            (mode.dmPelsWidth, mode.dmPelsHeight) = (w, h);
            mode
        };
        let first = of(1920, 1080);
        for wish in ["left", "right", "above", "below"] {
            let mut other = of(2560, 1440);
            let at = beside(size(&first), size(&other), wish);
            put(&mut other, at);
            assert_eq!(side(&first, &other), wish);
        }
    }
}
