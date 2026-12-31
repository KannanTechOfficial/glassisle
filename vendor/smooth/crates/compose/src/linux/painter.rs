//! A small vocabulary for drawing interface: rounded boxes, text, icons, rings, charts.
//! All coordinates are device-independent pixels.
//!
//! After `compose/src/painter.rs` of Smooth, with the same names, so that its views can be drawn on Linux. Direct2D became
//! tiny-skia and DirectWrite became cosmic-text.

pub use super::text::Shared;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::rc::Rc;
pub use tiny_skia::Pixmap;
pub const CLEAR: tiny_skia::Color = tiny_skia::Color::TRANSPARENT;
use tiny_skia::{FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, Pattern, PixmapPaint, Point, Shader, SpreadMode, Stroke, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    pub color: Color,
    /// Break into lines instead of ending with an ellipsis.
    pub wrap: bool,
}

/// An image in main memory.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied BGRA.
    pub bgra: Vec<u8>,
    /// As it was painted last: a smaller one looks better than leaving out dots, and it is quicker.
    /// In the sizes it was last shown in: the same icon is in the dock and in a panel.
    ready: RefCell<Vec<Rc<Pixmap>>>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Rc<Bitmap> {
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        Rc::new(Bitmap { w, h, bgra, ready: RefCell::new(vec![]) })
    }
    /// Let go of the copy the painter has. Painted again, it gets a new one.
    pub fn unload(&self) {
        self.ready.borrow_mut().clear();
    }
    /// The picture in `w` by `h` dots, never larger than it is.
    fn sized(&self, w: u32, h: u32) -> Option<Rc<Pixmap>> {
        let (w, h) = (w.clamp(1, self.w.max(1)), h.clamp(1, self.h.max(1)));
        if let Some(p) = self.ready.borrow().iter().find(|p| (p.width(), p.height()) == (w, h)) {
            return Some(p.clone());
        }
        let mut p = Pixmap::new(w, h)?;
        let shares = |from: u32, to: u32| -> Vec<(usize, Vec<f32>)> {
            let k = from as f32 / to as f32;
            (0..to)
                .map(|i| {
                    let (a, b) = (i as f32 * k, (i + 1) as f32 * k);
                    let first = a.floor() as usize;
                    let last = (b.ceil() as usize).clamp(first + 1, from as usize);
                    (first, (first..last).map(|n| ((b.min(n as f32 + 1.0) - a.max(n as f32)) / k).max(0.0)).collect())
                })
                .collect()
        };
        let (across, down) = (shares(self.w, w), shares(self.h, h));
        // First every row, then every column.
        let mut rows = vec![[0f32; 4]; w as usize * self.h as usize];
        for (y, line) in self.bgra.as_chunks::<4>().0.chunks_exact(self.w as usize).enumerate() {
            for (x, (first, k)) in across.iter().enumerate() {
                let to = &mut rows[y * w as usize + x];
                for (d, k) in line[*first..].iter().zip(k) {
                    for c in 0..4 {
                        to[c] += d[c] as f32 * k;
                    }
                }
            }
        }
        for (y, (first, k)) in down.iter().enumerate() {
            for x in 0..w as usize {
                let mut v = [0f32; 4];
                for (n, k) in k.iter().enumerate() {
                    let d = rows[(first + n) * w as usize + x];
                    for c in 0..4 {
                        v[c] += d[c] * k;
                    }
                }
                let q = v.map(|v| (v + 0.5) as u8);
                let i = (y * w as usize + x) * 4;
                p.data_mut()[i..i + 4].copy_from_slice(&[q[2].min(q[3]), q[1].min(q[3]), q[0].min(q[3]), q[3]]);
            }
        }
        let p = Rc::new(p);
        let mut ready = self.ready.borrow_mut();
        if ready.len() > 3 {
            ready.remove(0);
        }
        ready.push(p.clone());
        Some(p)
    }
}

/// These have the shape of Windows 11 in one of its fonts only.
const MEMORY: char = '\u{EEA0}';
const MOUSE: char = '\u{E962}';
const PLAY: char = '\u{F5B0}';
const PAUSE: char = '\u{F8AE}';
const NEXT: char = '\u{F8AD}';
const PREV: char = '\u{F8AC}';

pub struct Painter<'a> {
    px: &'a RefCell<Pixmap>,
    fonts: &'a Shared,
    base: Transform,
    pub scale: f32,
    pub size: (f32, f32),
    /// What can be seen of the area; anything outside is not worth drawing.
    seen: Rect,
    clips: Vec<(Rect, Option<Rc<Mask>>)>,
    mask: Option<Rc<Mask>>,
    opacity: f32,
}

pub(crate) fn skia(c: Color, opacity: f32) -> tiny_skia::Color {
    let q = |v: f32| v.clamp(0.0, 1.0);
    tiny_skia::Color::from_rgba(q(c.r), q(c.g), q(c.b), q(c.a * opacity)).unwrap_or(tiny_skia::Color::TRANSPARENT)
}

/// How far the handles of a curve lie out to make a quarter of a circle.
const ROUND: f32 = 0.552_284_8;

fn rounded(a: Rect, radius: f32) -> Option<Path> {
    let q = radius.min(a.w / 2.0).min(a.h / 2.0).max(0.0);
    let (l, t, r, b, k) = (a.x, a.y, a.right(), a.bottom(), q * (1.0 - ROUND));
    let mut p = PathBuilder::new();
    p.move_to(l + q, t);
    p.line_to(r - q, t);
    p.cubic_to(r - k, t, r, t + k, r, t + q);
    p.line_to(r, b - q);
    p.cubic_to(r, b - k, r - k, b, r - q, b);
    p.line_to(l + q, b);
    p.cubic_to(l + k, b, l, b - k, l, b - q);
    p.line_to(l, t + q);
    p.cubic_to(l, t + k, l + k, t, l + q, t);
    p.close();
    p.finish()
}

impl<'a> Painter<'a> {
    pub fn new(px: &'a RefCell<Pixmap>, fonts: &'a Shared, scale: f32) -> Self {
        let size = (px.borrow().width() as f32 / scale, px.borrow().height() as f32 / scale);
        Self { px, fonts, base: Transform::from_scale(scale, scale), scale, size, seen: rect(0.0, 0.0, size.0, size.1), clips: vec![], mask: None, opacity: 1.0 }
    }
    pub fn shared(&self) -> &'a Shared {
        self.fonts
    }
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// Whether any of `a` shows.
    pub fn sees(&self, a: Rect) -> bool {
        self.opacity > 0.0 && a.x < self.seen.right() && a.right() > self.seen.x && a.y < self.seen.bottom() && a.bottom() > self.seen.y
    }
    fn solid(&self, col: Color) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(skia(col, self.opacity));
        p
    }
    fn gradient(&self, stops: &[(f32, Color)], a: (f32, f32), b: (f32, f32)) -> Option<Paint<'static>> {
        let stops = stops.iter().map(|s| GradientStop::new(s.0, skia(s.1, self.opacity))).collect();
        let shader = LinearGradient::new(Point::from_xy(a.0, a.1), Point::from_xy(b.0, b.1), stops, SpreadMode::Pad, Transform::identity())?;
        Some(Paint { shader, ..Default::default() })
    }
    fn fill_path(&self, path: &Path, paint: &Paint) {
        self.px.borrow_mut().fill_path(path, paint, FillRule::Winding, self.base, self.mask.as_deref());
    }
    fn draw_path(&self, path: &Path, paint: &Paint, width: f32) {
        let line = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.px.borrow_mut().stroke_path(path, paint, &line, self.base, self.mask.as_deref());
    }

    pub fn fill(&self, a: Rect, radius: f32, col: Color) {
        if col.a <= 0.0 || a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        if let Some(p) = rounded(a, radius) {
            self.fill_path(&p, &self.solid(col));
        }
    }
    pub fn fill_gradient(&self, a: Rect, radius: f32, stops: &[(f32, Color)], horizontal: bool) {
        let end = if horizontal { (a.right(), a.y) } else { (a.x, a.bottom()) };
        if let (Some(p), Some(b)) = (rounded(a, radius), self.gradient(stops, (a.x, a.y), end)) {
            self.fill_path(&p, &b);
        }
    }
    pub fn stroke(&self, a: Rect, radius: f32, width: f32, col: Color) {
        if let Some(p) = rounded(a.inset(width / 2.0, width / 2.0), (radius - width / 2.0).max(0.0)) {
            self.draw_path(&p, &self.solid(col), width);
        }
    }
    /// The bright line around glass, which gets weaker from top to bottom.
    pub fn stroke_gradient(&self, a: Rect, radius: f32, width: f32, stops: &[(f32, Color)]) {
        if let (Some(p), Some(b)) = (rounded(a.inset(width / 2.0, width / 2.0), (radius - width / 2.0).max(0.0)), self.gradient(stops, (a.x, a.y), (a.x, a.bottom()))) {
            self.draw_path(&p, &b, width);
        }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, col: Color) {
        self.fill(rect(x - radius, y - radius, radius * 2.0, radius * 2.0), radius, col);
    }
    /// An arc from twelve o'clock, clockwise; `from` and `to` in 0..=1.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, to: f32, col: Color) {
        let len = (to - from).clamp(0.0, 1.0);
        if len <= 0.002 {
            return;
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            ((x + radius * s, y - radius * c), (c, s))
        };
        let parts = (len * 4.0).ceil().max(1.0);
        let step = len / parts;
        // The handles of a curve that covers this much of the circle.
        let k = 4.0 / 3.0 * (step * std::f32::consts::TAU / 4.0).tan() * radius;
        let mut p = PathBuilder::new();
        let (mut a, mut da) = at(from);
        p.move_to(a.0, a.1);
        for i in 1..=parts as u32 {
            let (b, db) = at(from + step * i as f32);
            p.cubic_to(a.0 + da.0 * k, a.1 + da.1 * k, b.0 - db.0 * k, b.1 - db.1 * k, b.0, b.1);
            (a, da) = (b, db);
        }
        if len >= 0.999 {
            p.close();
        }
        if let Some(p) = p.finish() {
            self.draw_path(&p, &self.solid(col), width);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, value: f32, col: Color, track: Color) {
        self.arc(x, y, radius, width, 0.0, 1.0, track);
        self.arc(x, y, radius, width, 0.0, value.clamp(0.0, 1.0), col);
    }
    /// A smooth line through `values` (0..=1, left to right), optionally with a soft fill below.
    pub fn chart(&self, a: Rect, values: &[f32], width: f32, col: Color, fill: bool) {
        if values.len() < 2 {
            return;
        }
        let step = a.w / (values.len() - 1) as f32;
        let p = |i: usize| (a.x + i as f32 * step, a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
        let curve = |s: &mut PathBuilder| {
            for i in 1..values.len() {
                let (p0, p1) = (p(i - 1), p(i));
                let mx = (p0.0 + p1.0) / 2.0;
                s.cubic_to(mx, p0.1, mx, p1.1, p1.0, p1.1);
            }
        };
        if fill {
            let mut s = PathBuilder::new();
            s.move_to(a.x, a.bottom());
            s.line_to(p(0).0, p(0).1);
            curve(&mut s);
            s.line_to(a.right(), a.bottom());
            s.close();
            if let (Some(g), Some(b)) = (s.finish(), self.gradient(&[(0.0, col.alpha(col.a * 0.35)), (1.0, col.alpha(0.0))], (a.x, a.y), (a.x, a.bottom()))) {
                self.fill_path(&g, &b);
            }
        }
        let mut s = PathBuilder::new();
        s.move_to(p(0).0, p(0).1);
        curve(&mut s);
        if let Some(g) = s.finish() {
            self.draw_path(&g, &self.solid(col), width);
        }
    }
    /// One line, vertically centred in `a`, ending with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, a: Rect, t: TextStyle) {
        self.fonts.note_cut(s, a, t);
        if !s.is_empty() && a.w > 0.0 && self.sees(a) {
            self.fonts.draw(&mut self.px.borrow_mut(), self.mask.as_deref(), self.base, self.opacity, s, a, t);
        }
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.fonts.measure(s, size, weight, None).0
    }
    /// How high the text gets when it is broken into lines of this width.
    pub fn height(&self, s: &str, size: f32, weight: u16, w: f32) -> f32 {
        self.fonts.measure(s, size, weight, Some(w)).1
    }
    /// A glyph from the icon font, centred in `a`.
    pub fn icon(&self, glyph: char, a: Rect, size: f32, col: Color) {
        if !self.sees(a) {
            return;
        }
        let (x, y) = a.center_point();
        let at = |points: &[(f32, f32)]| points.iter().map(|p| (x + p.0 * size, y + p.1 * size)).collect::<Vec<_>>();
        match glyph {
            MEMORY => self.memory(a, size, col),
            MOUSE => {
                let line = (size * 0.075).max(1.0);
                self.stroke(rect(x - size * 0.29, y - size * 0.44, size * 0.58, size * 0.88), size * 0.29, line, col);
                self.fill(rect(x - line / 2.0, y - size * 0.26, line, size * 0.2), line / 2.0, col);
            }
            PLAY => self.soft(&at(&[(-0.27, -0.36), (0.38, 0.0), (-0.27, 0.36)]), size * 0.12, col),
            PAUSE => {
                for side in [-0.32, 0.1] {
                    self.fill(rect(x + side * size, y - size * 0.4, size * 0.22, size * 0.8), size * 0.07, col);
                }
            }
            NEXT => {
                self.soft(&at(&[(-0.36, -0.34), (0.16, 0.0), (-0.36, 0.34)]), size * 0.09, col);
                self.fill(rect(x + size * 0.3, y - size * 0.4, size * 0.1, size * 0.8), size * 0.05, col);
            }
            PREV => {
                self.soft(&at(&[(0.36, -0.34), (-0.16, 0.0), (0.36, 0.34)]), size * 0.09, col);
                self.fill(rect(x - size * 0.4, y - size * 0.4, size * 0.1, size * 0.8), size * 0.05, col);
            }
            _ => self.fonts.icon(&mut self.px.borrow_mut(), self.mask.as_deref(), self.base, self.opacity, super::icons::of(glyph), a, size, col),
        }
    }
    /// A filled shape with corners as round as a line of this width.
    fn soft(&self, points: &[(f32, f32)], width: f32, col: Color) {
        let Some(p) = sides(points) else { return };
        // In one go where nothing shines through; a second layer would show otherwise.
        if col.a * self.opacity > 0.99 {
            self.fill_path(&p, &self.solid(col));
            self.draw_path(&p, &self.solid(col), width);
        } else {
            self.layer(col.a, |q| {
                q.fill_path(&p, &q.solid(col.alpha(1.0)));
                q.draw_path(&p, &q.solid(col.alpha(1.0)), width);
            });
        }
    }
    /// Utility: a memory module: a board with three chips, and its contacts below.
    fn memory(&self, a: Rect, size: f32, col: Color) {
        let (w, h, line) = (size * 0.94, size * 0.5, (size * 0.075).max(1.0));
        let board = rect(a.cx() - w / 2.0, a.cy() - h / 2.0 - size * 0.08, w, h);
        self.stroke(board, size * 0.09, line, col);
        let step = w / 4.0;
        for i in 1..=3 {
            self.fill(rect(board.x + step * i as f32 - size * 0.065, board.y + h * 0.3, size * 0.13, h * 0.4), 0.0, col);
        }
        for i in 0..5 {
            self.fill(rect(board.x + w * (0.14 + 0.18 * i as f32) - line / 2.0, board.bottom(), line, size * 0.13), 0.0, col);
        }
    }
    /// Utility: the same, turned clockwise around its middle.
    pub fn icon_turned(&self, glyph: char, a: Rect, size: f32, col: Color, degrees: f32) {
        let k = self.base.sx;
        let n = (size * k * 1.5).ceil().max(1.0) as u32;
        let Some(small) = Pixmap::new(n, n).filter(|_| self.sees(a)) else { return };
        let small = RefCell::new(small);
        let p = Painter::new(&small, self.fonts, k);
        p.icon(glyph, p.area(), size, col);
        let ((x, y), half) = (a.center_point(), n as f32 / 2.0);
        let turned = Transform::from_translate(-half, -half).post_rotate(degrees).post_translate(self.base.tx + x * k, self.base.ty + y * k);
        let how = PixmapPaint { opacity: self.opacity, quality: FilterQuality::Bicubic, ..Default::default() };
        self.px.borrow_mut().draw_pixmap(0, 0, small.borrow().as_ref(), &how, turned, self.mask.as_deref());
    }
    fn picture(&self, b: &Bitmap, whole: Rect, a: Rect, radius: f32, opacity: f32) {
        let k = self.base.sx;
        let Some(path) = rounded(a, radius).filter(|_| self.sees(a) && b.w > 0 && b.h > 0) else { return };
        let Some(img) = b.sized((whole.w * k).round() as u32, (whole.h * k).round() as u32) else { return };
        let m = Transform::from_row(whole.w / img.width() as f32, 0.0, 0.0, whole.h / img.height() as f32, whole.x, whole.y);
        let shader: Shader = Pattern::new(img.as_ref().as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, (self.opacity * opacity).clamp(0.0, 1.0), m);
        self.fill_path(&path, &Paint { shader, ..Default::default() });
    }
    /// The image covering `a` (cropped, never stretched), with rounded corners.
    pub fn image(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32) {
        let k = (a.w / b.w as f32).max(a.h / b.h as f32);
        self.picture(b, a.center(b.w as f32 * k, b.h as f32 * k), a, radius, opacity);
    }
    /// Utility: the image stretched over `whole`, of which only what lies in `a` is shown.
    pub fn image_part(&self, b: &Bitmap, whole: Rect, a: Rect, radius: f32, opacity: f32) {
        self.picture(b, whole, a, radius, opacity);
    }
    /// The whole image inside `a`, keeping its shape.
    pub fn image_fit(&self, b: &Bitmap, a: Rect, opacity: f32) {
        let k = (a.w / b.w as f32).min(a.h / b.h as f32);
        let to = a.center(b.w as f32 * k, b.h as f32 * k);
        self.picture(b, to, to, 0.0, opacity);
    }
    /// Utility: all of the area but a quarter of a circle: what is left between an edge and something round that hangs from it.
    pub fn flare(&self, left: bool, col: Color) {
        let a = self.area();
        let (corner, side, below) = if left { (a.right(), a.x, a.right()) } else { (a.x, a.right(), a.x) };
        let mut s = PathBuilder::new();
        s.move_to(corner, a.y);
        s.line_to(side, a.y);
        s.cubic_to(side + (below - side) * ROUND, a.y, below, a.bottom() - a.h * ROUND, below, a.bottom());
        s.close();
        if let Some(p) = s.finish() {
            self.fill_path(&p, &self.solid(col));
        }
    }
    /// Utility: a filled shape with straight sides.
    pub fn shape(&self, points: &[(f32, f32)], col: Color) {
        if let Some(p) = sides(points) {
            self.fill_path(&p, &self.solid(col));
        }
    }
    fn like(&self, base: Transform, scale: f32, size: (f32, f32), seen: Rect) -> Painter<'_> {
        Painter { px: self.px, fonts: self.fonts, base, scale, size, seen, clips: vec![], mask: self.mask.clone(), opacity: self.opacity }
    }
    /// Draw inside `r` as if it were a painter of its own.
    pub fn inner(&self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        // Things may stick out of `r`, so only the outer limits count.
        draw(&mut self.like(self.base.pre_translate(r.x, r.y), self.scale, (r.w, r.h), self.seen.offset(-r.x, -r.y)));
    }
    /// Utility: draw inside `r`, given in units of this painter, with units of another size.
    pub fn zoomed(&self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) {
        let size = (r.w / k, r.h / k);
        draw(&mut self.like(self.base.pre_translate(r.x, r.y).pre_scale(k, k), self.scale * k, size, rect(0.0, 0.0, size.0, size.1)));
    }
    /// All that `draw` does lies in one layer, which is this strong.
    fn layer(&self, opacity: f32, draw: impl FnOnce(&mut Painter)) {
        let (w, h) = (self.px.borrow().width(), self.px.borrow().height());
        let Some(px) = Pixmap::new(w, h).filter(|_| opacity > 0.004) else { return };
        let px = RefCell::new(px);
        draw(&mut Painter { px: &px, fonts: self.fonts, base: self.base, scale: self.scale, size: self.size, seen: self.seen, clips: vec![], mask: self.mask.clone(), opacity: 1.0 });
        let how = PixmapPaint { opacity: (self.opacity * opacity).min(1.0), ..Default::default() };
        self.px.borrow_mut().draw_pixmap(0, 0, px.borrow().as_ref(), &how, Transform::identity(), None);
    }
    /// Utility: all that is drawn is this strong.
    pub fn faded(&self, opacity: f32, draw: impl FnOnce(&mut Painter)) {
        if opacity >= 0.996 {
            draw(&mut self.like(self.base, self.scale, self.size, self.seen));
        } else {
            self.layer(opacity, draw);
        }
    }
    /// The limits so far, and those of this rounded box.
    fn narrowed(&self, a: Rect, radius: f32) -> Option<Rc<Mask>> {
        let (w, h) = (self.px.borrow().width(), self.px.borrow().height());
        // Nothing left of it: a mask that lets nothing through.
        let mut mask = self.mask.as_deref().cloned().or_else(|| Mask::new(w, h))?;
        match rounded(a, radius).filter(|_| a.w > 0.0 && a.h > 0.0) {
            Some(p) if self.mask.is_some() => mask.intersect_path(&p, FillRule::Winding, true, self.base),
            Some(p) => mask.fill_path(&p, FillRule::Winding, true, self.base),
            None => mask.clear(),
        }
        Some(Rc::new(mask))
    }
    /// Nothing is drawn outside of this rounded box.
    pub fn clipped(&self, a: Rect, radius: f32, draw: impl FnOnce(&mut Painter)) {
        let mut p = self.like(self.base, self.scale, self.size, self.seen);
        p.mask = self.narrowed(a, radius);
        draw(&mut p);
    }
    pub fn clip(&mut self, a: Rect) {
        let mask = self.narrowed(a, 0.0);
        self.clips.push((self.seen, std::mem::replace(&mut self.mask, mask)));
        let s = self.seen;
        let (x, y) = (s.x.max(a.x), s.y.max(a.y));
        self.seen = rect(x, y, (s.right().min(a.right()) - x).max(0.0), (s.bottom().min(a.bottom()) - y).max(0.0));
    }
    pub fn unclip(&mut self) {
        if let Some((seen, mask)) = self.clips.pop() {
            (self.seen, self.mask) = (seen, mask);
        }
    }
}

fn sides(points: &[(f32, f32)]) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut s = PathBuilder::new();
    s.move_to(first.0, first.1);
    rest.iter().for_each(|p| s.line_to(p.0, p.1));
    s.close();
    s.finish()
}
