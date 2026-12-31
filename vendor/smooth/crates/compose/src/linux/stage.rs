//! Windows as cards in space, as `compose/src/stage.rs` has them on Windows, painted here. A card only turns around the upright
//! axis, so what is upright on it is upright on the screen: every column of the screen shows one column of the card.
use super::Bitmap;
use crate::space::{Camera, Pose};
use tiny_skia::Pixmap;

const GLOSS: f32 = 0.42;
/// How far a shadow reaches, as a share of the card.
const REACH: f32 = 0.075;

/// How strong a reflection is at the place where it begins.
pub const fn gloss() -> f32 {
    GLOSS
}

/// A picture of a window, also half as large and so on, for those that are far away. Premultiplied RGBA.
pub struct Face(Vec<(usize, usize, Vec<u8>)>);
impl Face {
    pub fn new(b: &Bitmap) -> Face {
        let mut px = b.bgra.clone();
        px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        Face::of(b.w as usize, b.h as usize, px)
    }
    pub fn painted(p: &Pixmap) -> Face {
        Face::of(p.width() as usize, p.height() as usize, p.data().to_vec())
    }
    fn of(w: usize, h: usize, px: Vec<u8>) -> Face {
        let mut all = vec![(w.max(1), h.max(1), px)];
        while let Some((w, h, px)) = all.last().filter(|l| l.0 > 64 && l.1 > 64 && all.len() < 4) {
            let (tw, th) = (w / 2, h / 2);
            let mut out = Vec::with_capacity(tw * th * 4);
            for y in 0..th {
                for x in 0..tw {
                    let at = (y * 2 * w + x * 2) * 4;
                    let four = [at, at + 4, at + w * 4, at + w * 4 + 4];
                    out.extend((0..4).map(|c| (four.iter().map(|i| px[i + c] as u32).sum::<u32>() / 4) as u8));
                }
            }
            all.push((tw, th, out));
        }
        Face(all)
    }
    /// The one with about as many dots as the screen has for it.
    fn fitting(&self, high: f32) -> &(usize, usize, Vec<u8>) {
        self.0.iter().rev().find(|l| l.1 as f32 >= high * 0.8).unwrap_or(&self.0[0])
    }
}

pub struct Leaf<'a> {
    pub pose: Pose,
    pub size: (f32, f32),
    pub round: f32,
    pub face: &'a Face,
}

/// A column of the screen: which one of the card it shows, where that begins and ends, and how much of it there is.
struct Column {
    x: usize,
    u: f32,
    top: f32,
    high: f32,
    cover: f32,
    /// Dots of the screen for one of the card.
    k: f32,
}
struct Laid<'a> {
    leaf: &'a Leaf<'a>,
    columns: Vec<Column>,
    rows: (i32, i32),
    px: &'a (usize, usize, Vec<u8>),
}

fn lay<'a>(l: &'a Leaf<'a>, c: &Camera, wide: usize, shadow: bool, floor: Option<(f32, f32)>) -> Option<Laid<'a>> {
    let p = &l.pose;
    if p.show < 0.004 {
        return None;
    }
    let m = p.matrix(c);
    let q = p.corners(c, l.size);
    let (left, right) = (q[0].0, q[1].0);
    if !left.is_finite() || !right.is_finite() || right - left < 0.5 {
        return None;
    }
    let more = if shadow { (right - left) * REACH * 1.6 } else { 1.0 };
    let (from, to) = ((left - more).max(0.0) as usize, ((right + more).ceil().max(0.0) as usize).min(wide));
    let columns: Vec<Column> = (from..to)
        .filter_map(|x| {
            let at = x as f32 + 0.5;
            let u = (m[3][0] - at * m[3][3]) / (at * m[0][3] - m[0][0]);
            let deep = u * m[0][3] + m[3][3];
            // Behind the eye.
            if !u.is_finite() || deep < 0.05 {
                return None;
            }
            let (middle, half) = ((u * m[0][1] + m[3][1]) / deep, m[1][1] * l.size.1 / 2.0 / deep);
            let cover = (at - left + 0.5).clamp(0.0, 1.0) * (right - at + 0.5).clamp(0.0, 1.0);
            Some(Column { x, u, top: middle - half, high: half * 2.0, cover, k: m[1][1] / deep })
        })
        .collect();
    let (top, bottom) = columns.iter().fold((f32::MAX, f32::MIN), |r, c| (r.0.min(c.top), r.1.max(c.top + c.high)));
    let (mut a, mut b) = (top, bottom);
    if shadow {
        (a, b) = (a - (bottom - top) * REACH, b + (bottom - top) * REACH * 1.5);
    } else if let Some((from, deep)) = floor.filter(|_| p.mirror > 0.0) {
        b = b.max(from + deep);
    }
    let high = q[3].1 - q[0].1;
    Some(Laid { leaf: l, columns, rows: (a.floor() as i32, b.ceil() as i32), px: l.face.fitting(high.max(q[2].1 - q[1].1)) })
}

/// The dot at a place of a picture, between those around it. Of 256.
fn dot((w, h, px): &(usize, usize, Vec<u8>), x: f32, y: f32) -> [u32; 4] {
    let (x, y) = ((x - 0.5).clamp(0.0, *w as f32 - 1.0), (y - 0.5).clamp(0.0, *h as f32 - 1.0));
    let (x0, y0) = (x as usize, y as usize);
    let (fx, fy) = (((x - x0 as f32) * 256.0) as u32, ((y - y0 as f32) * 256.0) as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let at = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    };
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|i| {
        let up = a[i] as u32 * (256 - fx) + b[i] as u32 * fx;
        let down = c[i] as u32 * (256 - fx) + d[i] as u32 * fx;
        (up * (256 - fy) + down * fy) >> 16
    })
}
/// On top of what is there. `show` and `light` of 256.
fn put(to: &mut [u8], c: [u32; 4], show: u32, light: u32) {
    let a = (c[3] * show) >> 8;
    let left = 255 - a.min(255);
    for i in 0..3 {
        to[i] = (((c[i] * show) >> 8) * light / 256 + (to[i] as u32 * left + 127) / 255).min(255) as u8;
    }
    to[3] = (a + (to[3] as u32 * left + 127) / 255).min(255) as u8;
}

impl Laid<'_> {
    /// The rows from `first` on. `floor`: where it begins to shine, and how deep.
    fn paint(&self, to: &mut [u8], wide: usize, first: i32, shadow: f32, floor: Option<(f32, f32)>) {
        let l = self.leaf;
        let (w, h) = l.size;
        let (gx, gy) = (w * REACH, h * REACH);
        let (show, light) = ((l.pose.show * 256.0) as u32, ((1.0 - l.pose.shade) * 256.0) as u32);
        let strong = l.pose.show * l.pose.mirror;
        let (kx, ky) = (self.px.0 as f32 / w, self.px.1 as f32);
        for (n, row) in to.chunks_exact_mut(wide * 4).enumerate() {
            let y = first + n as i32;
            if y < self.rows.0 || y >= self.rows.1 {
                continue;
            }
            let y = y as f32 + 0.5;
            for c in &self.columns {
                let v = (y - c.top) / c.high;
                let (u, down) = (c.u, (v - 0.5) * h);
                let mut cover = c.cover * (y - c.top + 0.5).clamp(0.0, 1.0) * (c.top + c.high - y + 0.5).clamp(0.0, 1.0);
                let (qx, qy) = (u.abs() - (w / 2.0 - l.round), down.abs() - (h / 2.0 - l.round));
                if cover > 0.0 && qx > 0.0 && qy > 0.0 {
                    cover = cover.min((0.5 - (qx.hypot(qy) - l.round) * c.k).clamp(0.0, 1.0));
                }
                let dot_at = &mut row[c.x * 4..c.x * 4 + 4];
                if shadow > 0.0 && cover < 1.0 && strong > 0.0 {
                    let (sx, sy) = ((u.abs() - w / 2.0 + gx * 0.4).max(0.0) / (gx * 1.4), ((down - gy * 0.35).abs() - h / 2.0 + gy * 0.4).max(0.0) / (gy * 1.4));
                    let far = 1.0 - sx.hypot(sy);
                    if far > 0.0 {
                        put(dot_at, [0, 0, 0, 255], (far * far * 0.5 * shadow.min(1.5) * strong * 256.0) as u32, 256);
                    }
                }
                if let Some((from, deep)) = floor.filter(|_| shadow <= 0.0 && v > 1.0 && v < 2.0 && strong > 0.0) {
                    let left = 1.0 - ((y - from) / deep).clamp(0.0, 1.0);
                    let s = (strong * left * c.cover * 256.0) as u32;
                    if s > 0 {
                        put(dot_at, dot(self.px, (u + w / 2.0) * kx, (2.0 - v) * ky), s, light);
                    }
                }
                if cover > 0.0 {
                    put(dot_at, dot(self.px, (u + w / 2.0) * kx, v * ky), (cover * show as f32) as u32, light);
                }
            }
        }
    }
}

/// `behind` this strong, and all cards on it, the last in front. `shadow` is 0 where a floor shines instead, which begins at the
/// first of `floor` and is as deep as the second. Whatever cores there are share the work.
pub fn cards(to: &mut Pixmap, behind: &Pixmap, back: f32, camera: &Camera, leaves: &[Leaf], shadow: f32, floor: Option<(f32, f32)>) {
    let (wide, high) = (to.width() as usize, to.height() as usize);
    if (behind.width() as usize, behind.height() as usize) != (wide, high) {
        return;
    }
    let laid: Vec<Laid> = leaves.iter().filter_map(|l| lay(l, camera, wide, shadow > 0.0, floor)).collect();
    let many = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let part = high.div_ceil(many);
    let back = (back.clamp(0.0, 1.0) * 256.0) as u32;
    std::thread::scope(|s| {
        for (n, (to, from)) in to.data_mut().chunks_mut(part * wide * 4).zip(behind.data().chunks(part * wide * 4)).enumerate() {
            let laid = &laid;
            s.spawn(move || {
                if back >= 256 {
                    to.copy_from_slice(from);
                } else {
                    to.iter_mut().zip(from).for_each(|(t, f)| *t = ((*f as u32 * back) >> 8) as u8);
                }
                laid.iter().for_each(|l| l.paint(to, wide, (n * part) as i32, shadow, floor));
            });
        }
    });
}

/// Something painted before, at this place, this strong.
pub fn lay_on(to: &mut Pixmap, px: &Pixmap, (x, y): (i32, i32), strong: f32) {
    let (tw, th) = (to.width() as i32, to.height() as i32);
    let show = (strong.clamp(0.0, 1.0) * 256.0) as u32;
    let (w, h) = (px.width() as i32, px.height() as i32);
    let data = to.data_mut();
    for row in (0..h).filter(|r| (0..th).contains(&(y + r))) {
        for c in (0..w).filter(|c| (0..tw).contains(&(x + c))) {
            let i = ((row * w + c) * 4) as usize;
            let s = &px.data()[i..i + 4];
            if s[3] > 0 {
                let at = (((y + row) * tw + x + c) * 4) as usize;
                put(&mut data[at..at + 4], [s[0], s[1], s[2], s[3]].map(u32::from), show, 256);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Camera = Camera { w: 320.0, h: 200.0, far: 300.0 };
    fn white(w: u32, h: u32) -> Face {
        Face::new(&Bitmap::new(w, h, vec![255; (w * h * 4) as usize]))
    }
    fn paint(pose: Pose, shadow: f32, floor: Option<(f32, f32)>) -> Pixmap {
        let (mut to, mut behind) = (Pixmap::new(320, 200).unwrap(), Pixmap::new(320, 200).unwrap());
        behind.fill(tiny_skia::Color::from_rgba8(40, 40, 40, 255));
        let face = white(200, 100);
        cards(&mut to, &behind, 1.0, &EYE, &[Leaf { pose, size: (200.0, 100.0), round: 0.0, face: &face }], shadow, floor);
        to
    }
    #[test]
    fn a_flat_card_fills_its_place_and_no_more() {
        let to = paint(Pose::flat(0.0, 0.0), 0.0, None);
        let at = |x, y| to.pixel(x, y).unwrap().red();
        // From 60, 50 to 260, 150.
        assert!(at(60, 50) > 250 && at(259, 149) > 250 && at(160, 100) > 250, "{} {} {}", at(60, 50), at(259, 149), at(160, 100));
        assert_eq!((at(58, 100), at(262, 100), at(160, 48), at(160, 152)), (40, 40, 40, 40));
        assert!(to.pixels().iter().all(|p| p.alpha() == 255));
    }
    #[test]
    fn a_turned_card_is_where_its_corners_are() {
        let pose = Pose { turn: 0.6, ..Pose::flat(0.0, 0.0) };
        let q = pose.corners(&EYE, (200.0, 100.0));
        let to = paint(pose, 0.0, None);
        let at = |x: f32, y: f32| to.pixel(x as u32, y as u32).unwrap().red();
        assert!(at(q[0].0 + 2.0, q[0].1 + 3.0) > 250 && at(q[1].0 - 3.0, q[1].1 + 3.0) > 250);
        assert_eq!((at(q[1].0 - 3.0, q[1].1 - 3.0), at(q[0].0 - 3.0, 100.0)), (40, 40));
    }
    #[test]
    fn a_floor_shines_and_a_shadow_is_dark() {
        let to = paint(Pose { mirror: GLOSS, ..Pose::flat(0.0, 0.0) }, 0.0, Some((150.0, 30.0)));
        let at = |y| to.pixel(160, y).unwrap().red();
        assert!(at(152) > at(165) && at(165) > 45 && at(185) == 40, "{} {} {}", at(152), at(165), at(185));
        let to = paint(Pose { mirror: 1.0, ..Pose::flat(0.0, 0.0) }, 1.0, None);
        assert!(to.pixel(160, 153).unwrap().red() < 38 && to.pixel(160, 100).unwrap().red() > 250);
    }
    #[test]
    fn a_smaller_picture_is_taken_for_what_is_far_away() {
        let f = white(800, 400);
        assert_eq!((f.fitting(390.0).1, f.fitting(200.0).1, f.fitting(90.0).1), (400, 200, 100));
    }
}
