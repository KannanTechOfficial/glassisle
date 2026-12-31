// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What the statistics look like on every system: colours, sizes, where each
//! piece of text goes, and the shadow behind it.

use super::readout::{Line, side_by_side};
use crate::overlay::OverlaySettings;

pub type Rgb = [u8; 3];
pub const WHITE: Rgb = [255, 255, 255];
pub const BLACK: Rgb = [0, 0, 0];
pub const GREEN: Rgb = [0x7d, 0xff, 0x6b];
pub const CYAN: Rgb = [0x5c, 0xe1, 0xff];
pub const YELLOW: Rgb = [0xff, 0xd8, 0x4d];

/// The glass of the keys, and what is written on a light pressed one.
pub const GLASS: Rgb = [24, 27, 36];
const INK: Rgb = [0x0b, 0x0d, 0x12];

/// The shadows behind the letters: how wide, how much lower and how dark.
pub const SHADOWS: [(f32, f32, f32); 2] = [(3.0, 0.0, 0.6), (1.0, 1.0, 0.9)];

/// What depends on the look of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The accent on this light or dark app, and the strong one of a pressed key.
    pub accent: Rgb,
    pub pressed: Rgb,
    pub good: Rgb,
    pub bad: Rgb,
}

impl Palette {
    /// As in tokens.css.
    pub fn of(theme: &str, dark: bool) -> Self {
        let (light, bright) = match theme {
            "blue" => ([0x0a, 0x6c, 0xff], [0x7c, 0xb3, 0xff]),
            "violet" => ([0x7c, 0x4d, 0xff], [0xc4, 0xb5, 0xfd]),
            "cyan" => ([0x08, 0x91, 0xb2], [0x67, 0xe8, 0xf9]),
            "ember" => ([0xe5, 0x48, 0x4d], [0xfd, 0xa4, 0xaf]),
            "lime" => ([0x3f, 0x7d, 0x0b], [0xbe, 0xf2, 0x64]),
            "amber" => ([0xb2, 0x6b, 0x00], [0xfc, 0xd3, 0x4d]),
            _ => ([0x12, 0xa1, 0x50], [0x86, 0xef, 0xac]),
        };
        Self {
            accent: if dark { bright } else { light },
            pressed: light,
            good: if dark { [74, 222, 128] } else { [22, 163, 74] },
            bad: if dark { [251, 113, 133] } else { [220, 53, 69] },
        }
    }
}

/// Pixels in memory: blue, green, red and alpha, already multiplied by it.
#[derive(Clone, Default)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub px: Vec<u8>,
}

impl Picture {
    /// Lays `upper` over this one, which has the same size.
    pub fn under(&mut self, upper: &Self) {
        for (low, high) in self
            .px
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(upper.px.as_chunks::<4>().0.iter())
        {
            let through = 255 - u32::from(high[3]);
            if through == 255 {
                continue;
            }
            for (l, h) in low.iter_mut().zip(high) {
                *l = (u32::from(*h) + (u32::from(*l) * through + 127) / 255).min(255) as u8;
            }
        }
    }

    /// The black shadow of this picture: `sigma` wide, `down` lower, `strength`
    /// dark. `clear`: none of it where the picture itself is.
    pub fn shadow(&self, sigma: f32, down: f32, strength: f32, clear: bool) -> Self {
        let (w, h) = (self.width as usize, self.height as usize);
        let reach = (sigma * 3.0).ceil().max(1.0) as usize;
        let kernel: Vec<f32> = {
            let raw: Vec<f32> = (0..=2 * reach)
                .map(|i| (-(i as f32 - reach as f32).powi(2) / (2.0 * sigma * sigma)).exp())
                .collect();
            let sum: f32 = raw.iter().sum();
            raw.iter().map(|v| v / sum).collect()
        };
        let mask: Vec<f32> = self
            .px
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| f32::from(p[3]) / 255.0)
            .collect();
        let mut across = vec![0.0f32; w * h];
        for y in 0..h {
            let row = &mask[y * w..(y + 1) * w];
            if row.iter().all(|v| *v == 0.0) {
                continue;
            }
            for x in 0..w {
                let from = x.saturating_sub(reach);
                let to = (x + reach).min(w - 1);
                across[y * w + x] = (from..=to).map(|i| row[i] * kernel[i + reach - x]).sum();
            }
        }
        let down = down.round() as isize;
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            let middle = y as isize - down;
            for x in 0..w {
                let mut sum = 0.0;
                for (k, weight) in kernel.iter().enumerate() {
                    let row = middle + k as isize - reach as isize;
                    if (0..h as isize).contains(&row) {
                        sum += across[row as usize * w + x] * weight;
                    }
                }
                let left = if clear { 1.0 - mask[y * w + x] } else { 1.0 };
                px[(y * w + x) * 4 + 3] = (sum * strength * left * 255.0).round() as u8;
            }
        }
        Self {
            width: self.width,
            height: self.height,
            px,
        }
    }

    #[cfg(all(test, windows))]
    pub fn pixels(&self) -> &[u8] {
        &self.px
    }
}

/// Fill and ink of a pressed key.
pub fn pressed_of(color: &str, palette: &Palette) -> (Rgb, Rgb) {
    match color {
        "white" => (WHITE, INK),
        "green" => (GREEN, INK),
        "cyan" => (CYAN, INK),
        "yellow" => (YELLOW, INK),
        _ => (palette.pressed, WHITE),
    }
}

/// The colour of the text.
pub fn ink_of(settings: &OverlaySettings, palette: &Palette) -> Rgb {
    match settings.font_color.as_str() {
        "accent" => palette.accent,
        "green" => GREEN,
        "cyan" => CYAN,
        "yellow" => YELLOW,
        _ => WHITE,
    }
}

/// How high the letters are.
pub fn letters_of(settings: &OverlaySettings) -> f32 {
    match settings.font_size.as_str() {
        "small" => 12.0,
        "large" => 18.0,
        _ => 14.0,
    }
}

/// One text, and where it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub faint: bool,
    pub x: f32,
    pub row: usize,
    pub width: f32,
}

/// All of them, how wide they are together and how many rows. `width_of` a
/// text, which may be a bold one.
pub fn set(
    lines: &[Line],
    layout: &str,
    size: f32,
    mut width_of: impl FnMut(&str, bool) -> f32,
) -> (Vec<Piece>, f32, usize) {
    let mut pieces = Vec::new();
    if layout == "stacked" {
        let labels = lines
            .iter()
            .map(|line| width_of(line.label, false))
            .fold(0.0, f32::max);
        let values: Vec<f32> = lines
            .iter()
            .map(|line| width_of(&line.value, true))
            .collect();
        let width = labels + 2.2 * size + values.iter().copied().fold(0.0, f32::max);
        for (row, line) in lines.iter().enumerate() {
            pieces.push(Piece {
                text: line.label.to_owned(),
                bold: false,
                faint: false,
                x: 0.0,
                row,
                width: labels,
            });
            pieces.push(Piece {
                text: line.value.clone(),
                bold: true,
                faint: false,
                x: width - values[row],
                row,
                width: values[row],
            });
        }
        return (pieces, width, lines.len());
    }
    let mut width = 0.0;
    let all = side_by_side(lines, layout == "double");
    let rows = all.len();
    for (row, runs) in all.into_iter().enumerate() {
        let mut x = 0.0;
        for run in runs {
            x += run.before * size;
            let wide = width_of(&run.text, run.bold);
            pieces.push(Piece {
                text: run.text,
                bold: run.bold,
                faint: run.faint,
                x,
                row,
                width: wide,
            });
            x += wide + run.after * size;
        }
        width = f32::max(width, x);
    }
    (pieces, width, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_end_at_the_same_place() {
        let line = |label, value: &str| Line {
            label,
            group: "CPU",
            value: value.to_owned(),
        };
        let lines = [line("CPU", "8 %"), line("CPU TEMP", "43 °C")];
        let wide = |text: &str, _| text.chars().count() as f32 * 10.0;
        let (pieces, width, rows) = set(&lines, "stacked", 10.0, wide);
        assert_eq!((rows, width), (2, 80.0 + 22.0 + 50.0));
        assert!(
            pieces
                .iter()
                .filter(|piece| piece.bold)
                .all(|piece| piece.x + piece.width == width)
        );
        assert_eq!(set(&lines, "linear", 10.0, wide).2, 1);
    }
}
