//! What was copied: keeping it, going through the list, and putting it back.
use crate::app::{App, Msg, Post};
use crate::state::*;
use crate::views::{clips, topic};
use crate::windows::Order;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::{date, rect, store};
use smooth_platform as os;
use smooth_platform::clipboard::Clip;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn folder() -> PathBuf {
    os::util::data_dir().join("stash")
}
fn list() -> PathBuf {
    os::util::data_dir().join("stash.json")
}
/// Only for the eyes of whoever copied it.
fn private(f: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(f, std::fs::Permissions::from_mode(mode));
}

/// Save a picture that was copied, in a folder of its own. The same picture gets the same one, so copying it twice keeps it once.
fn keep_picture(png: &[u8]) -> Option<(StashKind, Picture)> {
    let sum = png.chunks(8).fold(png.len() as u64, |h, c| {
        let mut b = [0; 8];
        b[..c.len()].copy_from_slice(c);
        (h.rotate_left(5) ^ u64::from_le_bytes(b)).wrapping_mul(0x517c_c1b7_2722_0a95)
    });
    let side = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    let (w, h) = (side(16)?, side(20)?);
    let own = folder().join(format!("{sum:016x}"));
    let there = std::fs::read_dir(&own).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png")));
    let path = match there {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            private(&folder(), 0o700);
            let path = own.join(format!("{} {}.png", tr("Picture"), date::stamp(os::util::local_now())));
            store::write_atomic(&path, png).ok()?;
            path
        }
    };
    Some((StashKind::Image(path.to_string_lossy().into_owned()), Picture { w, h, bytes: png.len() as u64, shot: false }))
}

/// Begin to listen.
pub fn listen(post: &Post) -> Option<os::clipboard::Board> {
    let post = post.clone();
    os::clipboard::start(Arc::new(move |c| {
        let told = match c {
            Clip::Text(t) => Some((StashKind::Text(t), None)),
            Clip::Files(f) => Some((StashKind::Files(f), None)),
            Clip::Png(b) => keep_picture(&b).map(|(k, p)| (k, Some(p))),
        };
        if let Some((k, p)) = told {
            post(Msg::Copied(k, p));
        }
    }))
}

impl App {
    pub fn copied(&mut self, k: StashKind, p: Option<Picture>) {
        // The first bar hears it as well, and writes it down for all.
        if self.guest {
            return;
        }
        let f = &self.st.cfg.feeds;
        let secret = matches!(&k, StashKind::Text(t) if f.skip_secrets && smooth_core::secrets::looks_secret(t));
        if !f.clipboard || secret {
            return;
        }
        let gone = self.st.stash.push(k, os::util::now(), p);
        self.stash_changed(gone);
    }
    /// The list is another one, and these pictures are no longer in it.
    pub fn stash_changed(&mut self, gone: Vec<String>) {
        let ours = folder();
        for p in gone.iter().map(Path::new).filter(|p| p.starts_with(&ours)) {
            let _ = std::fs::remove_file(p);
            // Its folder goes with it; one that is not empty stays by itself.
            if let Some(d) = p.parent().filter(|d| *d != ours) {
                let _ = std::fs::remove_dir(d);
            }
        }
        if !self.trial || self.guest {
            self.save_at = Some(Instant::now() + Duration::from_millis(500));
        }
        if self.open == Some(What::Clips) {
            self.list_clips();
        }
        self.touch(topic::LISTS | topic::VIEW);
        self.arrange(Instant::now());
    }
    pub fn save_stash(&mut self) {
        if self.save_at.take().is_some() && store::save(&list(), &self.st.stash).is_ok() {
            private(&list(), 0o600);
            self.twin_wrote("stash.json");
        }
    }
    pub fn load_stash(&mut self) {
        self.st.stash = store::load(&list());
        self.st.stash.forget_codes();
    }

    pub fn list_clips(&mut self) {
        let st = &mut self.st;
        let on = st.clips.get(st.selected).copied();
        st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
        let at = on.and_then(|o| st.clips.iter().position(|c| *c == o));
        st.selected = at.unwrap_or(st.selected.min(st.clips.len().saturating_sub(1)));
    }
    /// Another list: begin with what was copied last.
    pub fn first_clip(&mut self) {
        self.st.clips.clear();
        self.list_clips();
        self.st.selected = self.st.newest();
        self.scrolled_to(0.0);
    }
    pub fn open_clips(&mut self) {
        self.st.drafts.insert(Field::Clips, TextBox::default());
        self.st.field = Some(Field::Clips);
        self.st.sort = Sort::All;
        self.first_clip();
    }
    /// A key in the list; `false` when it means nothing there.
    pub fn clips_key(&mut self, name: &str, now: Instant) -> bool {
        let (n, at, ctrl) = (self.st.clips.len(), self.st.selected, self.ctrl);
        let row = if self.st.sort == Sort::Pictures { clips::COLS } else { 1 };
        let last = n.saturating_sub(1);
        let to = match name {
            "Up" => at.checked_sub(row).unwrap_or(at),
            // The last row may be a short one.
            "Down" if at / row < last / row => (at + row).min(last),
            "Down" => at,
            "Left" if row > 1 => at.saturating_sub(1),
            "Right" if row > 1 => (at + 1).min(last),
            "Prior" => at.saturating_sub(row * clips::PAGE),
            "Next" => (at + row * clips::PAGE).min(last),
            "Home" if ctrl => 0,
            "End" if ctrl => last,
            "Tab" if ctrl => {
                let i = Sort::ALL.iter().position(|s| *s == self.st.sort).unwrap_or(0);
                self.act(Act::Sort(Sort::ALL[(i + 1) % Sort::ALL.len()]), self.from, now);
                return true;
            }
            _ => {
                let Some(id) = self.st.clips.get(at).copied() else { return false };
                let empty = self.st.draft(Field::Clips).is_empty();
                let act = match name {
                    "Return" | "KP_Enter" if ctrl => Act::StashCopy(id),
                    "Return" | "KP_Enter" => Act::Paste(id),
                    "p" if ctrl => Act::StashPin(id),
                    "c" if ctrl => Act::StashCopy(id),
                    "Delete" if empty => Act::StashDelete(id),
                    _ => return false,
                };
                self.act(act, self.from, now);
                return true;
            }
        };
        self.st.selected = to;
        self.touch(topic::VIEW);
        self.arrange(now);
        self.reveal_clip(to, now);
        true
    }
    /// Scroll until what is selected can be seen.
    fn reveal_clip(&mut self, at: usize, now: Instant) {
        let Some(id) = self.st.clips.get(at).copied() else { return };
        for _ in 0..12 {
            let Some((body, all)) = self.pieces.iter().find(|p| p.what == What::Clips).and_then(|p| p.page.out.body) else { return };
            let spots = self.pieces.iter().filter(|p| p.what == What::Clips).flat_map(|p| &p.page.out.spots);
            let of = |s: &&crate::ui::Spot| matches!(s.act, Act::Paste(i) if self.st.clips.contains(&i)) && s.r.x < body.right();
            let there: Vec<(usize, smooth_core::Rect)> = spots.filter(of).filter_map(|s| Some((self.st.clips.iter().position(|c| matches!(s.act, Act::Paste(i) if i == *c))?, s.r))).collect();
            let by = match there.iter().find(|t| self.st.clips[t.0] == id) {
                Some((_, r)) if r.y < body.y => r.y - body.y,
                Some((_, r)) if r.bottom() > body.bottom() => r.bottom() - body.bottom(),
                Some(_) => return,
                // Above or below of all that can be seen.
                None if there.iter().any(|t| t.0 > at) => -body.h * 0.8,
                None => body.h * 0.8,
            };
            let to = (self.scroll + by).clamp(0.0, (all - body.h).max(0.0));
            if to == self.scroll {
                return;
            }
            self.scrolled_to(to);
            self.touch(topic::VIEW);
            self.arrange(now);
        }
    }

    /// Put it on the clipboard, if it is still there.
    fn put(&mut self, id: u64) -> bool {
        let Some(k) = self.st.stash.get(id).map(|i| i.kind.clone()) else { return false };
        let clip = match &k {
            StashKind::Text(t) | StashKind::Code { code: t, .. } => Some(Clip::Text(t.clone())),
            StashKind::Files(f) => Some(f.iter().filter(|f| Path::new(f).exists()).cloned().collect::<Vec<_>>()).filter(|f| !f.is_empty()).map(Clip::Files),
            StashKind::Image(p) => std::fs::read(p).ok().map(Clip::Png),
        };
        if !clip.zip(self.board.as_ref()).is_some_and(|(c, b)| b.put(c)) {
            return false;
        }
        let gone = self.st.stash.push(k, os::util::now(), None);
        self.stash_changed(gone);
        true
    }
    /// What can be done with one of them. True if the list is to close.
    pub fn clip_act(&mut self, a: &Act, now: Instant) -> bool {
        match a {
            Act::Paste(id) => {
                let id = *id;
                self.show(None, rect(0.0, 0.0, 0.0, 0.0), now);
                if self.put(id) {
                    // Into the window that gets the keyboard back.
                    self.orders.push(Order::Paste);
                }
                true
            }
            Act::StashCopy(id) => self.put(*id),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == *id) {
                    i.pinned ^= true;
                }
                self.stash_changed(vec![]);
                false
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(*id);
                self.stash_changed(gone);
                false
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.stash_changed(gone);
                false
            }
            Act::Sort(s) => {
                self.st.sort = *s;
                self.first_clip();
                false
            }
            _ => false,
        }
    }
}

/// How long a screenshot stays while somebody is busy with it.
const LINGER: Duration = Duration::from_secs(2);

/// Where screenshots go: the folder of Spectacle, and the one of pictures.
pub fn watch_shots(post: &Post) {
    let post = post.clone();
    std::thread::spawn(move || {
        let pictures = os::util::pictures_dir();
        let dirs = [pictures.join("Screenshots"), pictures];
        let shots = || -> Vec<PathBuf> {
            let all = dirs.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path());
            let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            all.filter(|p| (name(p).starts_with("screenshot") || name(p).starts_with("spectacle")) && name(p).ends_with(".png")).collect()
        };
        let changed = || dirs.each_ref().map(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok());
        // Only the end of a file tells whether all of it is there.
        let ended = |p: &PathBuf| {
            use std::io::{Read, Seek, SeekFrom};
            let mut end = [0; 8];
            std::fs::File::open(p).and_then(|mut f| f.seek(SeekFrom::End(-8)).and_then(|_| f.read_exact(&mut end))).is_ok() && end == *b"IEND\xaeB`\x82"
        };
        let mut was = changed();
        let mut had: std::collections::HashSet<PathBuf> = shots().into_iter().collect();
        let mut unfinished = false;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let now = changed();
            if now == was && !unfinished {
                continue;
            }
            (was, unfinished) = (now, false);
            for p in shots() {
                if had.contains(&p) {
                    continue;
                }
                // It may still be written; then it is there the next time.
                if !ended(&p) {
                    unfinished = true;
                } else if had.insert(p.clone()) {
                    post(Msg::Screenshot(p.to_string_lossy().into_owned()));
                }
            }
        }
    });
}

impl App {
    /// A screenshot was taken: the pill offers it for a while.
    pub fn screenshot(&mut self, file: String, now: Instant) {
        use std::io::Read;
        let mut b = [0; 24];
        let known = std::fs::File::open(&file).and_then(|mut f| f.read_exact(&mut b)).is_ok();
        let side = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let bytes = std::fs::metadata(&file).map_or(0, |m| m.len());
        // On the clipboard is the picture, or where it is.
        if known && self.st.cfg.alerts.shot_path {
            self.copy(&file);
        } else if let (true, Ok(b), Some(board)) = (known, std::fs::read(&file), self.board.as_ref()) {
            board.put(Clip::Png(b));
        }
        if !known || !self.st.cfg.feeds.clipboard {
            return;
        }
        let p = Picture { w: side(16), h: side(20), bytes, shot: true };
        let gone = self.st.stash.push(StashKind::Image(file.clone()), os::util::now(), Some(p));
        self.stash_changed(gone);
        let id = self.st.stash.items.iter().find(|i| i.kind == StashKind::Image(file.clone())).map(|i| i.id);
        if let Some(id) = id.filter(|_| self.st.cfg.alerts.shots) {
            self.st.shot = Some(Shot { id, until: now + Duration::from_secs(self.st.cfg.alerts.seconds as u64), away: false });
            self.touch(topic::PILL | topic::NOTES);
            self.arrange(now);
        }
    }
    /// Its time is up, unless somebody looks at it.
    pub fn shot_over(&mut self, now: Instant) -> bool {
        let Some(s) = self.st.shot.filter(|s| s.until <= now) else { return false };
        if self.open == Some(What::Shot) {
            self.st.shot = Some(Shot { until: now + LINGER, ..s });
            return false;
        }
        self.st.shot = None;
        true
    }
}
