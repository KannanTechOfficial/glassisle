//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
#[cfg(windows)]
pub mod effect;
#[cfg(windows)]
pub mod gfx;
#[cfg(windows)]
pub mod glass;
#[cfg(windows)]
pub mod painter;
#[cfg(windows)]
pub mod pane;
#[cfg(windows)]
pub mod parts;
#[cfg(windows)]
pub mod play;
pub mod space;
#[cfg(windows)]
pub mod stage;
#[cfg(windows)]
pub mod thumbs;
#[cfg(windows)]
pub mod wall;

#[cfg(windows)]
pub use gfx::{Gfx, Layer};
#[cfg(windows)]
pub use glass::{Backdrop, Glass, GlassStyle, Shape};
#[cfg(windows)]
pub use painter::{Align, Bitmap, Painter, TextStyle};
#[cfg(windows)]
pub use thumbs::Thumbs;

/// Utility: the same names on Linux.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{gfx, glass, painter, stage, Align, Bitmap, Gfx, Painter, TextStyle};
