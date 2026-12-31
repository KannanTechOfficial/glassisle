//! The picture of the lock screen of Plasma, as it is written down in its settings. The lock screen reads them when it comes.
use super::run;
use super::util;

/// Who chooses the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The user has chosen one, and it can be exchanged.
    #[default]
    Picture,
    Spotlight,
    Slideshow,
    /// The administrator of this computer.
    Managed,
}

const FILE: &str = "kscreenlockerrc";
const PLACE: [&str; 4] = ["Greeter", "Wallpaper", "org.kde.image", "General"];

fn text() -> String {
    std::fs::read_to_string(util::config_dir().join(FILE)).unwrap_or_default()
}
fn from(text: &str) -> Source {
    match util::value(text, "Greeter", "WallpaperPlugin").as_deref() {
        None | Some("" | "org.kde.image") => Source::Picture,
        Some("org.kde.slideshow") => Source::Slideshow,
        // Another picture every day, a colour, a film.
        Some(_) => Source::Spotlight,
    }
}
pub fn source() -> Source {
    from(&text())
}
/// As it is written there. `None`: nobody has chosen one, and Plasma shows its own.
pub fn current() -> Option<String> {
    util::value(&text(), &PLACE.join("]["), "Image").filter(|i| !i.is_empty())
}
pub fn set(image: Option<&str>) -> bool {
    ["Image", "PreviewImage"].iter().all(|key| {
        let mut args = vec!["--file", FILE];
        PLACE.iter().for_each(|g| args.extend(["--group", g]));
        args.extend(["--key", key]);
        match image {
            Some(i) => args.extend(["--", i]),
            None => args.push("--delete"),
        }
        run::tell("kwriteconfig6", &args)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_picture_of_the_user_is_exchanged() {
        assert_eq!(from(""), Source::Picture);
        assert_eq!(from("[Greeter]\nWallpaperPlugin=org.kde.image\n"), Source::Picture);
        assert_eq!(from("[Greeter]\nWallpaperPlugin=org.kde.potd\n"), Source::Spotlight);
        let text = "[Greeter]\nWallpaperPlugin=org.kde.slideshow\n\n[Greeter][Wallpaper][org.kde.image][General]\nImage=file:///a.jpg\n";
        assert_eq!(from(text), Source::Slideshow);
        assert_eq!(util::value(text, &PLACE.join("]["), "Image").as_deref(), Some("file:///a.jpg"));
    }
}
