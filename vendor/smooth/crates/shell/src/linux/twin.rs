//! On several screens each bar is a program of its own. What belongs to the user and not to a screen is the same on all of them:
//! to-dos, appointments, what was copied and used, and the notifications. The files say it; each bar looks whether they are newer.
use crate::app::{App, Msg};
use crate::state::*;
use crate::views::topic;
use smooth_core::store;
use smooth_platform as os;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

#[derive(Default)]
pub struct Twin {
    /// How new what was read or written last is.
    known: HashMap<&'static str, SystemTime>,
    /// The notifications that were there already.
    notes: Option<Vec<u32>>,
}

const SHARED: [&str; 5] = ["todos.json", "events.json", "recent-apps.json", "screen.json", "stash.json"];

fn file(name: &str) -> PathBuf {
    os::util::data_dir().join(name)
}
fn age(p: PathBuf) -> Option<SystemTime> {
    p.metadata().and_then(|m| m.modified()).ok()
}

impl App {
    /// This bar has just written it, so there is nothing new in it.
    pub fn twin_wrote(&mut self, name: &'static str) {
        if let Some(t) = age(file(name)) {
            self.twin.known.insert(name, t);
        }
    }
    /// Everything that is there now is known.
    pub fn twin_begins(&mut self) {
        SHARED.iter().for_each(|n| self.twin_wrote(n));
    }
    /// Once a second.
    pub fn twin_tick(&mut self, now: Instant) {
        if !self.twins {
            return;
        }
        for name in SHARED {
            let Some(t) = age(file(name)) else { continue };
            // What was changed here and is not written yet comes first.
            if self.twin.known.get(name) == Some(&t) || self.unsaved(name) {
                continue;
            }
            self.twin.known.insert(name, t);
            let what = match name {
                "todos.json" => {
                    self.st.todos = store::load(&file(name));
                    topic::AGENDA | topic::VIEW
                }
                "events.json" => {
                    self.st.own = store::load(&file(name));
                    topic::AGENDA | topic::VIEW
                }
                // The first bar counts these, and nobody else.
                "recent-apps.json" if self.guest => {
                    self.st.used = store::load(&file(name));
                    topic::SEARCH
                }
                "screen.json" if self.guest => {
                    self.st.screen = store::load(&file(name));
                    topic::SCREEN
                }
                "stash.json" => {
                    self.load_stash();
                    if self.open == Some(What::Clips) {
                        self.list_clips();
                    }
                    topic::LISTS | topic::VIEW
                }
                _ => continue,
            };
            self.touch(what);
            self.arrange(now);
        }
        if self.guest {
            if let Some(all) = os::notify::shared() {
                let had = self.twin.notes.replace(all.iter().map(|n| n.id).collect());
                // What was there before this bar was has been said.
                let new = had.map_or_else(Vec::new, |had| all.iter().map(|n| n.id).filter(|id| !had.contains(id)).collect());
                self.hear(Msg::Notes(os::notify::Event::All(all, new)), now);
            }
        }
    }
    /// Is the active window on the screen of this bar? With none it is the main screen.
    pub fn used_here(&self) -> bool {
        self.st.wins.iter().find(|w| w.hwnd == self.st.active).map_or(!self.guest, |w| w.monitor == 0)
    }
    /// Does this screen go idle?
    pub fn idles(&self) -> bool {
        let all: Vec<String> = self.st.connected.iter().map(|s| s.0.clone()).collect();
        !self.st.cfg.desktop.awake_here(&all).contains(&self.own)
    }
    pub fn notes_here(&self) -> bool {
        use smooth_core::config::NoteOn;
        match self.st.cfg.alerts.island_on {
            NoteOn::Main => !self.guest,
            NoteOn::Active => self.used_here(),
            NoteOn::Every => true,
        }
    }
    pub fn top_here(&self) -> bool {
        use smooth_core::notch::Screens;
        match self.st.cfg.notch.screens {
            Screens::Main => !self.guest,
            Screens::Active => self.used_here(),
            Screens::Every => true,
        }
    }
}
