use crate::image::{self, Pixels};

pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}

/// The first picture Plasma was given.
pub fn current() -> Picture {
    let all = std::fs::read_to_string(crate::util::config_dir().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let named = all.lines().find_map(|l| l.strip_prefix("Image=")).map(|n| n.strip_prefix("file://").unwrap_or(n).to_string());
    named.filter(|n| std::path::Path::new(n).is_file()).map_or(Picture::Colour(20, 22, 30), Picture::File)
}

/// The desktop at `w`×`h`, cropped the way the screen is filled.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            Err(_) => plain(20, 22, 30),
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

/// Pictures to choose from: next to the current one, and those that come with Plasma.
pub fn choices(max: usize) -> Vec<String> {
    let picture = |p: &std::path::Path| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "webp"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let read = |d: &std::path::Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut out: Vec<String> = vec![];
    if let Picture::File(f) = current() {
        let near = std::path::Path::new(&f).parent().map(read).unwrap_or_default();
        out.extend(near.iter().filter(|p| picture(p)).map(|p| p.to_string_lossy().into_owned()));
    }
    for d in read(std::path::Path::new("/usr/share/wallpapers")) {
        // The largest one of each.
        let all = read(&d.join("contents/images"));
        let wide = |p: &std::path::PathBuf| p.file_stem().and_then(|s| s.to_string_lossy().split('x').next()?.parse::<u32>().ok()).unwrap_or(0);
        out.extend(all.iter().filter(|p| picture(p)).max_by_key(|p| wide(p)).map(|p| p.to_string_lossy().into_owned()));
    }
    out.truncate(max);
    out
}
