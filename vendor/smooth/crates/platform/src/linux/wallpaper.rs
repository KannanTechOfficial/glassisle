use crate::image::{self, Pixels};

pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
}

/// Plasma names a file, or a folder with the same picture in several sizes, and often another one for the dark.
pub fn whole(n: &str) -> String {
    let n = n.strip_prefix("file://").unwrap_or(n).to_string();
    let d = std::path::Path::new(&n);
    if !d.is_dir() {
        return n;
    }
    let largest = |sub: &str| {
        let files = std::fs::read_dir(d.join("contents").join(sub)).ok()?.flatten().map(|e| e.path());
        files.max_by_key(|p| p.file_stem().and_then(|s| s.to_string_lossy().split('x').next()?.parse::<u32>().ok()).unwrap_or(0))
    };
    let dark = crate::util::system_look().dark.then(|| largest("images_dark")).flatten();
    dark.or_else(|| largest("images")).map_or(n.clone(), |p| p.to_string_lossy().into_owned())
}
/// The first picture Plasma was given.
pub fn current() -> Picture {
    let all = std::fs::read_to_string(crate::util::config_dir().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    let named = all.lines().find_map(|l| l.strip_prefix("Image=")).map(whole);
    named.filter(|n| std::path::Path::new(n).is_file()).map_or(Picture::Colour(20, 22, 30), Picture::File)
}

/// The desktop at `w`×`h`, cropped the way the screen is filled.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => laid(&i, w, h, fill()),
            Err(_) => plain(20, 22, 30),
        },
    }
}
/// How Plasma lays it on the screen: 0 stretched, 1 whole, 2 filled, 3 to 5 in tiles, 6 as large as it is.
fn fill() -> u32 {
    let all = std::fs::read_to_string(crate::util::config_dir().join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default();
    // In the same group as the picture.
    all.split("\n[").find(|g| g.contains("\nImage=")).and_then(|g| g.lines().find_map(|l| l.strip_prefix("FillMode=")?.trim().parse().ok())).unwrap_or(2)
}
fn laid(i: &Pixels, w: u32, h: u32, how: u32) -> Pixels {
    if how != 0 && how != 1 || i.w == 0 || i.h == 0 {
        return crop(i, w, h);
    }
    let k = (w as f32 / i.w as f32).min(h as f32 / i.h as f32);
    let (tw, th) = if how == 0 { (w, h) } else { (((i.w as f32 * k) as u32).clamp(1, w), ((i.h as f32 * k) as u32).clamp(1, h)) };
    let (x, y) = ((w - tw) / 2, (h - th) / 2);
    let mut out = [0u8, 0, 0, 255].repeat((w * h) as usize);
    for r in 0..th {
        for c in 0..tw {
            let from = ((r * i.h / th) * i.w + c * i.w / tw) as usize * 4;
            let to = ((y + r) * w + x + c) as usize * 4;
            out[to..to + 4].copy_from_slice(&i.bgra[from..from + 4]);
        }
    }
    Pixels { w, h, bgra: out }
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

/// On all screens. Plasma writes it down a little later.
pub fn set(path: &str) -> bool {
    super::run::tell("plasma-apply-wallpaperimage", &[path])
}
/// Tells when there is another one, or when Plasma has gone from light to dark.
pub fn watch(post: crate::Post<()>) {
    std::thread::spawn(move || {
        let name = || (if let Picture::File(f) = current() { f } else { String::new() }, crate::util::system_look());
        let mut was = name();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = name();
            if now != was {
                was = now;
                post(());
            }
        }
    });
}
