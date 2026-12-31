// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Which keys are lit, and for how long.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::keyboard::parse::{self, Input};

/// A quick tap stays lit this long, so that it is seen.
const TAP: Duration = Duration::from_millis(70);
/// A turn of the wheel has no end of its own.
const TICK: Duration = Duration::from_millis(140);
/// How long a key takes to go out.
const RELEASE: Duration = Duration::from_millis(120);
/// Between two pictures of something that moves.
pub const FRAME: Duration = Duration::from_millis(16);

/// What one key or button looks like now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lit {
    pub down: bool,
    /// 1 right after it was let go, then less.
    pub fading: f32,
    /// A lock key that is on.
    pub on: bool,
}

/// Which keys are lit. Nothing is kept beyond that: no history, no counts.
#[derive(Default)]
pub struct Presses {
    down: HashSet<u16>,
    /// Keys that stay lit until then although they are up.
    until: HashMap<u16, Instant>,
    /// When a key went out.
    out: HashMap<u16, Instant>,
    on: HashSet<u16>,
}

impl Presses {
    pub fn apply(&mut self, input: Input, now: Instant) {
        for id in input.tapped {
            let ticks = id == parse::WHEEL_UP || id == parse::WHEEL_DOWN;
            self.until.insert(id, now + if ticks { TICK } else { TAP });
        }
        let down: HashSet<u16> = input.down.into_iter().collect();
        for id in self.down.difference(&down) {
            if !self.until.contains_key(id) {
                self.out.insert(*id, now);
            }
        }
        for id in &down {
            self.out.remove(id);
        }
        self.down = down;
        self.on = input.on.into_iter().collect();
    }

    /// Lets time pass. When to look again, if anything still changes.
    pub fn settle(&mut self, now: Instant) -> Option<Duration> {
        let over: Vec<u16> = self
            .until
            .iter()
            .filter(|(_, end)| **end <= now)
            .map(|(id, _)| *id)
            .collect();
        for id in over {
            self.until.remove(&id);
            if !self.down.contains(&id) {
                self.out.insert(id, now);
            }
        }
        self.out.retain(|_, since| now - *since < RELEASE);
        let held = self
            .until
            .iter()
            .filter(|(id, _)| !self.down.contains(id))
            .map(|(_, end)| *end - now)
            .min();
        let fading = (!self.out.is_empty()).then_some(FRAME);
        [held, fading].into_iter().flatten().min()
    }

    pub fn lit(&self, id: u16, now: Instant) -> Lit {
        let down = self.down.contains(&id) || self.until.contains_key(&id);
        let fading = self.out.get(&id).filter(|_| !down).map_or(0.0, |since| {
            1.0 - (now - *since).as_secs_f32() / RELEASE.as_secs_f32()
        });
        Lit {
            down,
            fading: fading.clamp(0.0, 1.0),
            on: self.on.contains(&id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(down: &[u16], tapped: &[u16]) -> Input {
        Input {
            down: down.to_vec(),
            tapped: tapped.to_vec(),
            on: Vec::new(),
        }
    }

    #[test]
    fn a_tap_is_seen_and_then_goes_out() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut keys = Presses::default();
        keys.apply(input(&[30], &[30]), start);
        assert!(keys.lit(30, start).down);
        // Up after five milliseconds, and still lit.
        keys.apply(input(&[], &[]), after(5));
        assert_eq!(keys.settle(after(5)), Some(Duration::from_millis(65)));
        assert!(keys.lit(30, after(60)).down);
        assert_eq!(keys.settle(after(70)), Some(FRAME));
        let half = keys.lit(30, after(130));
        assert!(!half.down && (0.4..0.6).contains(&half.fading), "{half:?}");
        assert_eq!(keys.settle(after(191)), None);
        assert_eq!(keys.lit(30, after(191)), Lit::default());
    }

    #[test]
    fn a_held_key_waits_for_nothing() {
        let start = Instant::now();
        let mut keys = Presses::default();
        keys.apply(input(&[30], &[30]), start);
        assert_eq!(keys.settle(start + Duration::from_secs(1)), None);
        assert!(keys.lit(30, start + Duration::from_secs(9)).down);
        // Pressed again while it goes out: lit at once.
        keys.apply(input(&[], &[]), start + Duration::from_secs(10));
        keys.apply(input(&[30], &[]), start + Duration::from_millis(10_050));
        assert!(keys.lit(30, start + Duration::from_millis(10_050)).down);
    }
}
