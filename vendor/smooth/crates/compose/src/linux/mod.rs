//! The drawing side on Linux, with the names of the one on Windows, so that views need not know which of them they are on.
pub mod gfx;
pub mod glass;
mod icons;
pub mod painter;
mod text;

pub use gfx::Gfx;
pub use painter::{Align, Bitmap, Painter, TextStyle};

/// What the switchers with a depth have to know.
pub mod stage {
    const GLOSS: f32 = 0.42;
    /// How strong a reflection is at the place where it begins.
    pub const fn gloss() -> f32 {
        GLOSS
    }
}
