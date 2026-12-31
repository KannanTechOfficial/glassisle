// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Which keys may be handed to the widgets while a program that runs as
//! administrator is in front, and which never are.
//!
//! Windows keeps the keys of such a program from ordinary ones, so that they
//! can't read a password typed there. The widgets are an ordinary program, and
//! this rule must not take that protection away: only what belongs to a
//! shortcut goes to them, never what somebody types. No calls to Windows here,
//! so all of it can be tested.

pub const TAB: u8 = 0x09;
pub const LEFT_WIN: u8 = 0x5B;
pub const RIGHT_WIN: u8 = 0x5C;
/// Win+V, the list of what was copied.
const V: u8 = 0x56;
/// Mute, down, up.
const VOLUME: std::ops::RangeInclusive<u8> = 0xAD..=0xAF;

/// How long the Windows key counts as held after it was pressed. Its release can go unseen, on the lock screen for one, and what
/// is typed after that must not be taken for shortcuts.
const WIN_TIME: u32 = 5_000;

/// What the widgets answer at the moment, as they say themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wants {
    /// The Windows key and shortcuts with it.
    pub win: bool,
    pub alt_tab: bool,
    pub volume: bool,
    /// Win+V.
    pub clips: bool,
    /// Their window switcher is open.
    pub switching: bool,
}

impl Wants {
    /// The number the widgets keep at their window.
    pub fn from_bits(bits: isize) -> Self {
        let on = |bit: isize| bits & bit != 0;
        Self {
            win: on(1),
            alt_tab: on(2),
            volume: on(4),
            clips: on(8),
            switching: on(16),
        }
    }

    /// Is there any shortcut to hand over?
    pub fn any(self) -> bool {
        self.win || self.alt_tab || self.volume || self.clips
    }

    /// Over a game in full screen only the switcher; the rest is the game's.
    #[must_use]
    pub fn in_full_screen(self) -> Self {
        Self {
            alt_tab: self.alt_tab,
            switching: self.switching && self.alt_tab,
            ..Self::default()
        }
    }
}

/// The modifiers as they were before a key changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Held {
    pub win: bool,
    pub alt: bool,
    pub shift: bool,
    pub ctrl: bool,
}

/// This key is to be handed over. `again`: it is held down and repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandOver {
    pub again: bool,
}

/// Starts empty: whatever is held when it begins to look counts as nothing.
#[derive(Debug)]
pub struct Filter {
    /// When the Windows key was pressed last, while it is down.
    win: Option<u32>,
    /// Tab was pressed and handed over since Alt went down.
    switched: bool,
    /// Windows got the Tab, and has its own switcher open until Alt goes up.
    /// The next Tab is for that one, too, or there would be two.
    windows_has: bool,
    /// Keys whose press was handed over. Their release goes the same way, or
    /// they would stay down for somebody.
    given: [bool; 256],
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            win: None,
            switched: false,
            windows_has: false,
            given: [false; 256],
        }
    }
}

impl Filter {
    /// Decides about one key event. `time` is that of the event, in
    /// milliseconds.
    pub fn look(
        &mut self,
        key: u8,
        down: bool,
        held: Held,
        wants: Wants,
        time: u32,
    ) -> Option<HandOver> {
        let hand_over = if down {
            self.pressed(key, held, wants, time)
        } else {
            self.released(key, wants)
        };
        let before = std::mem::replace(&mut self.given[usize::from(key)], down && hand_over);
        hand_over.then_some(HandOver {
            again: down && before,
        })
    }

    /// The widgets didn't take this press in time, so it goes to Windows.
    pub fn lost(&mut self, key: u8, down: bool) {
        if key == TAB && down {
            (self.switched, self.windows_has) = (false, true);
        }
    }

    /// The switcher of the widgets is open and this key could only have been
    /// for it. Even without an answer Windows is better not given it.
    pub fn belongs_to_switcher(&self, key: u8, wants: Wants) -> bool {
        self.switched && wants.switching && !is_alt(key)
    }

    fn pressed(&mut self, key: u8, held: Held, wants: Wants, time: u32) -> bool {
        if is_win(key) {
            let wanted = wants.win || wants.clips;
            self.win = wanted.then_some(time);
            return wanted;
        }
        if self.holds_win(held, time) {
            // Without the Windows key itself, only Win+V is theirs.
            return wants.win || key == V && wants.clips;
        }
        if is_modifier(key) {
            // Shift alone would tell about what is typed. Its state goes along
            // with the keys that are handed over.
            return false;
        }
        self.windows_has &= held.alt;
        if key == TAB && held.alt && wants.alt_tab && !self.windows_has {
            self.switched = true;
            return true;
        }
        self.switched &= held.alt;
        self.switched && wants.switching || wants.volume && VOLUME.contains(&key)
    }

    fn released(&mut self, key: u8, wants: Wants) -> bool {
        let given = self.given[usize::from(key)];
        if is_win(key) {
            self.win = None;
        }
        if is_alt(key) {
            self.windows_has = false;
            // Letting go of Alt chooses the window.
            return std::mem::take(&mut self.switched) || wants.switching || given;
        }
        given
    }

    /// Both this and Windows must say so.
    fn holds_win(&mut self, held: Held, time: u32) -> bool {
        self.win = self
            .win
            .filter(|since| held.win && time.wrapping_sub(*since) < WIN_TIME);
        self.win.is_some()
    }
}

fn is_win(key: u8) -> bool {
    matches!(key, LEFT_WIN | RIGHT_WIN)
}

pub fn is_alt(key: u8) -> bool {
    matches!(key, 0x12 | 0xA4 | 0xA5)
}

fn is_modifier(key: u8) -> bool {
    matches!(key, 0x10..=0x12 | 0xA0..=0xA5) || is_win(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u8 = 0xA0;
    const CTRL: u8 = 0xA2;
    const ALT: u8 = 0xA4;
    const ALT_GR: u8 = 0xA5;
    const ALL: Wants = Wants {
        win: true,
        alt_tab: true,
        volume: true,
        clips: true,
        switching: false,
    };
    const OPEN: Wants = Wants {
        switching: true,
        ..ALL
    };

    /// A keyboard: keeps the modifiers as Windows does, and says which of the
    /// events were handed over.
    #[derive(Default)]
    struct Keyboard {
        filter: Filter,
        held: Held,
        time: u32,
    }

    impl Keyboard {
        fn event(&mut self, key: u8, down: bool, wants: Wants) -> Option<HandOver> {
            self.time += 20;
            let answer = self.filter.look(key, down, self.held, wants, self.time);
            match key {
                LEFT_WIN | RIGHT_WIN => self.held.win = down,
                ALT | ALT_GR => self.held.alt = down,
                SHIFT => self.held.shift = down,
                CTRL => self.held.ctrl = down,
                _ => {}
            }
            answer
        }

        fn play(&mut self, wants: Wants, events: &[(u8, bool)]) -> Vec<bool> {
            events
                .iter()
                .map(|(key, down)| self.event(*key, *down, wants).is_some())
                .collect()
        }

        /// Press and release.
        fn tap(&mut self, key: u8, wants: Wants) -> [bool; 2] {
            [true, false].map(|down| self.event(key, down, wants).is_some())
        }
    }

    #[test]
    fn nothing_that_is_typed_is_handed_over() {
        for wants in [ALL, OPEN, Wants::default()] {
            let mut keyboard = Keyboard::default();
            for key in 0..=255u8 {
                if is_modifier(key) || VOLUME.contains(&key) {
                    continue;
                }
                assert_eq!(keyboard.tap(key, wants), [false; 2], "{key:#x}");
                // Capital letters, and shortcuts of the program itself.
                for with in [SHIFT, CTRL] {
                    let events = [(with, true), (key, true), (key, false), (with, false)];
                    let handed = keyboard.play(wants, &events);
                    assert_eq!(handed, [false; 4], "{with:#x} {key:#x}");
                }
            }
        }
    }

    #[test]
    fn keys_with_alt_and_alt_gr_stay_with_the_program() {
        for alt in [ALT, ALT_GR] {
            let mut keyboard = Keyboard::default();
            // @ or € in a password, Alt+F for a menu, Alt+F4.
            for key in (0x20..=0x90u8).filter(|key| !is_win(*key)) {
                let events = [(alt, true), (key, true), (key, false), (alt, false)];
                assert_eq!(keyboard.play(ALL, &events), [false; 4], "{key:#x}");
            }
        }
    }

    #[test]
    fn alt_tab_goes_over_from_tab_to_the_release_of_alt() {
        let mut keyboard = Keyboard::default();
        assert_eq!(
            keyboard.play(ALL, &[(ALT, true), (TAB, true)]),
            [false, true]
        );
        let events = [
            (TAB, false),
            (SHIFT, true),
            (TAB, true),
            (TAB, false),
            (SHIFT, false),
            (0x27, true), // an arrow
            (0x27, false),
            (0x46, true), // looking for a window
            (0x46, false),
            (ALT, false),
        ];
        assert_eq!(
            keyboard.play(OPEN, &events),
            [true, false, true, true, false, true, true, true, true, true]
        );
        // And with that it is over, whatever the widgets say.
        for wants in [ALL, OPEN] {
            assert_eq!(keyboard.tap(0x46, wants), [false; 2]);
        }
    }

    #[test]
    fn keys_go_to_the_switcher_only_while_it_is_open() {
        let mut keyboard = Keyboard::default();
        keyboard.play(ALL, &[(ALT, true), (TAB, true), (TAB, false)]);
        // Closed with Esc, Alt is still held.
        assert_eq!(keyboard.tap(0x1B, OPEN), [true; 2]);
        assert_eq!(keyboard.tap(0x46, ALL), [false; 2]);
        // Said to be open, but nobody pressed Alt+Tab since Alt went down.
        let mut keyboard = Keyboard::default();
        let events = [(ALT, true), (0x46, true), (0x46, false)];
        assert_eq!(keyboard.play(OPEN, &events), [false; 3]);
        // It was opened over another window: letting go of Alt still ends it.
        assert_eq!(keyboard.play(OPEN, &[(ALT, false)]), [true]);
        assert_eq!(keyboard.play(ALL, &[(ALT, true), (ALT, false)]), [false; 2]);
    }

    #[test]
    fn a_release_of_alt_that_was_not_seen_ends_it_too() {
        let mut keyboard = Keyboard::default();
        keyboard.play(ALL, &[(ALT, true), (TAB, true), (TAB, false)]);
        keyboard.held.alt = false;
        assert_eq!(keyboard.tap(0x46, OPEN), [false; 2]);
        // Even if Windows changes its mind.
        keyboard.held.alt = true;
        assert_eq!(keyboard.tap(0x46, OPEN), [false; 2]);
    }

    #[test]
    fn the_windows_key_and_what_is_pressed_with_it() {
        let mut keyboard = Keyboard::default();
        assert_eq!(keyboard.tap(LEFT_WIN, ALL), [true; 2]);
        for key in [V, 0x31, 0x45, SHIFT, CTRL] {
            let events = [
                (LEFT_WIN, true),
                (key, true),
                (key, false),
                (LEFT_WIN, false),
            ];
            assert_eq!(keyboard.play(ALL, &events), [true; 4], "{key:#x}");
            assert_eq!(keyboard.tap(key, ALL), [false; 2], "{key:#x} alone");
        }
        // Held before it: the state goes along, the key does not.
        let events = [
            (CTRL, true),
            (LEFT_WIN, true),
            (V, true),
            (V, false),
            (LEFT_WIN, false),
            (CTRL, false),
        ];
        assert_eq!(
            keyboard.play(ALL, &events),
            [false, true, true, true, true, false]
        );
    }

    #[test]
    fn a_release_follows_its_press() {
        let mut keyboard = Keyboard::default();
        // Win is let go first. The release of V is still theirs.
        let events = [
            (LEFT_WIN, true),
            (V, true),
            (LEFT_WIN, false),
            (V, false),
            (V, false),
        ];
        assert_eq!(keyboard.play(ALL, &events), [true, true, true, true, false]);
        // What repeats after that is typed, and so is its release.
        let events = [
            (LEFT_WIN, true),
            (V, true),
            (LEFT_WIN, false),
            (V, true),
            (V, false),
        ];
        assert_eq!(
            keyboard.play(ALL, &events),
            [true, true, true, false, false]
        );
    }

    #[test]
    fn says_which_presses_are_repeats() {
        let mut keyboard = Keyboard::default();
        let mut press = |key| keyboard.event(key, true, ALL).map(|key| key.again);
        assert_eq!(press(LEFT_WIN), Some(false));
        assert_eq!((press(V), press(V)), (Some(false), Some(true)));
        keyboard.event(V, false, ALL);
        let again = keyboard.event(V, true, ALL).map(|key| key.again);
        assert_eq!(again, Some(false));
    }

    #[test]
    fn a_release_of_win_that_was_not_seen_gives_nothing_away() {
        // Win+L, and the release goes to the lock screen.
        let locked = || {
            let mut keyboard = Keyboard::default();
            keyboard.play(ALL, &[(LEFT_WIN, true), (0x4C, true)]);
            keyboard
        };
        let mut keyboard = locked();
        keyboard.held.win = false;
        assert_eq!(keyboard.tap(0x50, ALL), [false; 2]);
        keyboard.held.win = true;
        assert_eq!(keyboard.tap(0x50, ALL), [false; 2], "once is enough");
        // Windows goes on saying that it is down: not for long.
        let mut keyboard = locked();
        keyboard.time += WIN_TIME;
        assert_eq!(keyboard.tap(0x50, ALL), [false; 2]);
        // Not even if somebody types on and on.
        let mut keyboard = locked();
        let handed = (0..1000).filter(|_| keyboard.tap(0x50, ALL)[0]).count();
        assert!(handed < 130, "{handed} in 5 seconds, then no more");
        assert_eq!(keyboard.tap(0x50, ALL), [false; 2]);
        // Held before the filter began to look.
        let mut keyboard = Keyboard::default();
        keyboard.held.win = true;
        assert_eq!(keyboard.tap(0x50, ALL), [false; 2]);
    }

    #[test]
    fn only_what_is_switched_on() {
        let clips = Wants {
            clips: true,
            ..Wants::default()
        };
        let mut keyboard = Keyboard::default();
        let events = [
            (LEFT_WIN, true),
            (0x45, true),
            (0x45, false),
            (SHIFT, true),
            (SHIFT, false),
            (V, true),
            (V, false),
            (LEFT_WIN, false),
        ];
        assert_eq!(
            keyboard.play(clips, &events),
            [true, false, false, false, false, true, true, true]
        );
        let off = Wants::default();
        assert_eq!(keyboard.play(off, &events), [false; 8]);
        let events = [(ALT, true), (TAB, true), (TAB, false), (ALT, false)];
        assert_eq!(keyboard.play(off, &events), [false; 4]);
        for key in VOLUME {
            assert_eq!(keyboard.tap(key, ALL), [true; 2]);
            assert_eq!(keyboard.tap(key, off), [false; 2]);
        }
    }

    #[test]
    fn a_game_in_full_screen_keeps_all_but_the_switcher() {
        let wants = ALL.in_full_screen();
        assert!(wants.any());
        let keys = [
            (LEFT_WIN, true),
            (LEFT_WIN, false),
            (0xAF, true),
            (0xAF, false),
        ];
        assert_eq!(Keyboard::default().play(wants, &keys), [false; 4]);
        let mut board = Keyboard::default();
        assert_eq!(
            board.play(wants, &[(ALT, true), (TAB, true)]),
            [false, true]
        );
        let none = Wants {
            alt_tab: false,
            ..OPEN
        };
        assert!(!none.in_full_screen().any());
    }

    #[test]
    fn a_tab_that_windows_got_is_followed_by_the_next_ones() {
        let mut keyboard = Keyboard::default();
        keyboard.play(ALL, &[(ALT, true), (TAB, true)]);
        assert!(!keyboard.filter.belongs_to_switcher(TAB, ALL));
        keyboard.filter.lost(TAB, true);
        assert!(!keyboard.filter.belongs_to_switcher(TAB, OPEN));
        keyboard.event(TAB, false, ALL);
        assert_eq!(keyboard.tap(TAB, ALL), [false; 2]);
        assert_eq!(keyboard.play(ALL, &[(ALT, false)]), [false]);
        // And then it is theirs again.
        let events = [(ALT, true), (TAB, true), (TAB, false), (ALT, false)];
        assert_eq!(keyboard.play(ALL, &events), [false, true, true, true]);
        // Also when the release of Alt was not seen.
        keyboard.play(ALL, &[(ALT, true), (TAB, true)]);
        keyboard.filter.lost(TAB, true);
        keyboard.held.alt = false;
        keyboard.tap(0x41, ALL);
        assert_eq!(keyboard.play(ALL, &events), [false, true, true, true]);
    }

    #[test]
    fn keys_of_the_open_switcher_are_known() {
        let mut keyboard = Keyboard::default();
        keyboard.play(ALL, &[(ALT, true), (TAB, true), (TAB, false)]);
        assert!(keyboard.filter.belongs_to_switcher(TAB, OPEN));
        assert!(!keyboard.filter.belongs_to_switcher(TAB, ALL), "not yet");
        assert!(!keyboard.filter.belongs_to_switcher(ALT, OPEN));
    }

    #[test]
    fn a_long_random_play_never_gives_typing_away() {
        let keys = [
            0x41, 0x50, 0x31, V, TAB, 0x1B, 0x0D, SHIFT, CTRL, ALT, ALT_GR, LEFT_WIN,
        ];
        let mut keyboard = Keyboard::default();
        let (mut seed, mut down) = (7u32, [false; 256]);
        for _ in 0..200_000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let key = keys[(seed >> 16) as usize % keys.len()];
            let wants = if seed >> 30 == 0 { OPEN } else { ALL };
            let pressed = !down[usize::from(key)];
            let held = keyboard.held;
            let handed = keyboard.event(key, pressed, wants).is_some();
            down[usize::from(key)] = pressed;
            // Both Alt keys are one to Windows.
            keyboard.held.alt = down[usize::from(ALT)] || down[usize::from(ALT_GR)];
            if handed && pressed && !is_win(key) {
                assert!(held.win || held.alt, "{key:#x} was typed");
            }
        }
    }

    #[test]
    fn reads_what_the_widgets_say() {
        // The same numbers as in the test of vendor/smooth, platform/src/above.rs.
        assert_eq!(Wants::from_bits(0), Wants::default());
        assert_eq!(Wants::from_bits(15), ALL);
        assert_eq!(Wants::from_bits(31), OPEN);
        assert!(!Wants::from_bits(16).any());
        let alt_tab = Wants {
            alt_tab: true,
            ..Wants::default()
        };
        assert_eq!(Wants::from_bits(2), alt_tab);
    }
}
