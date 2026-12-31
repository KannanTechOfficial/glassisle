// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The picture of the keys and the mouse on Linux. The same as `paint.rs` makes
//! with Direct2D, but the shapes are written down as SVG and drawn by resvg.

use std::collections::HashMap;
use std::fmt::Write;

use resvg::{tiny_skia, usvg};

use super::layer::Pen;
use super::layout::{Arrangement, Face, Icon, Layout, MOUSE_ASPECT, face};
use super::picture::{BLACK, GLASS, Palette, Picture, Rgb, WHITE, pressed_of};
use super::presses::Lit;
use super::shapes::{DEAF, MENU, META, MOUSE_BODY, MOUSE_PARTS, MOUSE_TICKS, MUTED};
use crate::keyboard::{KeyboardSettings, parse};

/// The keys without anything pressed, and what is needed to press them.
pub struct Board {
    /// The shadows alone, the keys without letters, and with them.
    shade: Picture,
    bare: Picture,
    idle: Picture,
    keys: Vec<Cap>,
    mouse: Option<Mice>,
    dot: Option<(f32, f32, f32)>,
    /// One key unit.
    unit: f32,
    scale: f32,
    /// Fill and ink of a pressed key.
    pressed: (Rgb, Rgb),
    glass: f32,
    palette: Palette,
    /// A pressed key gets a little smaller.
    moves: bool,
}

/// Left, top, width and height.
type Room = [f32; 4];

struct Cap {
    scan: u16,
    rect: Room,
    face: Face,
}

struct Mice {
    left: f32,
    top: f32,
    /// Pixels of one unit of the drawing.
    size: f32,
    parts: Vec<(u16, &'static str)>,
    ticks: Vec<(u16, &'static str)>,
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Draws what is written in `shapes`.
fn drawn(shapes: &str, width: i32, height: i32) -> Picture {
    let empty = || Picture {
        width,
        height,
        px: vec![0; (width * height * 4) as usize],
    };
    if shapes.is_empty() {
        return empty();
    }
    let text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">{shapes}</svg>"
    );
    let tree = usvg::Tree::from_str(
        &text,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    );
    let map = tiny_skia::Pixmap::new(width as u32, height as u32);
    let (Ok(tree), Some(mut map)) = (tree, map) else {
        return empty();
    };
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut map.as_mut());
    let mut px = map.take();
    for pixel in px.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Picture { width, height, px }
}

fn rounded([x, y, w, h]: Room, radius: f32, how: &str) -> String {
    format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{radius}\" {how}/>")
}

fn inset([x, y, w, h]: Room, by: f32) -> Room {
    [x + by, y + by, w - 2.0 * by, h - 2.0 * by]
}

impl Cap {
    /// Its place and corner, `shrink` smaller.
    fn shape(&self, unit: f32, shrink: f32) -> (Room, f32) {
        let [x, y, w, h] = self.rect;
        let (dx, dy) = (w * shrink / 2.0, h * shrink / 2.0);
        (
            [x + dx, y + dy, w - 2.0 * dx, h - 2.0 * dy],
            0.22 * unit * (1.0 - shrink),
        )
    }

    fn glass(&self, to: &mut String, unit: f32, scale: f32, outlined: bool, alpha: f32) {
        let (room, corner) = self.shape(unit, 0.0);
        let ground = hex(GLASS);
        if outlined {
            let alpha = alpha * 0.5;
            let fill = format!("fill=\"{ground}\" fill-opacity=\"{alpha}\"");
            *to += &rounded(room, corner, &fill);
            let rim = format!(
                "fill=\"none\" stroke=\"#fff\" stroke-width=\"{}\"",
                2.0 * scale
            );
            *to += &rounded(inset(room, scale), (corner - scale).max(0.0), &rim);
            return;
        }
        let fill = format!("fill=\"{ground}\" fill-opacity=\"{alpha}\"");
        *to += &rounded(room, corner, &fill);
        let (id, top, high) = (self.scan, room[1], room[3]);
        let mut shades = |name: &str, stops: &[(f32, f32)], from: f32, till: f32| {
            let _ = write!(
                to,
                "<linearGradient id=\"{name}{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" x2=\"0\" y1=\"{from}\" y2=\"{till}\">"
            );
            for (at, alpha) in stops {
                let _ = write!(
                    to,
                    "<stop offset=\"{at}\" stop-color=\"#fff\" stop-opacity=\"{alpha}\"/>"
                );
            }
            *to += "</linearGradient>";
        };
        shades(
            "l",
            &[(0.0, 0.17), (0.55, 0.02), (1.0, 0.02)],
            top,
            top + high,
        );
        // The rim is brighter at the top, with a line of light below it.
        shades("r", &[(0.0, 0.46), (1.0, 0.26)], top, top + corner * 0.6);
        shades(
            "s",
            &[(0.0, 0.14), (1.0, 0.0)],
            top + scale,
            top + 2.5 * scale,
        );
        *to += &rounded(room, corner, &format!("fill=\"url(#l{id})\""));
        let line =
            |name| format!("fill=\"none\" stroke=\"url(#{name}{id})\" stroke-width=\"{scale}\"");
        *to += &rounded(
            inset(room, scale / 2.0),
            (corner - scale / 2.0).max(0.0),
            &line("r"),
        );
        *to += &rounded(
            inset(room, scale * 1.5),
            (corner - scale * 1.5).max(0.0),
            &line("s"),
        );
    }

    /// What is printed on it, `by` smaller and lower by `down`.
    fn legend(
        &self,
        pen: &mut Pen,
        to: &mut Picture,
        unit: f32,
        by: f32,
        down: f32,
        ink: (Rgb, f32),
    ) {
        let size = unit * by * if self.face.long() { 0.26 } else { 0.36 };
        let [x, y, w, h] = self.rect;
        let ([r, g, b], strength) = ink;
        match &self.face {
            Face::Text(text) => {
                let color = [r, g, b, (strength * 255.0).round() as u8];
                pen.centred(to, text, size, [x, y + down, w, h], color);
            }
            Face::Icon(icon) => {
                let shape = match icon {
                    Icon::Windows => META,
                    Icon::Menu => MENU,
                };
                let side = 1.1 * size;
                let (left, top) = (x + (w - side) / 2.0, y + (h - side) / 2.0 + down);
                let sign = format!(
                    "<path transform=\"translate({left} {top}) scale({})\" fill-rule=\"evenodd\" fill=\"{}\" fill-opacity=\"{strength}\" d=\"{shape}\"/>",
                    side / 16.0,
                    hex([r, g, b]),
                );
                to.under(&drawn(&sign, to.width, to.height));
            }
        }
    }
}

impl Mice {
    /// `shapes`, where one unit is one of the drawing.
    fn placed(&self, shapes: &str) -> String {
        let Self {
            left, top, size, ..
        } = self;
        format!("<g transform=\"translate({left} {top}) scale({size})\">{shapes}</g>")
    }
}

impl Board {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pen: &mut Pen,
        settings: &KeyboardSettings,
        letters: &HashMap<u16, String>,
        layout: &Layout,
        places: &Arrangement,
        scale: f32,
        palette: Palette,
        moves: bool,
        margin: i32,
    ) -> Self {
        let edge = margin as f32;
        let outlined = settings.style == "outline";
        let alpha = f32::from(settings.opacity) / 100.0;
        let unit = places.key as f32;
        let symbols = settings.legends == "symbols";
        let mut keys = Vec::new();
        if let Some((left, top)) = places.keys_at {
            for placed in &layout.keys {
                let cell = 0.05 * unit;
                keys.push(Cap {
                    scan: placed.key.scan,
                    rect: [
                        edge + left as f32 + placed.x as f32 * unit + cell,
                        edge + top as f32 + placed.y as f32 * unit + cell,
                        placed.w as f32 * unit - 2.0 * cell,
                        placed.h as f32 * unit - 2.0 * cell,
                    ],
                    face: face(&placed.key, letters, symbols),
                });
            }
        }
        let mouse = places.mouse_at.map(|(left, top, height)| Mice {
            left: edge + left as f32,
            top: edge + top as f32,
            size: height as f32 * MOUSE_ASPECT as f32 / 96.0,
            parts: MOUSE_PARTS
                .into_iter()
                .filter(|(id, _)| {
                    let side = [parse::MOUSE_X1, parse::MOUSE_X2].contains(id);
                    (settings.wheel || *id != parse::MOUSE_MIDDLE)
                        && (settings.side_buttons || !side)
                })
                .collect(),
            ticks: MOUSE_TICKS.into_iter().filter(|_| settings.wheel).collect(),
        });
        let (w, h) = (
            places.width.ceil() as i32 + 2 * margin,
            places.height.ceil() as i32 + 2 * margin,
        );

        // Whole keys for their shadow, then the glass, then the letters.
        let mut whole = String::new();
        let mut caps = String::new();
        for cap in &keys {
            let (room, corner) = cap.shape(unit, 0.0);
            whole += &rounded(room, corner, "");
            cap.glass(&mut caps, unit, scale, outlined, alpha);
        }
        let solid = drawn(&whole, w, h);
        let shade = if outlined {
            solid.shadow(1.5 * scale, scale, 0.6, true)
        } else {
            solid.shadow((0.08 * unit).max(0.3), 0.06 * unit, 0.4, true)
        };
        let mut bare = shade.clone();
        bare.under(&drawn(&caps, w, h));
        if let Some(mouse) = &mouse {
            let (glass, rim, wide) = if outlined {
                (alpha * 0.5, 1.0, 2.4)
            } else {
                (alpha, 0.55, 1.6)
            };
            let how = format!(
                "fill=\"{}\" fill-opacity=\"{glass}\" stroke=\"#fff\" stroke-opacity=\"{rim}\" stroke-width=\"{wide}\" stroke-linejoin=\"round\"",
                hex(GLASS)
            );
            let shapes: String = std::iter::once(MOUSE_BODY)
                .chain(mouse.parts.iter().map(|(_, d)| *d))
                .map(|d| format!("<path d=\"{d}\" {how}/>"))
                .collect();
            let faces = drawn(&mouse.placed(&shapes), w, h);
            bare.under(&faces.shadow(2.0 * scale, 2.0 * scale, 0.4, false));
            bare.under(&faces);
        }
        let mut legends = drawn("", w, h);
        for cap in &keys {
            cap.legend(pen, &mut legends, unit, 1.0, 0.0, (WHITE, 1.0));
        }
        let mut idle = bare.clone();
        idle.under(&legends.shadow(scale, scale, 0.75, false));
        idle.under(&legends);
        Self {
            shade,
            bare,
            idle,
            keys,
            mouse,
            dot: places
                .dot
                .map(|(x, y, size)| (edge + x as f32, edge + y as f32, size as f32)),
            unit: if places.keys_at.is_some() {
                unit
            } else {
                places.mouse as f32
            },
            scale,
            pressed: pressed_of(&settings.pressed_color, &palette),
            glass: alpha,
            palette,
            moves,
        }
    }

    /// The board with what is pressed now. `voice`: the call, 0 to 4.
    pub fn press(&self, pen: &mut Pen, lit: impl Fn(u16) -> Lit, voice: u8) -> Picture {
        let mut done = self.idle.clone();
        let (fill, ink) = self.pressed;
        let active: Vec<(&Cap, Lit)> = self
            .keys
            .iter()
            .map(|cap| (cap, lit(cap.scan)))
            .filter(|(_, lit)| *lit != Lit::default())
            .collect();
        let mut shapes = String::new();
        for (cap, lit) in &active {
            done.take_part(if lit.down { &self.shade } else { &self.bare }, cap.rect);
            let strength = if lit.down {
                1.0
            } else if lit.on {
                0.82 + 0.18 * lit.fading
            } else {
                lit.fading
            };
            let small = self.small(*lit);
            let (mut room, corner) = cap.shape(self.unit, 0.05 * small);
            room[1] += self.scale * small;
            let how = format!("fill=\"{}\" fill-opacity=\"{strength}\"", hex(fill));
            shapes += &rounded(room, corner, &how);
            if lit.on {
                let size = 0.07 * self.unit;
                let off = 0.1 * self.unit + size;
                let _ = write!(
                    shapes,
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{size}\" fill=\"{}\"/>",
                    room[0] + room[2] - off,
                    room[1] + off,
                    hex(ink)
                );
            }
        }
        if let Some(mouse) = &self.mouse {
            let mut on = String::new();
            let strength = |id| {
                let lit = lit(id);
                Some(if lit.down { 1.0 } else { lit.fading }).filter(|by| *by > 0.0)
            };
            for (id, d) in &mouse.parts {
                if let Some(by) = strength(*id) {
                    let _ = write!(
                        on,
                        "<path d=\"{d}\" fill=\"{}\" fill-opacity=\"{by}\"/>",
                        hex(fill)
                    );
                }
            }
            for (id, d) in &mouse.ticks {
                if let Some(by) = strength(*id) {
                    let _ = write!(
                        on,
                        "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"{by}\" stroke-width=\"3.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                        hex(fill)
                    );
                }
            }
            if !on.is_empty() {
                shapes += &mouse.placed(&on);
            }
        }
        if let Some(dot) = self.dot.filter(|_| voice > 0) {
            self.voice(&mut shapes, voice, dot);
        }
        if !shapes.is_empty() {
            done.under(&drawn(&shapes, done.width, done.height));
        }
        for (cap, lit) in &active {
            let small = self.small(*lit);
            let by = 1.0 - 0.05 * small;
            let quiet = !lit.down && !lit.on;
            if quiet {
                cap.legend(pen, &mut done, self.unit, by, self.scale, (BLACK, 0.6));
            }
            let ink = if quiet { WHITE } else { ink };
            cap.legend(
                pen,
                &mut done,
                self.unit,
                by,
                self.scale * small,
                (ink, 1.0),
            );
        }
        done
    }

    /// How far a key is pressed in, 0 to 1.
    fn small(&self, lit: Lit) -> f32 {
        match (self.moves, lit.down) {
            (false, _) => 0.0,
            (true, true) => 1.0,
            (true, false) => lit.fading,
        }
    }

    /// The call, as Discord's tray icon shows it.
    fn voice(&self, to: &mut String, state: u8, (x, y, size): (f32, f32, f32)) {
        let (half, scale) = (size / 2.0, self.scale);
        let good = hex(self.palette.good);
        let mut ring = |radius: f32, how: String| {
            let _ = write!(to, "<circle cx=\"{x}\" cy=\"{y}\" r=\"{radius}\" {how}/>");
        };
        let line = |color: &str, alpha: f32, wide: f32| {
            format!(
                "fill=\"none\" stroke=\"{color}\" stroke-opacity=\"{alpha}\" stroke-width=\"{wide}\""
            )
        };
        let full = |color: &str, alpha: f32| format!("fill=\"{color}\" fill-opacity=\"{alpha}\"");
        if state == 2 {
            // Light around it, which gets weaker away from its edge.
            let reach = 0.4 * self.unit;
            for step in 0..6 {
                let part = (step as f32 + 0.5) / 6.0;
                let alpha = 0.4 * (1.0 - part).powi(2);
                ring(half + reach * part, line(&good, alpha, reach / 6.0));
            }
            ring(half + scale, line(&good, 0.45, 2.0 * scale));
        }
        ring(half, full(&hex(GLASS), self.glass.max(0.72)));
        ring(half - scale / 2.0, line("#fff", 0.3, scale));
        let disc = 0.29 * size;
        match state {
            1 => {
                ring(disc, full(&good, 0.35));
                ring(disc - scale, line(&good, 0.6, 2.0 * scale));
            }
            2 => ring(disc, full(&good, 1.0)),
            _ => {
                let side = 0.56 * size;
                let _ = write!(
                    to,
                    "<path transform=\"translate({} {}) scale({})\" d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    x - side / 2.0,
                    y - side / 2.0,
                    side / 24.0,
                    if state == 3 { MUTED } else { DEAF },
                    hex(self.palette.bad)
                );
            }
        }
    }
}

impl Picture {
    /// Takes this part of `from`, which has the same size.
    fn take_part(&mut self, from: &Self, [x, y, w, h]: Room) {
        let across = (
            x.floor().max(0.0) as i32,
            ((x + w).ceil() as i32).min(self.width),
        );
        let along = (
            y.floor().max(0.0) as i32,
            ((y + h).ceil() as i32).min(self.height),
        );
        for row in along.0..along.1 {
            let at = |x: i32| ((row * self.width + x) * 4) as usize;
            let part = at(across.0)..at(across.1);
            self.px[part.clone()].copy_from_slice(&from.px[part]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Part, arranged, layout_keys};
    use super::*;

    /// Writes it to a file as well when `KEYS_PICTURE` names one.
    #[test]
    fn a_pressed_key_is_lit_and_the_others_are_not() {
        let mut pen = Pen::new();
        let settings = KeyboardSettings::default();
        let layout = layout_keys(&settings.keys);
        let places = arranged(&settings, &layout, (1920.0, 1080.0), 1.0, Part::Both);
        let palette = Palette::of("green", true);
        let letters = HashMap::new();
        let board = Board::new(
            &mut pen, &settings, &letters, &layout, &places, 1.0, palette, true, 18,
        );
        let w_key = 0x11;
        let down = |id| Lit {
            down: id == w_key || id == parse::MOUSE_LEFT,
            on: id == parse::CAPS_LOCK,
            ..Lit::default()
        };
        let done = board.press(&mut pen, down, 3);
        let at = |scan: u16| {
            let [x, y, w, _] = board.keys.iter().find(|cap| cap.scan == scan).unwrap().rect;
            // Beside the letter.
            let (x, y) = ((x + w * 0.5) as i32, y as i32 + 5);
            let at = ((y * done.width + x) * 4) as usize;
            [done.px[at + 2], done.px[at + 1], done.px[at]]
        };
        assert_eq!(at(w_key), palette.pressed);
        assert_ne!(at(0x10), palette.pressed);
        if let Some(file) = std::env::var_os("KEYS_PICTURE") {
            let mut map = tiny_skia::Pixmap::new(done.width as u32, done.height as u32).unwrap();
            map.fill(tiny_skia::Color::from_rgba8(70, 110, 150, 255));
            let mut under = Picture {
                px: map.data().to_vec(),
                ..done.clone()
            };
            under
                .px
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.swap(0, 2));
            under.under(&done);
            under
                .px
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p.swap(0, 2));
            map.data_mut().copy_from_slice(&under.px);
            map.save_png(file).unwrap();
        }
    }
}
