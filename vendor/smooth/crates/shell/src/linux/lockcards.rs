//! Cards on the lock screen: painted onto the picture it shows, as on Windows (`lock.rs`). Plasma reads the name of the picture when
//! the lock screen comes, so it is made before: soon after something on it has changed, and looked at again every few minutes. The
//! picture from before is kept, and comes back when this is switched off or the bar leaves.
use crate::app::{App, Msg};
use smooth_compose::Bitmap;
use smooth_platform::image::Pixels;
use smooth_platform::{lockscreen as os, util, wallpaper};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5 * 60);
const SOON: Duration = Duration::from_millis(2500);
/// One at a time writes there.
static FILES: Mutex<()> = Mutex::new(());

/// The picture without cards, as large as the screen, and a small blurred copy for the glass.
pub struct Base {
    whole: Pixels,
    blurred: Pixels,
}
#[derive(Default)]
pub struct Lock {
    pub at: Option<Instant>,
    /// What the cards looked like that are there now.
    there: u64,
    on: bool,
}

fn folder() -> PathBuf {
    util::data_dir().join("lock")
}
fn ours(image: &str, dir: &Path) -> bool {
    Path::new(image.strip_prefix("file://").unwrap_or(image)).starts_with(dir)
}
/// What was there before: the first line of a file, empty if nobody had chosen anything.
fn before(dir: &Path) -> Option<Option<String>> {
    std::fs::read_to_string(dir.join("before")).ok().map(|t| Some(t.trim().to_string()).filter(|t| !t.is_empty()))
}
/// The picture of the user. `now`: what is set, which is theirs unless we have put it there.
fn origin(dir: &Path, now: Option<String>) -> std::io::Result<Option<String>> {
    if now.as_deref().is_some_and(|n| ours(n, dir)) {
        return Ok(before(dir).flatten());
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("before"), now.as_deref().unwrap_or_default())?;
    Ok(now)
}
/// Bring back what was there before. What the user has chosen since stays.
pub fn restore() {
    let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder();
    let Some(was) = before(&dir) else { return };
    if os::current().is_some_and(|n| ours(&n, &dir)) && !os::set(was.as_deref()) {
        return;
    }
    for f in ["before", "cards-0.png", "cards-1.png"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
}

impl App {
    fn lock_wanted(&self) -> bool {
        let d = &self.st.cfg.desktop;
        d.lock && !self.trial && d.on(true).next().is_some()
    }
    /// The settings may have changed. Not at once: whoever moves a card is not done with the first step.
    pub fn lock_changed(&mut self) {
        if self.trial {
            return;
        }
        let wanted = self.lock_wanted();
        let was = std::mem::replace(&mut self.lock.on, wanted);
        if self.lock.on {
            self.lock.at = Some(Instant::now() + SOON);
        } else {
            (self.lock.at, self.lock.there) = (None, 0);
            if was || folder().join("before").exists() {
                std::thread::spawn(restore);
            }
        }
    }
    pub fn lock_tick(&mut self, now: Instant) {
        if self.lock.at.take_if(|t| *t <= now).is_none() || !self.lock_wanted() {
            return;
        }
        self.lock.at = Some(now + EVERY);
        self.st.lock_source = os::source();
        if self.st.lock_source != os::Source::Picture {
            return;
        }
        let (post, k) = (self.post.clone(), self.dense);
        let (w, h) = ((self.whole().0 * k) as u32, (self.whole().1 * k) as u32);
        std::thread::spawn(move || {
            let was = {
                let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
                origin(&folder(), os::current())
            };
            let Ok(was) = was else { return };
            let picture = match was.map(|n| wallpaper::whole(&n)).filter(|n| Path::new(n).is_file()) {
                Some(n) => wallpaper::Picture::File(n),
                None => wallpaper::current(),
            };
            let whole = wallpaper::pixels(&picture, w, h);
            let mut blurred = whole.shrink((w / 8).max(1), (h / 8).max(1));
            blurred.blur(9);
            blurred.saturate(1.35);
            post(Msg::LockBase(Arc::new(Base { whole, blurred })));
        });
    }
    pub fn lock_base(&mut self, base: Arc<Base>) {
        if !self.lock_wanted() {
            return;
        }
        let wall = Bitmap::new(base.blurred.w, base.blurred.h, base.blurred.bgra.clone());
        let painted = crate::parts::lock::onto(&self.gfx, &self.st, &wall, (base.whole.w, base.whole.h), self.dense);
        let sum = {
            let mut h = std::hash::DefaultHasher::new();
            painted.iter().for_each(|(at, p)| (at, &p.bgra).hash(&mut h));
            (base.whole.w, base.whole.h, &base.blurred.bgra).hash(&mut h);
            h.finish().max(1)
        };
        if std::mem::replace(&mut self.lock.there, sum) == sum {
            return;
        }
        std::thread::spawn(move || {
            let mut whole = base.whole.clone();
            painted.iter().for_each(|(at, p)| crate::parts::lock::lay(&mut whole, *at, p));
            let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
            let dir = folder();
            // Without the one from before there would be no way back.
            if before(&dir).is_none() {
                return;
            }
            // Never the file that is being shown.
            let file = dir.join(format!("cards-{}.png", sum % 2));
            if smooth_platform::image::save_png(&file, &whole).is_ok() {
                os::set(Some(&format!("file://{}", file.display())));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_from_before_is_never_one_of_ours() {
        let dir = std::env::temp_dir().join(format!("glassisle-lock-{}", std::process::id()));
        let own = format!("file://{}", dir.join("cards-1.png").display());
        assert_eq!(origin(&dir, Some("file:///home/a.jpg".into())).unwrap().as_deref(), Some("file:///home/a.jpg"));
        assert_eq!(origin(&dir, Some(own.clone())).unwrap().as_deref(), Some("file:///home/a.jpg"));
        // Another one was chosen since.
        assert_eq!(origin(&dir, Some("/b.png".into())).unwrap().as_deref(), Some("/b.png"));
        assert_eq!(before(&dir), Some(Some("/b.png".into())));
        // Nobody had chosen any.
        assert_eq!(origin(&dir, None).unwrap(), None);
        assert_eq!(before(&dir), Some(None));
        assert_eq!(origin(&dir, Some(own)).unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
