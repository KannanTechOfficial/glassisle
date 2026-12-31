//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
#[cfg(windows)]
pub mod above;
pub mod agents;
#[cfg(windows)]
pub mod apps;
#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod badges;
#[cfg(windows)]
pub mod batteries;
#[cfg(windows)]
mod battery_ids;
#[cfg(windows)]
pub mod browsers;
/// Utility: somebody is calling.
mod calling;
#[cfg(windows)]
pub mod calls;
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
mod counters;
#[cfg(windows)]
pub mod deskfolders;
#[cfg(windows)]
pub mod deskgrid;
#[cfg(windows)]
pub mod deskicons;
#[cfg(windows)]
pub mod deskmenu;
#[cfg(windows)]
pub mod displays;
#[cfg(windows)]
pub mod downloads;
#[cfg(windows)]
pub mod files;
#[cfg(windows)]
pub mod glassed;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod headset;
#[cfg(windows)]
pub mod hotspot;
#[cfg(windows)]
pub mod idle;
#[cfg(windows)]
pub mod image;
#[cfg(windows)]
pub mod keys;
mod levels;
#[cfg(windows)]
pub mod livewall;
#[cfg(windows)]
pub mod lockscreen;
#[cfg(windows)]
pub mod machine;
#[cfg(windows)]
pub mod makers;
#[cfg(windows)]
pub mod media;
#[cfg(windows)]
mod mouse_names;
#[cfg(windows)]
pub mod net;
#[cfg(windows)]
pub mod notify;
#[cfg(windows)]
pub mod package;
#[cfg(windows)]
pub mod power;
#[cfg(windows)]
pub mod privacy;
#[cfg(windows)]
pub mod procs;
#[cfg(windows)]
pub mod services;
#[cfg(windows)]
pub mod smallwin;
#[cfg_attr(not(windows), path = "linux/sqlite.rs")]
mod sqlite;
#[cfg(windows)]
pub mod startup;
#[cfg(windows)]
pub mod stats;
#[cfg(windows)]
pub mod steam;
#[cfg(windows)]
pub mod taskbar;
#[cfg(windows)]
pub mod tasks;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod util;
#[cfg(windows)]
pub mod voice;
#[cfg(windows)]
pub mod voiceview;
#[cfg(windows)]
pub mod vpn;
#[cfg(windows)]
pub mod wallpaper;
#[cfg(windows)]
pub mod web;
#[cfg(windows)]
pub mod webload;
#[cfg(windows)]
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

#[cfg(windows)]
pub use windows::core::{Error, Result};

/// Utility: the same names on Linux.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "linux")]
pub use std::io::{Error, Result};
