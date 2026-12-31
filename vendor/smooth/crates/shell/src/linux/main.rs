//! The shell on Linux. The state, the layout and all views are those of Windows: the same files.
mod app;
mod kde;
#[path = "../layout.rs"]
mod layout;
#[path = "../notch_picture.rs"]
mod notch_picture;
mod parts;
#[path = "../render.rs"]
mod render;
#[path = "../search.rs"]
mod search;
#[path = "../state.rs"]
mod state;
#[path = "../ui.rs"]
mod ui;
#[path = "../views/mod.rs"]
mod views;
mod window;
mod windows;

use parts::{desk, icons, jobs, lock, notch, notes, overlay, update, web};

const HELP: &str = "smooth-linux [options]
  (nothing)          show the bar until it is ended with Ctrl+C
  --open home        with something open: home, day, start, quick
  --demo             open and close by itself, and say how fast that went
  --seconds N        end after that long
  --replace-kde      take the place of the panels and pop-ups of Plasma, now and after signing in
  --restore-kde      give it back, and everything is as before
  --in-place         keep windows off the bar, and open Start with the Windows key
  --install          put it among the applications; KWin then says which windows are open
  --remove           take it out again
  --town NAME        the weather for this town, as if it had been chosen in the settings
  --click APP        click an app again and again, and say what its windows do
  --trial            keep nothing of what is set
  --render VIEW FILE paint a view with made-up numbers into a PNG file";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(done) = match args.first().map(String::as_str) {
        Some("--install") => Some(std::env::current_exe().map_err(|e| e.to_string()).and_then(|p| windows::install(&p))),
        Some("--replace-kde") => Some(kde::replace().map(|()| "the bar has taken the place of the panels of Plasma; --restore-kde gives it back".into())),
        Some("--restore-kde") => Some(kde::restore().map(|()| "Plasma has its panels and pop-ups back".into())),
        Some("--remove") => Some(windows::remove()),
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
    let done = if args.first().is_some_and(|a| a == "--render") { render::run(&args[1..]).map_err(|e| e.to_string()) } else { options(args).and_then(window::run) };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn options(args: Vec<String>) -> Result<window::Options, String> {
    use state::{Quick, What};
    let mut o = window::Options { demo: false, open: None, seconds: None, trial: false, click: None, town: None, in_place: false };
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--demo" => o.demo = true,
            "--trial" => o.trial = true,
            "--in-place" => o.in_place = true,
            "--town" => o.town = Some(args.next().ok_or(HELP)?),
            "--click" => o.click = Some(args.next().ok_or(HELP)?),
            "--seconds" => o.seconds = Some(args.next().and_then(|n| n.parse().ok()).ok_or(HELP)?),
            "--open" => {
                o.open = Some(match args.next().as_deref() {
                    Some("home") => What::Home,
                    Some("day") => What::Day,
                    Some("start") => What::Start,
                    Some("weather") => What::Weather,
                    Some("feeds") => What::Settings(state::Page::Feeds),
                    Some("quick") => What::Quick(Quick::Main),
                    _ => return Err(HELP.into()),
                })
            }
            _ => return Err(HELP.into()),
        }
    }
    Ok(o)
}
