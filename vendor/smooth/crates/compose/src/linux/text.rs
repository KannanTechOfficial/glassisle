//! Text and icons with cosmic-text, in place of DirectWrite.
use super::painter::{Align, TextStyle};
use cosmic_text::{fontdb, Attrs, Buffer, CacheKey, Cursor, Ellipsize, EllipsizeHeightLimit, Family, FeatureTag, FontFeatures, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use tiny_skia::{Mask, Pixmap, Transform};

/// The typefaces to look for, the best first. The one of Windows may not be given away.
const FAMILIES: [&str; 4] = ["Inter Variable", "Inter", "Noto Sans", "DejaVu Sans"];
/// A line is this much higher than its letters, as with the typeface of Windows.
const LINE: f32 = 1.33;
/// Its small letters are higher and its text is wider than with Segoe UI; this is between what each of them would need.
const INTER: f32 = 0.9;
/// Those icons are drawn in a square of 20 with a wide margin and thin lines; those of Windows fill one of 16.
const ICON: f32 = 1.16;
/// The coloured signs, which are asked for by name: other fonts have pale drawings of some of them.
const EMOJI: &str = "Noto Color Emoji";

fn is_emoji(c: char) -> bool {
    matches!(c, '\u{2600}'..='\u{27BF}' | '\u{2B00}'..='\u{2BFF}' | '\u{1F000}'..='\u{1FAFF}' | '\u{FE0F}' | '\u{200D}')
}

/// The size of a line of text, by its text, size and weight.
type Widths = HashMap<(String, u32, u16), (f32, f32)>;

/// Fonts; the same for everything that is drawn.
pub struct Shared {
    fonts: RefCell<FontSystem>,
    glyphs: RefCell<SwashCache>,
    /// The one that is used, and the one to use when none is chosen.
    family: RefCell<String>,
    own: String,
    /// How large its letters have to be to look as large as those of Windows.
    fit: Cell<f32>,
    icons: String,
    locale: RefCell<String>,
    widths: RefCell<Widths>,
    /// Texts that did not fit where they were drawn, once somebody asked for them.
    cut: RefCell<Option<std::collections::BTreeSet<String>>>,
}

/// The room a text has.
enum Fit {
    Free,
    Line(f32),
    /// Broken into lines this wide, together at most this high.
    Lines(f32, Option<f32>),
}

impl Shared {
    /// `icons`: the file of the icon font.
    pub fn new(icons: &'static [u8]) -> Self {
        let mut fonts = FontSystem::new();
        let ids = fonts.db_mut().load_font_source(fontdb::Source::Binary(std::sync::Arc::new(icons)));
        let icons = ids.first().and_then(|id| fonts.db().face(*id)).and_then(|f| f.families.first()).map_or(String::new(), |f| f.0.clone());
        let has = |name: &str| fonts.db().faces().any(|f| f.families.iter().any(|x| x.0 == name));
        let family = FAMILIES.iter().find(|n| has(n)).map_or(String::new(), |n| n.to_string());
        let all = Self {
            fonts: RefCell::new(fonts),
            glyphs: RefCell::new(SwashCache::new()),
            family: Default::default(),
            own: family,
            fit: Cell::new(1.0),
            icons,
            locale: Default::default(),
            widths: Default::default(),
            cut: Default::default(),
        };
        all.set_family("");
        all
    }
    /// Empty name: the best of those that are here.
    pub fn set_family(&self, name: &str) {
        let name = if !name.is_empty() && self.has_family(name) { name.to_string() } else { self.own.clone() };
        // Inter is drawn larger and wider than the typeface of Windows at the same size.
        self.fit.set(if name.starts_with("Inter") { INTER } else { 1.0 });
        *self.family.borrow_mut() = name;
        self.widths.borrow_mut().clear();
    }
    pub fn has_family(&self, name: &str) -> bool {
        self.fonts.borrow().db().faces().any(|f| f.families.iter().any(|x| x.0 == name))
    }
    /// A tag such as `ja-JP`.
    pub fn set_locale(&self, tag: &str) {
        if *self.locale.borrow() == tag {
            return;
        }
        *self.locale.borrow_mut() = tag.into();
        let mut fonts = self.fonts.borrow_mut();
        let old = std::mem::replace(&mut *fonts, FontSystem::new_with_locale_and_db(String::new(), fontdb::Database::new()));
        *fonts = FontSystem::new_with_locale_and_db(tag.into(), old.into_locale_and_db().1);
        self.widths.borrow_mut().clear();
    }
    /// Texts that were drawn since the last call and had to be cut. Nothing is collected before the first one.
    pub fn cut(&self) -> Vec<String> {
        self.cut.replace(Some(Default::default())).into_iter().flatten().collect()
    }
    pub(super) fn note_cut(&self, s: &str, a: Rect, t: TextStyle) {
        if let Some(cut) = self.cut.borrow_mut().as_mut() {
            let (w, h) = self.measure(s, t.size, t.weight, t.wrap.then_some(a.w));
            if a.w > 0.0 && if t.wrap { h > a.h + 0.5 } else { w > a.w + 0.5 } {
                cut.insert(s.to_string());
            }
        }
    }
    fn layout(&self, text: &str, size: f32, weight: u16, icon: bool, fit: Fit) -> Buffer {
        let fonts = &mut self.fonts.borrow_mut();
        let family = self.family.borrow();
        let name = if icon { &self.icons } else { &*family };
        let mut attrs = Attrs::new().family(if name.is_empty() { Family::SansSerif } else { Family::Name(name) }).weight(Weight(weight));
        if !icon {
            // Figures of equal width, so clocks and percentages do not wobble.
            let mut tabular = FontFeatures::new();
            tabular.enable(FeatureTag::new(b"tnum"));
            attrs = attrs.font_features(tabular);
        }
        let k = if icon { 1.0 } else { self.fit.get() };
        let mut b = Buffer::new(fonts, Metrics::new((size * k).max(0.1), (size * LINE).max(0.1)));
        let (wrap, dots, w) = match fit {
            Fit::Free => (Wrap::None, None, None),
            Fit::Line(w) => (Wrap::None, Some(EllipsizeHeightLimit::Lines(1)), Some(w)),
            Fit::Lines(w, h) => (Wrap::WordOrGlyph, h.map(EllipsizeHeightLimit::Height), Some(w)),
        };
        b.set_wrap(wrap);
        if let Some(d) = dots {
            b.set_ellipsize(Ellipsize::End(d));
        }
        b.set_size(w, None);
        if !icon && text.contains(is_emoji) {
            let coloured = attrs.clone().family(Family::Name(EMOJI)).weight(Weight(400));
            let mut spans: Vec<(&str, Attrs)> = vec![];
            let mut from = 0;
            let mut was = None;
            for (i, c) in text.char_indices() {
                let now = is_emoji(c);
                if was.is_some_and(|w| w != now) {
                    spans.push((&text[from..i], if now { attrs.clone() } else { coloured.clone() }));
                    from = i;
                }
                was = Some(now);
            }
            spans.push((&text[from..], if was == Some(true) { coloured } else { attrs.clone() }));
            b.set_rich_text(spans, &attrs, Shaping::Advanced, None);
        } else {
            b.set_text(text, &attrs, Shaping::Advanced, None);
        }
        b.shape_until_scroll(fonts, false);
        b
    }
    /// Width and height of one line, or of a wrapped paragraph.
    pub fn measure(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        let key = (text.to_string(), (size * 100.0) as u32, weight);
        if let Some(m) = self.widths.borrow().get(&key).filter(|_| wrap.is_none()) {
            return *m;
        }
        let b = self.layout(text, size, weight, false, wrap.map_or(Fit::Free, |w| Fit::Lines(w, None)));
        let (w, lines) = b.layout_runs().fold((0f32, 0), |s, r| (s.0.max(r.line_w), s.1 + 1));
        let out = (w, lines.max(1) as f32 * size * LINE);
        if wrap.is_none() {
            let mut all = self.widths.borrow_mut();
            if all.len() > 2000 {
                all.clear();
            }
            all.insert(key, out);
        }
        out
    }
    /// Where the lines of the text begin, in bytes.
    fn starts(text: &str) -> Vec<usize> {
        std::iter::once(0).chain(text.match_indices('\n').map(|m| m.0 + 1)).collect()
    }
    /// The number of a character as the place in its line.
    fn cursor(text: &str, at: usize) -> Cursor {
        let byte = text.char_indices().nth(at).map_or(text.len(), |c| c.0);
        let starts = Self::starts(text);
        let line = starts.partition_point(|s| *s <= byte) - 1;
        Cursor::new(line, byte - starts[line])
    }
    /// Which character is at `x`.
    pub fn char_at(&self, text: &str, size: f32, weight: u16, x: f32) -> usize {
        self.char_of(&self.layout(text, size, weight, false, Fit::Free), text, x, 1.0)
    }
    fn char_of(&self, b: &Buffer, text: &str, x: f32, y: f32) -> usize {
        let Some(c) = b.hit(x, y) else { return 0 };
        let byte = Self::starts(text).get(c.line).map_or(text.len(), |s| s + c.index);
        text.char_indices().take_while(|t| t.0 < byte).count()
    }
    /// Utility: which character of a paragraph `w` wide is at this point.
    pub fn char_in(&self, text: &str, size: f32, weight: u16, w: f32, x: f32, y: f32) -> usize {
        self.char_of(&self.layout(text, size, weight, false, Fit::Lines(w, None)), text, x, y)
    }
    /// Utility: where the caret stands before character `at` of such a paragraph, and how high it is.
    pub fn caret_in(&self, text: &str, size: f32, weight: u16, w: f32, at: usize) -> Rect {
        let b = self.layout(text, size, weight, false, Fit::Lines(w, None));
        let (x, y) = b.cursor_position(&Self::cursor(text, at)).unwrap_or_default();
        rect(x, y, 0.0, size * LINE)
    }
    /// Utility: the boxes behind the characters `from..to` of such a paragraph.
    pub fn marked_in(&self, text: &str, size: f32, weight: u16, w: f32, from: usize, to: usize) -> Vec<Rect> {
        if to <= from {
            return vec![];
        }
        let b = self.layout(text, size, weight, false, Fit::Lines(w, None));
        let (from, to) = (Self::cursor(text, from), Self::cursor(text, to));
        let inside = b.layout_runs().filter(|r| (from.line..=to.line).contains(&r.line_i));
        inside.flat_map(|r| r.highlight(from, to).map(|(x, w)| rect(x, r.line_top, w.max(3.0), r.line_height)).collect::<Vec<_>>()).collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&self, px: &mut Pixmap, mask: Option<&Mask>, base: Transform, opacity: f32, s: &str, a: Rect, t: TextStyle) {
        let (fit, top) = if t.wrap {
            (Fit::Lines(a.w, Some(a.h.max(t.size * LINE))), a.y)
        } else {
            let w = self.measure(s, t.size, t.weight, None).0;
            (if w > a.w + 0.5 { Fit::Line(a.w) } else { Fit::Free }, a.cy() - t.size * LINE / 2.0)
        };
        let b = self.layout(s, t.size, t.weight, false, fit);
        let left = |w: f32| match t.align {
            Align::Left => a.x,
            Align::Center => a.cx() - w.min(a.w) / 2.0,
            Align::Right => a.right() - w.min(a.w),
        };
        self.put(px, mask, base, opacity, &b, left, top, t.color);
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn icon(&self, px: &mut Pixmap, mask: Option<&Mask>, base: Transform, opacity: f32, glyph: char, a: Rect, size: f32, col: Color) {
        let size = size * ICON;
        let mut one = [0; 4];
        let b = self.layout(glyph.encode_utf8(&mut one), size, 400, true, Fit::Free);
        let w = b.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
        // Its picture fills the square of its size, whatever the font says about lines.
        let Some(run) = b.layout_runs().next() else { return };
        self.put(px, mask, base, opacity, &b, |_| a.cx() - w / 2.0, a.cy() + size / 2.0 - run.line_y, col);
    }
    #[allow(clippy::too_many_arguments)]
    fn put(&self, px: &mut Pixmap, mask: Option<&Mask>, base: Transform, opacity: f32, b: &Buffer, left: impl Fn(f32) -> f32, top: f32, col: Color) {
        let (fonts, glyphs) = (&mut self.fonts.borrow_mut(), &mut self.glyphs.borrow_mut());
        let k = base.sx;
        let mut line = None;
        for run in b.layout_runs() {
            // The space a line was broken at goes to the next one. There it would push the words to the right.
            let goes_on = line.replace(run.line_i) == Some(run.line_i);
            let blank = run.glyphs.iter().take_while(|g| goes_on && run.text.get(g.start..g.end).is_some_and(|t| t.trim().is_empty())).count();
            let room: f32 = run.glyphs[..blank].iter().map(|g| g.w).sum();
            let from = (base.tx + (left(run.line_w - room) - room) * k, base.ty + (top + run.line_y) * k);
            for g in &run.glyphs[blank..] {
                let p = g.physical(from, k);
                self.glyph(px, mask, fonts, glyphs, p.cache_key, (p.x, p.y), col, opacity);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn glyph(&self, px: &mut Pixmap, mask: Option<&Mask>, fonts: &mut FontSystem, glyphs: &mut SwashCache, key: CacheKey, at: (i32, i32), col: Color, opacity: f32) {
        let Some(img) = glyphs.get_image(fonts, key) else { return };
        let (w, h) = (px.width() as i32, px.height() as i32);
        let (left, top) = (at.0 + img.placement.left, at.1 - img.placement.top);
        let a = (col.a * opacity).clamp(0.0, 1.0);
        let data = px.data_mut();
        for row in 0..img.placement.height as i32 {
            for column in 0..img.placement.width as i32 {
                let (x, y) = (left + column, top + row);
                if x < 0 || y < 0 || x >= w || y >= h {
                    continue;
                }
                let i = (y * w + x) as usize;
                let from = (row * img.placement.width as i32 + column) as usize;
                let kept = mask.map_or(1.0, |m| m.data()[i] as f32 / 255.0);
                // What is laid over: premultiplied, 0..=255.
                let (src, cover) = match img.content {
                    SwashContent::Mask => {
                        let v = img.data[from] as f32 / 255.0 * a * kept;
                        ([col.r * v * 255.0, col.g * v * 255.0, col.b * v * 255.0], v)
                    }
                    SwashContent::Color => {
                        let c = &img.data[from * 4..from * 4 + 4];
                        let v = c[3] as f32 / 255.0 * opacity * kept;
                        ([c[0] as f32 * v, c[1] as f32 * v, c[2] as f32 * v], v)
                    }
                    SwashContent::SubpixelMask => continue,
                };
                if cover <= 0.0 {
                    continue;
                }
                let d = &mut data[i * 4..i * 4 + 4];
                for c in 0..3 {
                    d[c] = (src[c] + d[c] as f32 * (1.0 - cover)).round().min(255.0) as u8;
                }
                d[3] = (cover * 255.0 + d[3] as f32 * (1.0 - cover)).round().min(255.0) as u8;
                // A colour is never stronger than what it covers.
                let most = d[3];
                d[..3].iter_mut().for_each(|v| *v = (*v).min(most));
            }
        }
    }
}
