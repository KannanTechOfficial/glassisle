// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! A colour profile for a monitor (ICC.1, version 4.3), written by hand: an
//! ordinary sRGB one with a ramp for the graphics card in it (`vcgt`).
//!
//! The desktop turns every colour into what the monitor needs for it. If the
//! profile says that the red of the monitor is paler than it is, the desktop
//! asks for more of it. That is how the colours get stronger here, and turn.

use crate::grade::Ramp;

type Matrix = [[f64; 3]; 3];

/// Red, green and blue of sRGB next to each other, for the light of paper (D50).
const SRGB: Matrix = [
    [0.436_065_67, 0.385_147_09, 0.143_066_41],
    [0.222_488_40, 0.716_873_17, 0.060_607_91],
    [0.013_916_02, 0.097_076_42, 0.714_096_07],
];
const D50: [f64; 3] = [0.964_202_88, 1.0, 0.824_905_40];
/// From the white of a monitor (D65) to that of paper.
const ADAPT: Matrix = [
    [1.047_88, 0.022_92, -0.050_19],
    [0.029_59, 0.990_48, -0.017_06],
    [-0.009_25, 0.015_08, 0.751_68],
];

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|y| std::array::from_fn(|x| (0..3).map(|i| a[y][i] * b[i][x]).sum()))
}

/// Away from grey, or towards it. Grey stays grey.
fn saturate(by: f64) -> Matrix {
    let whole: f64 = SRGB[1].iter().sum();
    let light = SRGB[1].map(|part| part / whole);
    std::array::from_fn(|y| {
        std::array::from_fn(|x| light[x] * (1.0 - by) + if x == y { by } else { 0.0 })
    })
}

/// Around grey, by degrees.
fn turn(degrees: f64) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (part, side) = ((1.0 - cos) / 3.0, sin / 3f64.sqrt());
    [
        [cos + part, part - side, part + side],
        [part + side, cos + part, part - side],
        [part - side, part + side, cos + part],
    ]
}

fn fixed(value: f64) -> [u8; 4] {
    ((value * 65536.0).round() as i32).to_be_bytes()
}

fn tag(kind: &[u8; 4], body: impl IntoIterator<Item = u8>) -> Vec<u8> {
    let mut all = kind.to_vec();
    all.extend([0; 4]);
    all.extend(body);
    all.resize(all.len().next_multiple_of(4), 0);
    all
}

fn words(text: &str) -> Vec<u8> {
    let letters: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut body = Vec::new();
    for number in [1u32, 12] {
        body.extend(number.to_be_bytes());
    }
    body.extend(b"enUS");
    body.extend((letters.len() as u32).to_be_bytes());
    body.extend(28u32.to_be_bytes());
    body.extend(letters);
    tag(b"mluc", body)
}

/// `saturation`: 1 changes nothing. `hue` in degrees.
pub fn write(ramp: &Ramp, saturation: f64, hue: f64) -> Vec<u8> {
    // What the monitor is said to be is the opposite of what is wanted.
    let opposite = times(&turn(-hue), &saturate(1.0 / saturation.clamp(0.5, 2.0)));
    let colours = times(&SRGB, &opposite);
    let xyz = |values: [f64; 3]| tag(b"XYZ ", values.into_iter().flat_map(fixed));
    let column = |x: usize| xyz([colours[0][x], colours[1][x], colours[2][x]]);
    // One gamma of 2.2 (in 256ths), as Plasma takes it for ordinary programs.
    let gamma = || {
        let mut body = 1u32.to_be_bytes().to_vec();
        body.extend(563u16.to_be_bytes());
        tag(b"curv", body)
    };
    let mut table = vec![0, 0, 0, 0];
    for number in [3u16, 256, 2] {
        table.extend(number.to_be_bytes());
    }
    table.extend(ramp.iter().flatten().flat_map(|level| level.to_be_bytes()));
    let tags = [
        (*b"desc", words("GlassIsle display colours")),
        (*b"cprt", words("No copyright, use freely")),
        (*b"wtpt", xyz(D50)),
        (
            *b"chad",
            tag(b"sf32", ADAPT.into_iter().flatten().flat_map(fixed)),
        ),
        (*b"rXYZ", column(0)),
        (*b"gXYZ", column(1)),
        (*b"bXYZ", column(2)),
        (*b"rTRC", gamma()),
        (*b"gTRC", gamma()),
        (*b"bTRC", gamma()),
        (*b"vcgt", tag(b"vcgt", table)),
    ];
    let start = 128 + 4 + 12 * tags.len();
    let whole = start + tags.iter().map(|(_, data)| data.len()).sum::<usize>();
    let mut out = vec![0u8; 128];
    let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, &(whole as u32).to_be_bytes());
    put(8, &[4, 0x30]);
    put(12, b"mntrRGB XYZ ");
    for (at, number) in [2026u16, 1, 1].into_iter().enumerate() {
        put(24 + at * 2, &number.to_be_bytes());
    }
    put(36, b"acsp");
    for (at, value) in D50.into_iter().enumerate() {
        put(68 + at * 4, &fixed(value));
    }
    out.extend((tags.len() as u32).to_be_bytes());
    let mut at = start;
    for (name, data) in &tags {
        out.extend(name);
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len();
    }
    for (_, data) in tags {
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight() -> Ramp {
        std::array::from_fn(|_| std::array::from_fn(|level| level as u16 * 257))
    }

    #[test]
    fn grey_stays_grey() {
        for matrix in [
            saturate(1.6),
            turn(70.0),
            times(&turn(-20.0), &saturate(0.7)),
        ] {
            for row in matrix {
                assert!((row.iter().sum::<f64>() - 1.0).abs() < 1e-9);
            }
        }
        let back = times(&saturate(2.0), &saturate(0.5));
        let turned = times(&turn(33.0), &turn(-33.0));
        for y in 0..3 {
            for x in 0..3 {
                let one = f64::from(u8::from(x == y));
                assert!((back[y][x] - one).abs() < 1e-9 && (turned[y][x] - one).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn the_file_is_as_long_as_it_says() {
        let file = write(&straight(), 1.0, 0.0);
        assert_eq!(
            file.len(),
            u32::from_be_bytes(file[..4].try_into().unwrap()) as usize
        );
        assert_eq!(&file[36..40], b"acsp");
        assert!(file.len().is_multiple_of(4));
    }

    /// `PROFILE_OUT=/tmp/a.icc cargo test -p core-color a_file -- --ignored`
    #[test]
    #[ignore = "writes a file to look at with another program"]
    fn a_file_to_look_at() {
        let file = write(&straight(), 1.5, 20.0);
        std::fs::write(std::env::var_os("PROFILE_OUT").unwrap(), file).unwrap();
    }
}
