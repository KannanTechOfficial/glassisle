//! The shell on Linux. The state, the layout and all views are those of Windows: the same files.
mod app;
mod cards;
mod carry;
mod claude;
mod clips;
#[path = "../controls.rs"]
mod controls;
mod daily;
#[cfg(feature = "hands")]
mod hands;
mod hall;
mod kde;
#[path = "../layout.rs"]
mod layout;
mod life;
mod lockcards;
mod memory;
#[path = "../notch_picture.rs"]
mod notch_picture;
mod parts;
mod point;
mod reader;
#[path = "../render.rs"]
mod render;
#[path = "../search.rs"]
mod search;
#[path = "../state.rs"]
mod state;
mod tools;
mod top;
mod twin;
#[path = "../ui.rs"]
mod ui;
#[path = "../views/mod.rs"]
mod views;
mod window;
mod windows;

use parts::{desk, icons, jobs, lock, notch, notes, overlay, update, web};

const HELP: &str = "smooth-linux [options]
  (nothing)          show the bar until it is ended with Ctrl+C
  --open home        with something open: home, day, start, quick, clips
  --show WHAT        the same with the one that runs, for shortcuts
  --demo             open and close by itself, and say how fast that went
  --seconds N        end after that long
  --replace-kde      take the place of the panels and pop-ups of Plasma, now and after signing in
  --restore-kde      give it back, and everything is as before
  --in-place         keep windows off the bar, and open Start with the Windows key
  --install          put it among the applications; KWin then says which windows are open
  --remove           take it out again
  --town NAME        the weather for this town, as if it had been chosen in the settings
  --click APP        click an app again and again, and say what its windows do
  --copy TEXT        copy a text, to try the clipboard list
  --trial            keep nothing of what is set
  --render VIEW FILE paint a view with made-up numbers into a PNG file";

fn main() {
    memory::begin();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--restore" || a == "--restore-kde") {
        lockcards::restore();
        kde::icons(false);
    }
    if let Some(done) = match args.first().map(String::as_str) {
        Some("--install") => Some(std::env::current_exe().map_err(|e| e.to_string()).and_then(|p| windows::install(&p))),
        Some("--replace-kde") => Some(kde::replace().map(|()| "the bar has taken the place of the panels of Plasma; --restore-kde gives it back".into())),
        Some("--restore-kde") => Some(kde::restore().map(|()| "Plasma has its panels and pop-ups back".into())),
        #[cfg(feature = "hands")]
        Some("--hands") => {
            if let Err(e) = hands::run(args.get(1).map_or("", String::as_str)) {
                eprintln!("{e}");
            }
            return;
        }
        Some("--copy") => {
            // It is there for as long as this runs.
            if let Some(b) = smooth_platform::clipboard::start(std::sync::Arc::new(drop)) {
                b.put(smooth_platform::clipboard::Clip::Text(args.get(1).cloned().unwrap_or_default()));
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            return;
        }
        Some(claude::FLAG) => return claude::line(),
        Some("--show") => {
            if let Err(e) = smooth_platform::serve::show(args.get(1).map_or("home", String::as_str)) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            return;
        }
        // What the utility window asks, with the same words as on Windows.
        Some("--reload") => return tell("reload"),
        Some("--arrange") => return tell("arrange"),
        Some("--notch-test") => return tell(&format!("island-{}", args.get(1).map_or("", String::as_str))),
        Some("--quit") => {
            tell(if args.get(1).is_some_and(|a| a == "next") { "next" } else { "quit" });
            // Come back only when it is gone, so that whatever follows can start a new one.
            let since = std::time::Instant::now();
            while smooth_platform::serve::runs() && since.elapsed().as_secs() < 10 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            lockcards::restore();
            kde::icons(false);
            return;
        }
        Some("--restore") => Some(kde::restore().map(|()| "Plasma has its panels and pop-ups back".into())),
        Some("--version") => Some(Ok(format!("GlassIsle {}", option_env!("GLASSISLE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))).into())),
        Some("--remove") => {
            lockcards::restore();
            kde::icons(false);
            Some(windows::remove())
        }
        _ => None,
    } {
        match done {
            Ok(f) => println!("{}", f.display()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // Opened from the menu while it runs: a second bar would lie on the first.
    if args.is_empty() && smooth_platform::serve::show("settings").is_ok() {
        return;
    }
    let done = if args.first().is_some_and(|a| a == "--render") { render::run(&args[1..]).map_err(|e| e.to_string()) } else { options(args).and_then(window::run) };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Tell the bar that runs.
fn tell(what: &str) {
    if let Err(e) = smooth_platform::serve::show(what) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// What can be opened by its name.
fn panel(name: &str) -> Option<state::What> {
    use smooth_core::config::Island;
    use state::{Quick, What};
    Some(match name {
        "home" => What::Home,
        "day" => What::Day,
        "start" => What::Start,
        "clips" => What::Clips,
        "weather" => What::Weather,
        "feeds" => What::Settings(state::Page::Feeds),
        "quick" => What::Quick(Quick::Main),
        "wifi" => What::Quick(Quick::Wifi),
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "sound" => What::Quick(Quick::Sound),
        "displays" => What::Quick(Quick::Displays),
        "settings" => What::Settings(state::Page::General),
        "tasks" => What::Widget(Island::TaskManager),
        "cpu" => What::Widget(Island::Cpu),
        "memory" => What::Widget(Island::Memory),
        "gpu" => What::Widget(Island::Gpu),
        "disk" => What::Widget(Island::Disk),
        "network" => What::Widget(Island::Network),
        "screentime" => What::Widget(Island::ScreenTime),
        "limits" => What::Widget(Island::Ai),
        "wallpaper" => What::Widget(Island::Wallpaper),
        "find" => What::Widget(Island::Find),
        "voice" => What::Widget(Island::Voice),
        _ => return None,
    })
}
fn options(args: Vec<String>) -> Result<window::Options, String> {
    let mut o = window::Options { demo: false, open: None, seconds: None, trial: false, click: None, town: None, in_place: false, screen: None };
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--demo" => o.demo = true,
            "--trial" => o.trial = true,
            // Beside the panels of Plasma: hides nothing and takes no keys.
            "--try" => {}
            "--in-place" => o.in_place = true,
            // The bar of the main screen starts one for each of the others.
            "--screen" => o.screen = Some((args.next().ok_or(HELP)?, args.next().ok_or(HELP)?)),
            "--town" => o.town = Some(args.next().ok_or(HELP)?),
            "--click" => o.click = Some(args.next().ok_or(HELP)?),
            "--seconds" => o.seconds = Some(args.next().and_then(|n| n.parse().ok()).ok_or(HELP)?),
            "--open" => {
                o.open = Some(args.next().and_then(|n| panel(&n)).ok_or(HELP)?);
            }
            _ => return Err(HELP.into()),
        }
    }
    Ok(o)
}
