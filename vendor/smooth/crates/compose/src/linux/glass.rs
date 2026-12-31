//! A piece of glass: shadow, what is behind, tint, rim and content that all follow one shape.
use super::painter::Painter;
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::Rect;
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// What is seen through it.
pub enum Backdrop<'a> {
    /// The compositor blurs what is behind the window; nothing is painted for it here.
    Live,
    /// The blurred wallpaper, opaque and as wide as what is painted on, which begins this many pixels below its upper edge.
    Wallpaper(&'a Pixmap, i32),
    Solid,
}

/// The shadow around a rounded box of any size, painted once.
pub struct Shadow {
    n: u32,
    inset: u32,
    pub reach: f32,
    px: Vec<u8>,
}

/// How much lower than the glass its shadow lies.
pub fn drop_of(reach: f32) -> f32 {
    (reach * 0.18).round()
}
fn shadow_pixels(n: u32, reach: f32, corner: f32, strength: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            // Utility: how far it is from where the glass, which lies a little higher, ends below. That is where the shadow
            // comes out and is darkest: a wide soft fall-off plus a tight contact shadow.
            let t = d + drop_of(reach);
            let out_there = t.max(0.0);
            let soft = (1.0 - out_there / (reach + drop_of(reach))).clamp(0.0, 1.0).powf(2.4) * 0.40;
            let tight = (1.0 - out_there / (reach * 0.3)).clamp(0.0, 1.0).powi(2) * 0.16;
            // Nothing below the glass itself: it would shine through while that comes and goes.
            let under = (1.0 + t.min(0.0) / (reach * 0.25)).clamp(0.0, 1.0);
            let a = ((soft + tight) * under * strength).clamp(0.0, 1.0);
            out.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }
    out
}

impl Shadow {
    pub fn new(scale: f32, strength: f32) -> Shadow {
        let (reach, corner) = ((34.0 * scale).round(), (22.0 * scale).round());
        let inset = reach + corner;
        let n = (inset * 2.0) as u32 + 2;
        Shadow { n, inset: inset as u32, reach, px: shadow_pixels(n, reach, corner, strength) }
    }
    /// Its corners stay as they are and the middle is stretched. `a` is the glass, in pixels. Onto nothing but other shadows.
    pub fn paint(&self, to: &mut Pixmap, a: Rect) {
        let r = a.inset(-self.reach, -self.reach).offset(0.0, drop_of(self.reach));
        let (x0, y0, w, h) = (r.x.round() as i32, r.y.round() as i32, r.w.round() as i32, r.h.round() as i32);
        let from = |i: i32, len: i32| {
            // Too small for both corners: each gets half.
            let edge = (self.inset as i32).min(len / 2);
            if i < edge {
                i
            } else if i >= len - edge {
                self.n as i32 - (len - i)
            } else {
                self.n as i32 / 2
            }
        };
        let (tw, th) = (to.width() as i32, to.height() as i32);
        let xs: Vec<(i32, i32)> = (0..w).map(|i| (x0 + i, from(i, w))).filter(|x| (0..tw).contains(&x.0)).collect();
        // Between the corners a row is the same all along.
        let edge = (self.inset as i32).min(w / 2);
        let (left, right) = ((x0 + edge).clamp(0, tw), (x0 + w - edge).clamp(0, tw));
        let xs: Vec<(i32, i32)> = xs.into_iter().filter(|x| x.0 < left || x.0 >= right).collect();
        let px = to.pixels_mut();
        for (y, sy) in (0..h).map(|i| (y0 + i, from(i, h))).filter(|y| (0..th).contains(&y.0)) {
            let alpha = self.px[((sy * self.n as i32 + self.n as i32 / 2) * 4 + 3) as usize];
            if alpha > 0 && right > left {
                let dark = PremultipliedColorU8::from_rgba(0, 0, 0, alpha).unwrap_or(PremultipliedColorU8::TRANSPARENT);
                for to in &mut px[(y * tw + left) as usize..(y * tw + right) as usize] {
                    *to = if alpha > to.alpha() { dark } else { *to };
                }
            }
            for &(x, sx) in &xs {
                let alpha = self.px[((sy * self.n as i32 + sx) * 4 + 3) as usize];
                let to = &mut px[(y * tw + x) as usize];
                // Next to another one: the darker of both, as if one light threw them.
                if alpha > to.alpha() {
                    *to = PremultipliedColorU8::from_rgba(0, 0, 0, alpha).unwrap_or(PremultipliedColorU8::TRANSPARENT);
                }
            }
        }
    }
}

/// Something that was painted before and now lies on the glass. `at` is in pixels, `opacity` 0..=1.
pub struct Layer<'a> {
    pub px: &'a Pixmap,
    pub at: (i32, i32),
    pub opacity: f32,
}

type Px = [u32; 4];
fn part(v: u32, of: u32) -> u32 {
    let t = v * of + 128;
    (t + (t >> 8)) >> 8
}
/// Premultiplied, `a` on top of `b`.
fn over(a: Px, b: Px) -> Px {
    let left = 255 - a[3];
    std::array::from_fn(|i| (a[i] + part(b[i], left)).min(255))
}
fn premultiplied(c: Color) -> Px {
    let a = c.a.clamp(0.0, 1.0);
    [c.r * a, c.g * a, c.b * a, a].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32)
}

/// The glass and what lies on it, all in one go, so that it can be done anew for every picture of a movement. All in pixels.
/// `glow`: how much it is pointed at. The bright line around it is `rim`.
pub fn body(to: &mut Pixmap, a: Rect, radius: f32, behind: &Backdrop, c: &Palette, glow: f32, layers: &[Layer]) {
    let q = radius.min(a.w / 2.0).min(a.h / 2.0);
    let (tw, th) = (to.width() as i32, to.height() as i32);
    let (x0, x1) = ((a.x.floor() as i32).max(0), (a.right().ceil() as i32).min(tw));
    let (y0, y1) = ((a.y.floor() as i32).max(0), (a.bottom().ceil() as i32).min(th));
    let glow = premultiplied(c.glow.alpha(c.glow.a * glow.clamp(0.0, 1.0)));
    let solid = premultiplied(c.solid);
    let layers: Vec<_> = layers.iter().map(|l| (l, (l.opacity.clamp(0.0, 1.0) * 255.0).round() as u32)).filter(|l| l.1 > 0).collect();
    let data = to.data_mut();
    for y in y0..y1 {
        let middle = y as f32 + 0.5;
        let film = over(glow, premultiplied(c.tint.0.mix(c.tint.1, ((middle - a.y) / a.h).clamp(0.0, 1.0))));
        let dy = (middle - a.cy()).abs() - (a.h / 2.0 - q);
        // Between these the whole row is inside.
        let whole = if (middle - a.cy()).abs() <= a.h / 2.0 - 0.5 { (a.x + q + 1.0, a.right() - q - 1.0) } else { (f32::MAX, f32::MIN) };
        // Nearly all of a panel: one ground for the whole row, and one page on it.
        let ground = match behind {
            Backdrop::Live => film,
            _ => over(film, solid),
        };
        let mut plain = (0, 0);
        if let ([(l, 255)], false, 255) = (&layers[..], matches!(behind, Backdrop::Wallpaper(..)), ground[3]) {
            let ly = y - l.at.1;
            let (from, to) = ((whole.0.min(1e6).ceil() as i32).max(x0).max(l.at.0), (whole.1.max(-1e6).floor() as i32).min(x1).min(l.at.0 + l.px.width() as i32));
            if (0..l.px.height() as i32).contains(&ly) && to > from {
                plain = (from, to);
                let n = |x: i32, y: i32, w: u32| ((y * w as i32 + x) * 4) as usize;
                let row = &mut data[n(from, y, tw as u32)..n(to, y, tw as u32)];
                let page = &l.px.data()[n(from - l.at.0, ly, l.px.width())..n(to - l.at.0, ly, l.px.width())];
                let base = ground.map(|v| v as u8);
                for (d, s) in row.as_chunks_mut::<4>().0.iter_mut().zip(page.as_chunks::<4>().0) {
                    *d = match s[3] {
                        0 => base,
                        255 => *s,
                        _ => over(s.map(u32::from), ground).map(|v| v as u8),
                    };
                }
            }
        }
        for x in (x0..x1).filter(|x| *x < plain.0 || *x >= plain.1) {
            let at = x as f32 + 0.5;
            let cover = if at > whole.0 && at < whole.1 {
                255
            } else {
                let dx = (at - a.cx()).abs() - (a.w / 2.0 - q);
                let d = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) } else { dx.max(dy) } - q;
                ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u32
            };
            if cover == 0 {
                continue;
            }
            let i = ((y * tw + x) * 4) as usize;
            let mut p = match behind {
                Backdrop::Live => film,
                Backdrop::Solid => over(film, solid),
                Backdrop::Wallpaper(b, down) => {
                    let row = (y + down).clamp(0, b.height() as i32 - 1);
                    let n = ((row * tw + x) * 4) as usize;
                    let b = &b.data()[n..n + 4];
                    over(film, [b[0] as u32, b[1] as u32, b[2] as u32, 255])
                }
            };
            for (l, strong) in &layers {
                let (lx, ly) = (x - l.at.0, y - l.at.1);
                if lx < 0 || ly < 0 || lx >= l.px.width() as i32 || ly >= l.px.height() as i32 {
                    continue;
                }
                let n = ((ly * l.px.width() as i32 + lx) * 4) as usize;
                let s = &l.px.data()[n..n + 4];
                if s[3] > 0 {
                    p = over([s[0], s[1], s[2], s[3]].map(|v| part(v as u32, *strong)), p);
                }
            }
            let d = &mut data[i..i + 4];
            if cover < 255 {
                p = over(p.map(|v| part(v, cover)), [d[0] as u32, d[1] as u32, d[2] as u32, d[3] as u32]);
            } else if p[3] < 255 {
                p = over(p, [d[0] as u32, d[1] as u32, d[2] as u32, d[3] as u32]);
            }
            d.copy_from_slice(&p.map(|v| v as u8));
        }
    }
}

/// The bright line around glass, weaker towards the bottom.
pub fn rim(p: &Painter, a: Rect, radius: f32, c: &Palette) {
    p.stroke_gradient(a, radius, 1.0, &[(0.0, c.rim), (1.0, c.rim.alpha(c.rim.a * 0.3))]);
}

/// The rows of whole pixels inside a rounded box, for a compositor that only knows rectangles: `x, y, w, h`.
pub fn rows(a: Rect, radius: f32) -> Vec<(i32, i32, i32, i32)> {
    let q = radius.min(a.w / 2.0).min(a.h / 2.0);
    let mut out: Vec<(i32, i32, i32, i32)> = vec![];
    for y in a.y.ceil() as i32..a.bottom().floor() as i32 {
        let middle = y as f32 + 0.5;
        let into = (a.y + q - middle).max(middle - (a.bottom() - q)).max(0.0);
        let side = q - (q * q - into * into).max(0.0).sqrt();
        let (l, r) = ((a.x + side).ceil() as i32, (a.right() - side).floor() as i32);
        match out.last_mut() {
            Some(o) if o.0 == l && o.2 == r - l => o.3 += 1,
            _ if r > l => out.push((l, y, r - l, 1)),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_shapes::rect;

    #[test]
    fn rows_cover_a_rounded_box_and_nothing_else() {
        let a = rect(10.0, 5.0, 100.0, 40.0);
        let all = rows(a, 20.0);
        assert_eq!(all.iter().map(|r| r.3).sum::<i32>(), 40);
        assert!(all.iter().all(|r| r.0 >= 10 && r.0 + r.2 <= 110 && r.1 >= 5 && r.1 + r.3 <= 45));
        assert!(all[0].2 < all[all.len() / 2].2, "narrower at the top");
        assert_eq!(rows(a, 0.0), [(10, 5, 100, 40)]);
    }
    /// The short way for one page on a plain ground gives the same picture as the long one, which two layers take.
    #[test]
    fn the_short_way_paints_the_same() {
        let mut page = Pixmap::new(90, 50).unwrap();
        for (n, p) in page.data_mut().chunks_exact_mut(4).enumerate() {
            let a = (n % 7 * 51).min(255) as u8;
            p.copy_from_slice(&[a / 3, a / 2, a, a]);
        }
        let clear = Pixmap::new(1, 1).unwrap();
        for (behind, pal) in [(Backdrop::Solid, Palette::new(true, Color::WHITE, 0.62)), (Backdrop::Live, Palette::new(false, Color::WHITE, 0.62))] {
            for a in [rect(10.0, 6.0, 100.0, 48.0), rect(-8.4, 3.3, 150.2, 70.7), rect(20.0, 10.0, 12.0, 9.0)] {
                let one = Layer { px: &page, at: (14, 5), opacity: 1.0 };
                let (mut short, mut long) = (Pixmap::new(120, 60).unwrap(), Pixmap::new(120, 60).unwrap());
                body(&mut short, a, 14.0, &behind, &pal, 0.3, &[Layer { ..one }]);
                body(&mut long, a, 14.0, &behind, &pal, 0.3, &[one, Layer { px: &clear, at: (0, 0), opacity: 1.0 }]);
                assert!(short.data() == long.data());
            }
        }
    }
    #[test]
    fn a_body_is_round_and_shows_what_lies_on_it() {
        let pal = Palette::new(true, Color::WHITE, 0.62);
        let mut to = Pixmap::new(120, 60).unwrap();
        let mut dot = Pixmap::new(4, 4).unwrap();
        dot.data_mut().fill(255);
        let a = rect(10.0, 10.0, 100.0, 40.0);
        body(&mut to, a, 20.0, &Backdrop::Solid, &pal, 0.0, &[Layer { px: &dot, at: (50, 28), opacity: 1.0 }]);
        let at = |x: u32, y: u32| to.pixel(x, y).unwrap();
        assert_eq!((at(10, 10).alpha(), at(60, 5).alpha()), (0, 0), "nothing in the corner or outside");
        assert_eq!((at(60, 11).alpha(), at(11, 30).alpha()), (255, 255));
        assert_eq!(at(51, 29).red(), 255, "the dot");
        assert!(at(60, 30).red() < 60, "dark beside it");
        assert!(to.pixels().iter().all(|p| p.red() <= p.alpha()));
    }
    #[test]
    fn a_shadow_is_outside_and_even() {
        let mut to = Pixmap::new(300, 200).unwrap();
        let s = Shadow::new(1.0, 1.0);
        s.paint(&mut to, rect(80.0, 80.0, 140.0, 40.0));
        let at = |x: u32, y: u32| to.pixel(x, y).unwrap().alpha();
        assert!(at(150, 124) > 20, "below it: {}", at(150, 124));
        assert_eq!(at(150, 100), 0, "not under it");
        assert_eq!(at(70, 110), at(229, 110), "the same on both sides");
    }
}
