// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The mouse and the signs, as the paths of SVG.

use crate::keyboard::parse;

/// The mouse, in a field of 96 by 150.
pub const MOUSE_BODY: &str =
    "M17 62 H83 Q89 62 88 68 L79 136 Q78 145 68 145 H32 Q22 145 21 136 L12 68 Q11 62 17 62 Z";
pub const MOUSE_PARTS: [(u16, &str); 5] = [
    (
        parse::MOUSE_LEFT,
        "M45 4 H25 Q19 4 18 10 L12.5 50 Q12 56 18 56 H39 V17 Q39 11 45 9 Z",
    ),
    (
        parse::MOUSE_RIGHT,
        "M55 4 H75 Q81 4 82 10 L87.5 50 Q88 56 82 56 H61 V17 Q61 11 55 9 Z",
    ),
    (
        parse::MOUSE_MIDDLE,
        "M50 14 Q57 14 57 21 V42 Q57 49 50 49 Q43 49 43 42 V21 Q43 14 50 14 Z",
    ),
    (
        parse::MOUSE_X2,
        "M17 71 Q16.5 67.5 20 68.5 L25 70 Q27.5 71 28 73.5 L30.5 92 Q31 95.5 27.5 95 L23 94 Q20 93.5 19.5 91 Z",
    ),
    (
        parse::MOUSE_X1,
        "M21 101 Q20.5 97.5 24 98.5 L29 100 Q31.5 101 32 103.5 L34.5 122 Q35 125.5 31.5 125 L27 124 Q24 123.5 23.5 121 Z",
    ),
];
pub const MOUSE_TICKS: [(u16, &str); 2] = [
    (parse::WHEEL_UP, "M44 10 L50 4 L56 10"),
    (parse::WHEEL_DOWN, "M44 53 L50 59 L56 53"),
];
/// In a field of 16 by 16.
#[cfg(windows)]
pub const WINDOWS: &str = "M1 1h6.3v6.3H1zM8.7 1H15v6.3H8.7zM1 8.7h6.3V15H1zM8.7 8.7H15V15H8.7z";
/// The key that Plasma calls Meta.
#[cfg(target_os = "linux")]
pub const META: &str = "M8 0.8 L11.4 4.2 L8 7.6 L4.6 4.2 Z M8 8.4 L11.4 11.8 L8 15.2 L4.6 11.8 Z M4.2 4.6 L7.6 8 L4.2 11.4 L0.8 8 Z M11.8 4.6 L15.2 8 L11.8 11.4 L8.4 8 Z";
pub const MENU: &str =
    "M2 1h12v14H2zM3.6 2.6v10.8h8.8V2.6zM5 4.5h6V6H5zM5 7.25h6v1.5H5zM5 10h6v1.5H5z";
/// Lucide's `mic-off` and `headphone-off`, in a field of 24 by 24.
pub const MUTED: &str = "M12 19v3M15 9.34V5a3 3 0 0 0-5.68-1.33M16.95 16.95A7 7 0 0 1 5 12v-2M18.89 13.23A7 7 0 0 0 19 12v-2M2 2l20 20M9 9v3a3 3 0 0 0 5.12 2.12";
pub const DEAF: &str = "M21 14h-1.343M9.128 3.47A9 9 0 0 1 21 12v3.343M2 2l20 20M20.414 20.414A2 2 0 0 1 19 21h-1a2 2 0 0 1-2-2v-3M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 2.636-6.364";
