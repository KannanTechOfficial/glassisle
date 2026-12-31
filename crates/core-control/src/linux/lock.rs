// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

use super::tools::{Bus, Object, Settings, ask};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const LOCK: Settings = Settings("kscreenlockerrc", &["Daemon"]);
const PICTURE: Settings = Settings(
    "kscreenlockerrc",
    &["Greeter", "Wallpaper", "org.kde.image", "General"],
);
const SESSION: Settings = Settings("ksmserverrc", &["General"]);

pub fn page() -> Result<Page, String> {
    let after = if LOCK.is("Autolock", true) {
        LOCK.or("Timeout", "5")
    } else {
        "0".to_owned()
    };
    let picture = PICTURE.or("Image", "");
    Ok(Page {
        sections: vec![
            Section::new(
                "Lock screen",
                vec![
                    Row::choice(
                        "after",
                        "Lock after",
                        after,
                        [
                            ("1", "1 minute"),
                            ("2", "2 minutes"),
                            ("5", "5 minutes"),
                            ("10", "10 minutes"),
                            ("15", "15 minutes"),
                            ("30", "30 minutes"),
                            ("60", "1 hour"),
                            ("0", "Never"),
                        ],
                    ),
                    Row::choice(
                        "grace",
                        "No password for the first",
                        LOCK.or("LockGrace", "5"),
                        [
                            ("0", "Always asks"),
                            ("5", "5 seconds"),
                            ("30", "30 seconds"),
                            ("60", "1 minute"),
                            ("300", "5 minutes"),
                        ],
                    ),
                    Row::switch("resume", "Lock after sleep", LOCK.is("LockOnResume", true)),
                    Row::text(
                        "picture",
                        "Picture",
                        picture.strip_prefix("file://").unwrap_or(&picture),
                        "/home/…/picture.jpg",
                    ),
                    Row::item(
                        "now",
                        "Lock now",
                        "lock",
                        "",
                        false,
                        vec![Button::new("lock", "Lock").main()],
                    ),
                ],
            ),
            Section::new(
                "Signing in and out",
                vec![
                    Row::switch(
                        "confirm",
                        "Ask before shutting down",
                        SESSION.is("confirmLogout", true),
                    ),
                    Row::choice(
                        "session",
                        "Open at sign-in",
                        SESSION.or("loginMode", "restorePreviousLogout"),
                        [
                            ("restorePreviousLogout", "What was open"),
                            ("restoreSavedSession", "What was saved"),
                            ("emptySession", "Nothing"),
                        ],
                    ),
                ],
            ),
        ],
        live: false,
    })
}

pub fn act(what: &Use) -> Done {
    match what.row {
        "after" => {
            let never = what.value == "0";
            LOCK.set("Autolock", if never { "false" } else { "true" })?;
            if !never {
                LOCK.set("Timeout", what.value)?;
            }
        }
        "grace" => LOCK.set("LockGrace", what.value)?,
        "resume" => LOCK.set("LockOnResume", what.value)?,
        "picture" => {
            let path = what.value.trim();
            if !std::path::Path::new(path).is_file() {
                return Err("There is no such picture".to_owned());
            }
            let address = format!("file://{path}");
            PICTURE.set("Image", &address)?;
            PICTURE.set("PreviewImage", &address)?;
        }
        "now" => {
            ask("loginctl", &["lock-session"])?;
            return done();
        }
        "confirm" => SESSION.set("confirmLogout", what.value)?,
        "session" => SESSION.set("loginMode", what.value)?,
        _ => return unknown(),
    }
    let _ = Object(
        Bus::User,
        "org.kde.screensaver",
        "/ScreenSaver",
        "org.kde.screensaver",
    )
    .call("configure", &[]);
    done()
}
