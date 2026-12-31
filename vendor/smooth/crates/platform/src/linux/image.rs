use crate::{Error, Result};

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

impl Pixels {
    pub fn rgba(&self) -> Vec<u8> {
        self.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
    }
    /// Shrink by averaging; used for colour extraction and blurring.
    pub fn shrink(&self, w: u32, h: u32) -> Pixels {
        let (w, h) = (w.clamp(1, self.w.max(1)), h.clamp(1, self.h.max(1)));
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let mut s = [0u32; 4];
                for yy in y0..y1 {
                    for p in self.bgra[((yy * self.w + x0) * 4) as usize..((yy * self.w + x1) * 4) as usize].as_chunks::<4>().0 {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                out.extend(s.map(|v| (v / n) as u8));
            }
        }
        Pixels { w, h, bgra: out }
    }
    /// Utility: stronger or paler colours; 1 leaves them as they are.
    pub fn saturate(&mut self, by: f32) {
        for p in self.bgra.as_chunks_mut::<4>().0 {
            let [b, g, r, _] = p.map(|v| v as f32);
            let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            for (v, c) in p.iter_mut().zip([b, g, r]) {
                *v = (grey + (c - grey) * by).clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    /// Three box passes: close to a Gaussian and fast.
    pub fn blur(&mut self, radius: usize) {
        let (w, h) = (self.w as usize, self.h as usize);
        if w == 0 || h == 0 || radius == 0 {
            return;
        }
        let mut tmp = vec![0u8; self.bgra.len()];
        let pass = |src: &[u8], dst: &mut [u8], n: usize, lines: usize, step: usize, line: usize| {
            for l in 0..lines {
                let at = |i: isize| l * line + (i.clamp(0, n as isize - 1) as usize) * step;
                for c in 0..4 {
                    let r = radius as isize;
                    let mut sum: u32 = (-r..=r).map(|i| src[at(i) + c] as u32).sum();
                    for i in 0..n as isize {
                        dst[at(i) + c] = (sum / (2 * r as u32 + 1)) as u8;
                        sum = sum + src[at(i + r + 1) + c] as u32 - src[at(i - r) + c] as u32;
                    }
                }
            }
        };
        for _ in 0..3 {
            pass(&self.bgra, &mut tmp, w, h, 4, w * 4);
            pass(&tmp, &mut self.bgra, h, w, w * 4, 4);
        }
    }
}

fn premultiply(p: &mut Pixels) {
    for q in p.bgra.as_chunks_mut::<4>().0 {
        let a = q[3] as u32;
        for c in &mut q[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
}

fn exchange(p: &Pixels) -> Pixels {
    let mut out = p.clone();
    for q in out.bgra.as_chunks_mut::<4>().0 {
        let (most, least) = (q[0].max(q[1]).max(q[2]) as i32, q[0].min(q[1]).min(q[2]) as i32);
        let a = (q[3] as i32).max(most);
        for c in &mut q[..3] {
            *c = (*c as i32 + a - most - least) as u8;
        }
    }
    out
}

/// An icon drawn in black for a light taskbar, with light and dark exchanged; `None` for any other. Colours stay.
pub fn for_dark(p: &Pixels) -> Option<Pixels> {
    let (mut all, mut dark, mut light, mut seen) = (0u32, 0, 0, 0);
    for q in p.bgra.as_chunks::<4>().0 {
        let (a, most, least) = (q[3] as u32, q[0].max(q[1]).max(q[2]) as u32, q[0].min(q[1]).min(q[2]) as u32);
        all += a;
        dark += if most * 3 < a { a } else { 0 };
        light += if least * 5 > a * 3 { a } else { 0 };
        seen += if most * 5 > a * 2 { a } else { 0 };
    }
    // White on black can be seen already, and so can colours on a black tile. A tile fills most of the square.
    let tile = all / 255 * 10 > p.w * p.h * 7 && seen * 20 > all;
    if dark * 2 < all || light * 10 > all || tile || all == 0 {
        return None;
    }
    Some(exchange(p))
}

/// An icon drawn in white for a dark taskbar, with light and dark exchanged; `None` for any other. Colours stay.
pub fn for_light(p: &Pixels) -> Option<Pixels> {
    let (mut all, mut dark, mut light, mut colored) = (0u32, 0, 0, 0);
    for q in p.bgra.as_chunks::<4>().0 {
        let (a, most, least) = (q[3] as u32, q[0].max(q[1]).max(q[2]) as u32, q[0].min(q[1]).min(q[2]) as u32);
        all += a;
        dark += if most * 3 < a { a } else { 0 };
        light += if least * 5 > a * 3 { a } else { 0 };
        colored += if (most - least) * 6 > a { a } else { 0 };
    }
    // Dark on white can be seen already, and so can colours on a white tile. A tile fills most of the square.
    let tile = all / 255 * 10 > p.w * p.h * 7 && (dark + colored) * 20 > all;
    if light * 2 < all || dark * 10 > all || colored * 5 > all * 2 || tile || all == 0 {
        return None;
    }
    Some(exchange(p))
}

/// Trim transparent margins, so icons from different sources end up the same size.
/// Take the corners off a picture that fills its square. One with a shape of its own stays as it is.
pub fn round_off(mut p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let full = |x: usize, y: usize| p.bgra.get((y * w + x) * 4 + 3).is_some_and(|a| *a > 250);
    if w == 0 || h == 0 || ![(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().all(|c| full(c.0, c.1)) {
        return p;
    }
    let r = w.min(h) as f32 * 0.22;
    for (i, q) in p.bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // How far it is inside the corner next to it.
        let deep = |at: usize, size: usize| r - (at as f32 + 0.5).min(size as f32 - at as f32 - 0.5);
        let (x, y) = (deep(i % w, w), deep(i / w, h));
        if x > 0.0 && y > 0.0 {
            let part = (r - x.hypot(y) + 0.5).clamp(0.0, 1.0);
            q.iter_mut().for_each(|v| *v = (*v as f32 * part).round() as u8);
        }
    }
    p
}

pub fn trim(p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let on = |x: usize, y: usize| p.bgra[(y * w + x) * 4 + 3] > 12;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if on(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 {
        return p;
    }
    // Keep it square and centred.
    let s = (x1 - x0).max(y1 - y0);
    if s * 100 >= w.max(h) * 92 {
        return p;
    }
    let (cx, cy) = (x0 + x1, y0 + y1);
    let mut out = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let (sx, sy) = ((cx + 2 * x) as isize - s as isize, (cy + 2 * y) as isize - s as isize);
            let (sx, sy) = (sx / 2, sy / 2);
            if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                let i = (sy as usize * w + sx as usize) * 4;
                out[(y * s + x) * 4..][..4].copy_from_slice(&p.bgra[i..i + 4]);
            }
        }
    }
    Pixels { w: s as u32, h: s as u32, bgra: out }
}

/// A picture from a file, at most `max` wide and high.
pub fn load(path: &str, max: u32) -> Result<Pixels> {
    small(image::ImageReader::open(path)?.with_guessed_format()?, max)
}
/// The first page of a PDF, or a picture from near the beginning of a video. Slow: another program makes it.
pub fn glimpse(path: &str, max: u32) -> Option<Pixels> {
    let end = path.rsplit('.').next()?.to_lowercase();
    let size = max.to_string();
    let file = format!("file:{path}");
    let scale = format!("scale={max}:{max}:force_original_aspect_ratio=decrease");
    let args: Vec<&str> = match end.as_str() {
        "pdf" => vec!["5", "pdftoppm", "-png", "-singlefile", "-f", "1", "-l", "1", "-scale-to", &size, path],
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "mpg" | "mpeg" | "ogv" | "wmv" => {
            vec![
                "8",
                "ffmpeg",
                "-nostdin",
                "-loglevel",
                "quiet",
                "-protocol_whitelist",
                "file",
                "-ss",
                "2",
                "-i",
                &file,
                "-frames:v",
                "1",
                "-an",
                "-vf",
                &scale,
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "-",
            ]
        }
        _ => return None,
    };
    if !path.starts_with('/') {
        return None;
    }
    let ask = |args: &[&str]| {
        std::process::Command::new("timeout").args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok().map(|o| o.stdout).filter(|o| !o.is_empty())
    };
    let said = ask(&args).or_else(|| {
        // It is shorter than that.
        let at = args.iter().position(|a| *a == "-ss")?;
        let mut first = args.clone();
        first[at + 1] = "0";
        ask(&first)
    })?;
    decode(&said, max).ok()
}
pub fn decode(bytes: &[u8], max: u32) -> Result<Pixels> {
    small(image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?, max)
}
fn small<R: std::io::BufRead + std::io::Seek>(r: image::ImageReader<R>, max: u32) -> Result<Pixels> {
    // A small file cannot ask for all the memory: the library has limits of its own.
    let img = r.decode().map_err(Error::other)?;
    let img = if img.width().max(img.height()) > max { img.thumbnail(max, max) } else { img };
    let img = img.into_rgba8();
    let (w, h) = img.dimensions();
    let mut p = Pixels { w, h, bgra: img.into_raw() };
    p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    premultiply(&mut p);
    Ok(p)
}
/// A drawing, as large as asked for.
pub fn svg(path: &str, size: u32) -> Option<Pixels> {
    svg_text(&std::fs::read(path).ok()?, size)
}
pub fn svg_text(text: &[u8], size: u32) -> Option<Pixels> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(text, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let k = size as f32 / tree.size().width().max(tree.size().height());
    let mut px = tiny_skia::Pixmap::new(size, size)?;
    let at = tiny_skia::Transform::from_scale(k, k).post_translate((size as f32 - tree.size().width() * k) / 2.0, (size as f32 - tree.size().height() * k) / 2.0);
    resvg::render(&tree, at, &mut px.as_mut());
    let mut p = Pixels { w: size, h: size, bgra: px.take() };
    p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Some(p)
}
pub fn save_png(path: &std::path::Path, p: &Pixels) -> Result<()> {
    std::fs::write(path, png(p)?)
}
pub fn png(p: &Pixels) -> Result<Vec<u8>> {
    // In a file the colours are not weakened by what shines through.
    let mut plain = p.rgba();
    for c in plain.as_chunks_mut::<4>().0 {
        let a = c[3] as u32;
        c[..3].iter_mut().for_each(|v| *v = (*v as u32 * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8);
    }
    let img = image::RgbaImage::from_raw(p.w, p.h, plain).ok_or_else(|| Error::other("size"))?;
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).map_err(Error::other)?;
    Ok(out.into_inner())
}
