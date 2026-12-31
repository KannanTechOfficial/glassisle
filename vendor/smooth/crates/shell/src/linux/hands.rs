//! Presses keys and clicks, to try the bar in a KWin that nobody sees. Only there with the feature `hands`: whoever can start the
//! bar could do anything with it otherwise.
use sctk::reexports::client::globals::{registry_queue_init, GlobalListContents};
use sctk::reexports::client::protocol::wl_registry::{self, WlRegistry};
use sctk::reexports::client::{delegate_noop, Connection, Dispatch, QueueHandle};
use smithay_client_toolkit as sctk;
use std::time::Duration;
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct Hands;
impl Dispatch<WlRegistry, GlobalListContents> for Hands {
    fn event(_: &mut Self, _: &WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(Hands: OrgKdeKwinFakeInput);

/// `key 28`, `move 400 500`, `click 400 500`, `right 400 500`, `drag 1 2 300 400`, `wait 300`, with commas between them. Keys as Linux numbers them.
pub fn run(what: &str) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<Hands>(&conn).map_err(|e| e.to_string())?;
    let f: OrgKdeKwinFakeInput = globals.bind(&queue.handle(), 4..=5, ()).map_err(|e| e.to_string())?;
    f.authenticate("tries".into(), "tries".into());
    for step in what.split(',') {
        let mut w = step.split_whitespace();
        let (name, n) = (w.next().unwrap_or_default(), w.map(|n| n.parse::<f64>().map_err(|e| format!("{step}: {e}"))).collect::<Result<Vec<_>, _>>()?);
        let mut wait = 40;
        match (name, n.as_slice()) {
            // Here and there, as quickly as a good mouse says so.
            ("wander", [n, x, y]) => {
                for i in 0..*n as u32 {
                    f.pointer_motion_absolute(*x + f64::from(i % 200), *y);
                    queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            // So many small steps of a touchpad, quickly.
            ("wheel", [n, by]) => {
                for _ in 0..*n as u32 {
                    f.axis(0, *by);
                    queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
            ("wait", [t]) => wait = *t as u64,
            ("key", all) => {
                all.iter().for_each(|k| f.keyboard_key(*k as u32, 1));
                all.iter().rev().for_each(|k| f.keyboard_key(*k as u32, 0));
            }
            ("move" | "click" | "right", [x, y]) => {
                f.pointer_motion_absolute(*x, *y);
                if name != "move" {
                    let b = if name == "click" { 0x110 } else { 0x111 };
                    queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(60));
                    f.button(b, 1);
                    f.button(b, 0);
                }
            }
            ("drag", [x, y, to_x, to_y]) => {
                f.pointer_motion_absolute(*x, *y);
                f.button(0x110, 1);
                for i in 1..=12 {
                    let part = f64::from(i) / 12.0;
                    f.pointer_motion_absolute(x + (to_x - x) * part, y + (to_y - y) * part);
                    queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(16));
                }
                f.button(0x110, 0);
            }
            // A finger: it comes, goes along, and leaves.
            ("touch", [x, y, to_x, to_y]) => {
                f.touch_down(0, *x, *y);
                f.touch_frame();
                for i in 1..=10 {
                    let part = f64::from(i) / 10.0;
                    queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
                    std::thread::sleep(Duration::from_millis(16));
                    f.touch_motion(0, x + (to_x - x) * part, y + (to_y - y) * part);
                    f.touch_frame();
                }
                f.touch_up(0);
                f.touch_frame();
            }
            _ => return Err(format!("not known: {step}")),
        }
        queue.roundtrip(&mut Hands).map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(wait));
    }
    Ok(())
}
