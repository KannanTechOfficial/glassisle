//! Utility: the wallpaper as it lies behind a window of another program.
//!
//! Such a window lets only about a tenth of it through, so that its text stays readable. That has two sides. A soft
//! gradient has hardly any steps left by then, and those show as rings and blocks; so it gets a grain that is far too fine
//! and too weak to be seen itself. And of a dark wallpaper nothing would be left but grey; so it is lifted first.

/// How bright the wallpaper is on the whole behind a dark window, 0–255, if it was darker.
const BRIGHT: f32 = 92.0;
/// But never by more than that, or a black one would show nothing but the faults of its file.
const MOST: f32 = 8.0;
/// Where the light ends, so that a lamp in a dark picture does not become a hole in the window.
const TOP: f32 = 190.0;
/// How far the grain goes to either side. A tenth of it is about one step of the screen.
const GRAIN: f32 = 9.0;

fn light(p: [f32; 3]) -> f32 {
    p[0] * 0.07 + p[1] * 0.72 + p[2] * 0.21
}
/// By how much a picture of this brightness is lifted.
fn lift(mean: f32) -> f32 {
    (BRIGHT / mean.max(0.5)).clamp(1.0, MOST)
}
/// Brighter, but the same colour.
fn lifted(p: [f32; 3], by: f32) -> [f32; 3] {
    let l = light(p);
    if by <= 1.0 || l < 0.01 {
        return p;
    }
    let to = (TOP * (1.0 - (-l * by / TOP).exp())).max(l);
    p.map(|v| (v * to / l).min(255.0))
}
/// The same for the same place, evenly between -1 and 1, more often near 0.
fn grain(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    n = (n ^ n >> 15).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ n >> 12).wrapping_mul(0x297A_2D39);
    n ^= n >> 15;
    ((n & 0xffff) as f32 + (n >> 16) as f32) / 65535.0 - 1.0
}

/// A small blurred picture, made `to` pixels large. In and out it is opaque BGRA. `dark`: for behind a dark window.
pub fn behind(small: &[u8], (w, h): (u32, u32), to: (u32, u32), dark: bool) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || small.len() < w * h * 4 {
        return vec![0; to.0 as usize * to.1 as usize * 4];
    }
    let all: Vec<[f32; 3]> = small.as_chunks::<4>().0.iter().take(w * h).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let by = if dark { lift(all.iter().map(|p| light(*p)).sum::<f32>() / all.len() as f32) } else { 1.0 };
    let all: Vec<[f32; 3]> = all.into_iter().map(|p| lifted(p, by)).collect();
    // Between which two of the small one a pixel lies, and how far.
    let places = |n: u32, of: usize| -> Vec<(usize, usize, f32)> {
        (0..n)
            .map(|i| {
                let at = ((i as f32 + 0.5) * of as f32 / n as f32 - 0.5).clamp(0.0, (of - 1) as f32);
                let a = at as usize;
                (a, (a + 1).min(of - 1), at - a as f32)
            })
            .collect()
    };
    let (xs, ys) = (places(to.0, w), places(to.1, h));
    let mut out = Vec::with_capacity(xs.len() * ys.len() * 4);
    for (y, (y0, y1, ky)) in ys.iter().enumerate() {
        for (x, (x0, x1, kx)) in xs.iter().enumerate() {
            let at = |x: usize, y: usize, c: usize| all[y * w + x][c];
            let n = grain(x as u32, y as u32) * GRAIN;
            for c in 0..3 {
                let top = at(*x0, *y0, c) + (at(*x1, *y0, c) - at(*x0, *y0, c)) * kx;
                let bottom = at(*x0, *y1, c) + (at(*x1, *y1, c) - at(*x0, *y1, c)) * kx;
                out.push((top + (bottom - top) * ky + n).round().clamp(0.0, 255.0) as u8);
            }
            out.push(255);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark sky that gets a little lighter from left to right, as in the picture somebody sent.
    fn sky() -> Vec<u8> {
        (0..34).flat_map(|_| (0..60).flat_map(|x| [20 + x as u8 / 3, 9 + x as u8 / 6, 5, 255])).collect()
    }
    /// What is seen through a dark window that keeps this much of itself.
    fn seen(p: &[u8], stays: f32) -> Vec<u8> {
        p.iter().map(|v| (25.0 * stays + *v as f32 * (1.0 - stays)).round() as u8).collect()
    }
    /// The longest run of one and the same blue along the middle.
    fn step(p: &[u8], w: usize, h: usize) -> usize {
        let line: Vec<u8> = (0..w).map(|x| p[(h / 2 * w + x) * 4]).collect();
        line.chunk_by(|a, b| a == b).map(|c| c.len()).max().unwrap()
    }

    #[test]
    fn a_soft_gradient_has_no_steps_through_a_window() {
        let big = behind(&sky(), (60, 34), (480, 272), true);
        let through = seen(&big, 0.9);
        assert!(step(&through, 480, 272) < 40, "{}", step(&through, 480, 272));
        // Without the grain, these are the rings.
        let plain: Vec<u8> = (0..480).flat_map(|x| [20 + (x / 24) as u8, 0, 0, 255]).collect();
        assert!(step(&seen(&plain, 0.9), 480, 1) > 100);
    }
    #[test]
    fn a_dark_wallpaper_gives_a_dark_window_some_colour() {
        let mean = |p: &[u8], c: usize| p.as_chunks::<4>().0.iter().map(|p| p[c] as f32).sum::<f32>() / (p.len() / 4) as f32;
        let (dark, light) = (behind(&sky(), (60, 34), (120, 68), true), behind(&sky(), (60, 34), (120, 68), false));
        assert!(mean(&dark, 0) > 120.0 && mean(&light, 0) < 40.0, "{} {}", mean(&dark, 0), mean(&light, 0));
        let ratio = |p: &[u8]| mean(p, 0) / mean(p, 1);
        assert!((ratio(&dark) / ratio(&light) - 1.0).abs() < 0.12, "still the same blue");
    }
    #[test]
    fn a_bright_one_stays_as_it_is_and_nothing_burns_out() {
        assert_eq!(lift(140.0), 1.0);
        assert_eq!(lift(0.0), MOST);
        assert!(light(lifted([200.0, 200.0, 200.0], 8.0)) <= 200.5);
        assert_eq!(lifted([0.0; 3], 8.0), [0.0; 3]);
        let grey = behind(&[128, 128, 128, 255].repeat(16), (4, 4), (64, 64), true);
        assert!(grey.as_chunks::<4>().0.iter().all(|p| p[3] == 255 && p[0].abs_diff(128) <= 9 && p[0] == p[1] && p[1] == p[2]));
        let mean = grey.as_chunks::<4>().0.iter().map(|p| p[0] as f32).sum::<f32>() / 4096.0;
        assert!((mean - 128.0).abs() < 0.5, "the grain makes it neither lighter nor darker: {mean}");
    }
    #[test]
    fn no_picture_is_no_trouble() {
        assert_eq!(behind(&[], (0, 0), (2, 1), true).len(), 8);
    }
}
