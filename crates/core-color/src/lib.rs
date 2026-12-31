// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Display colours: every monitor graded on its own.

#[cfg(windows)]
mod amd;
mod engine;
mod grade;
mod hardware;
#[cfg(windows)]
mod nvidia;
#[cfg(not(windows))]
mod profile;

pub use engine::{CONFIRM_SECONDS, Engine, MonitorState, Preset, State, WATCH_EVERY};
pub use grade::{Grade, Ramp, compose, ramp};
pub use hardware::{Control, Driver, Hardware, System};
