// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The statistics on Linux: a surface of the layer shell above everything,
//! full screen included, that lets every click through. The keys are not here:
//! Wayland shows no program the keys that are meant for another one.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use smithay_client_toolkit as sctk;

use sctk::compositor::{CompositorHandler, CompositorState, Region};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::{wl_output, wl_shm, wl_surface};
use sctk::reexports::client::{Connection, EventQueue, QueueHandle};
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use sctk::shm::slot::{Buffer as Shown, SlotPool};
use sctk::shm::{Shm, ShmHandler};
use sctk::{delegate_registry, registry_handlers};

use super::picture::{Palette, Picture, SHADOWS, ink_of, letters_of, set};
use super::readout::{Line, lines};
use super::{Message, Scene, Spot, start_at};

static THREAD: Mutex<Option<Sender<Message>>> = Mutex::new(None);

pub fn show(scene: Scene) {
    let mut thread = THREAD.lock().unwrap();
    let wanted =
        scene.spots.iter().any(|spot| spot.statistics) && !scene.statistics.metrics.is_empty();
    if !wanted {
        // It ends when nobody can tell it anything any more.
        *thread = None;
        return;
    }
    let Err(back) = (match thread.as_ref() {
        Some(to) => to.send(Message::Scene(Box::new(scene))),
        None => Err(std::sync::mpsc::SendError(Message::Scene(Box::new(scene)))),
    }) else {
        return;
    };
    let (to, from) = channel();
    let _ = to.send(back.0);
    let started = std::thread::Builder::new()
        .name("overlay".to_owned())
        .spawn(move || {
            if let Err(error) = run(&from) {
                tracing::warn!(error, "the statistics on the screen ended");
            }
        });
    *thread = started.is_ok().then_some(to);
}

pub fn tell(message: Message) {
    if let Some(to) = THREAD.lock().unwrap().as_ref() {
        let _ = to.send(message);
    }
}

/// Letters, with the fonts of this PC.
struct Pen {
    fonts: FontSystem,
    glyphs: SwashCache,
}

impl Pen {
    fn text(&mut self, text: &str, bold: bool, size: f32) -> Buffer {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.35));
        buffer.set_size(None, None);
        let weight = if bold { Weight::BOLD } else { Weight::MEDIUM };
        let attrs = Attrs::new().family(Family::SansSerif).weight(weight);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    fn width_of(&mut self, text: &str, bold: bool, size: f32) -> f32 {
        let buffer = self.text(text, bold, size);
        buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
    }

    /// The same picture as Direct2D makes on Windows, see `paint.rs`.
    fn statistics(&mut self, said: &[Line], scene: &Scene, scale: f32, margin: i32) -> Picture {
        let settings = &scene.statistics;
        let dark = match scene.look.mode.as_str() {
            "dark" => true,
            "light" => false,
            _ => core_system::os::apps_are_dark(),
        };
        let ink = ink_of(settings, &Palette::of(&scene.look.theme, dark));
        let size = scale * letters_of(settings);
        let (row, pad_x, pad_y) = (size * 1.35, 10.0 * scale, 6.0 * scale);
        let (pieces, width, rows) = set(said, &settings.layout, size, |text, bold| {
            self.width_of(text, bold, size)
        });
        let edge = margin as f32;
        let (wide, high) = (width + 2.0 * pad_x, rows as f32 * row + 2.0 * pad_y);
        let (w, h) = (
            wide.ceil() as i32 + 2 * margin,
            high.ceil() as i32 + 2 * margin,
        );
        let mut letters = Picture {
            width: w,
            height: h,
            px: vec![0; (w * h * 4) as usize],
        };
        for piece in &pieces {
            let mut buffer = self.text(&piece.text, piece.bold, size);
            let color = Color::rgba(ink[0], ink[1], ink[2], if piece.faint { 153 } else { 255 });
            let left = (edge + pad_x + piece.x).round() as i32;
            let top = (edge + pad_y + piece.row as f32 * row).round() as i32;
            buffer.draw(
                &mut self.fonts,
                &mut self.glyphs,
                color,
                |x, y, bw, bh, color| {
                    for y in y + top..y + top + bh as i32 {
                        for x in x + left..x + left + bw as i32 {
                            dot(&mut letters, x, y, color.as_rgba());
                        }
                    }
                },
            );
        }
        let mut done = panel(
            w,
            h,
            [edge, edge, wide, high],
            8.0 * scale,
            settings.opacity,
        );
        for (sigma, down, strength) in SHADOWS {
            done.under(&letters.shadow(sigma * scale, down * scale, strength, false));
        }
        done.under(&letters);
        done
    }
}

/// Lays one colour over one pixel.
fn dot(picture: &mut Picture, x: i32, y: i32, [r, g, b, a]: [u8; 4]) {
    if x < 0 || y < 0 || x >= picture.width || y >= picture.height || a == 0 {
        return;
    }
    let at = ((y * picture.width + x) * 4) as usize;
    let alpha = u32::from(a);
    for (low, high) in picture.px[at..at + 4].iter_mut().zip([b, g, r, 255]) {
        let new = u32::from(high) * alpha + u32::from(*low) * (255 - alpha);
        *low = ((new + 127) / 255) as u8;
    }
}

/// The dark ground, `opacity` percent of black with round corners.
fn panel(width: i32, height: i32, [x, y, w, h]: [f32; 4], radius: f32, opacity: u8) -> Picture {
    let mut px = vec![0u8; (width * height * 4) as usize];
    let (middle_x, middle_y) = (x + w / 2.0, y + h / 2.0);
    for (at, pixel) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (px, py) = (at as i32 % width, at as i32 / width);
        let across = (px as f32 + 0.5 - middle_x).abs() - (w / 2.0 - radius);
        let along = (py as f32 + 0.5 - middle_y).abs() - (h / 2.0 - radius);
        let out = across.max(0.0).hypot(along.max(0.0)) + across.max(along).min(0.0) - radius;
        let covered = (0.5 - out).clamp(0.0, 1.0);
        pixel[3] = (covered * f32::from(opacity.min(100)) * 2.55).round() as u8;
    }
    Picture { width, height, px }
}

/// One surface.
struct Pane {
    spot: Spot,
    layer: LayerSurface,
    margin: i32,
    said: Vec<Line>,
    picture: Option<Picture>,
    /// Kept while the desktop reads from it.
    shown: Option<Shown>,
    ready: bool,
    stale: bool,
    visible: bool,
}

struct Hud {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    pen: Pen,
    scene: Option<Scene>,
    panes: Vec<Pane>,
}

fn run(from: &Receiver<Message>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|error| error.to_string())?;
    let (globals, mut queue): (_, EventQueue<Hud>) =
        registry_queue_init(&conn).map_err(|error| error.to_string())?;
    let handle = queue.handle();
    let shm = Shm::bind(&globals, &handle).map_err(|error| error.to_string())?;
    let mut hud = Hud {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &handle),
        compositor: CompositorState::bind(&globals, &handle).map_err(|error| error.to_string())?,
        shell: LayerShell::bind(&globals, &handle)
            .map_err(|_| "this desktop has no layer shell".to_owned())?,
        pool: SlotPool::new(400 * 400 * 4, &shm).map_err(|error| error.to_string())?,
        shm,
        pen: Pen {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
        },
        scene: None,
        panes: Vec::new(),
    };
    queue
        .roundtrip(&mut hud)
        .map_err(|error| error.to_string())?;
    loop {
        // The values come once a second, which is often enough to hear from
        // the desktop as well. A new surface is waited for.
        let wait = if hud.panes.iter().any(|pane| pane.stale) {
            40
        } else {
            1000
        };
        match from.recv_timeout(Duration::from_millis(wait)) {
            Ok(message) => {
                hud.hear(message, &handle);
                while let Ok(message) = from.try_recv() {
                    hud.hear(message, &handle);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                hud.panes.clear();
                let _ = conn.flush();
                return Ok(());
            }
        }
        queue
            .roundtrip(&mut hud)
            .map_err(|error| error.to_string())?;
        hud.draw();
        conn.flush().map_err(|error| error.to_string())?;
    }
}

impl Hud {
    fn hear(&mut self, message: Message, handle: &QueueHandle<Self>) {
        match message {
            Message::Scene(scene) => {
                let mut scene = *scene;
                if let Some(old) = self.scene.take() {
                    // What was heard since is newer.
                    scene.snapshot = old.snapshot.or(scene.snapshot);
                    scene.away = old.away;
                }
                self.scene = Some(scene);
                self.arrange(handle);
            }
            Message::Snapshot(snapshot) => {
                if let Some(scene) = &mut self.scene {
                    scene.snapshot = Some(*snapshot);
                }
                self.stale();
            }
            Message::Away(away) => {
                if let Some(scene) = &mut self.scene {
                    scene.away = away;
                }
                self.stale();
            }
            Message::Preview(_) | Message::Input(_) | Message::Voice(_) => {}
        }
    }

    fn stale(&mut self) {
        for pane in &mut self.panes {
            pane.stale = true;
        }
    }

    /// The screen of that name, as `core_system::displays` makes its key.
    fn output(&self, key: &str) -> Option<wl_output::WlOutput> {
        self.outputs.outputs().find(|output| {
            self.outputs
                .info(output)
                .and_then(|info| info.name)
                .is_some_and(|name| format!("DISPLAY#{}", name.to_uppercase()) == key)
        })
    }

    fn arrange(&mut self, handle: &QueueHandle<Self>) {
        let spots: Vec<Spot> = self
            .scene
            .iter()
            .flat_map(|scene| &scene.spots)
            .filter(|spot| spot.statistics)
            .cloned()
            .collect();
        self.panes
            .retain(|pane| spots.iter().any(|spot| spot.key == pane.spot.key));
        for spot in spots {
            if let Some(pane) = self.panes.iter_mut().find(|pane| pane.spot.key == spot.key) {
                pane.spot = spot;
                pane.said.clear();
                pane.stale = true;
                continue;
            }
            let surface = self.compositor.create_surface(handle);
            let layer = self.shell.create_layer_surface(
                handle,
                surface,
                Layer::Overlay,
                Some("glassisle-statistics"),
                self.output(&spot.key).as_ref(),
            );
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            // Over the bar as well, and nothing makes room for it.
            layer.set_exclusive_zone(-1);
            layer.set_size(1, 1);
            if let Ok(nothing) = Region::new(&self.compositor) {
                layer
                    .wl_surface()
                    .set_input_region(Some(nothing.wl_region()));
            }
            layer.commit();
            self.panes.push(Pane {
                spot,
                layer,
                margin: 0,
                said: Vec::new(),
                picture: None,
                shown: None,
                ready: false,
                stale: true,
                visible: false,
            });
        }
    }

    fn draw(&mut self) {
        let Some(scene) = &self.scene else { return };
        let said = lines(&scene.statistics.metrics, scene.snapshot.as_ref(), &clock());
        for pane in self
            .panes
            .iter_mut()
            .filter(|pane| pane.ready && pane.stale)
        {
            pane.stale = false;
            let rests = scene.statistics.hide_idle
                && scene
                    .away
                    .as_ref()
                    .is_some_and(|awake| crate::idle::rests(Some(&pane.spot.key), awake));
            if rests {
                if pane.visible {
                    pane.visible = false;
                    // Without a picture it is gone, and asks for its place anew.
                    pane.layer.wl_surface().attach(None, 0, 0);
                    pane.layer.commit();
                    pane.ready = false;
                    pane.said.clear();
                    pane.layer.set_size(1, 1);
                    pane.layer.commit();
                }
                continue;
            }
            if said == pane.said && pane.visible {
                continue;
            }
            // Drawn larger by whole steps, and the desktop makes it fit.
            let steps = pane.spot.scale.ceil().max(1.0) as i32;
            pane.margin = 10 * steps;
            let picture = self.pen.statistics(&said, scene, steps as f32, pane.margin);
            pane.said.clone_from(&said);
            pane.picture = Some(picture);
            let Some(picture) = &pane.picture else {
                continue;
            };
            // Whole steps, or the desktop refuses it.
            let (w, h) = (
                (picture.width + steps - 1) / steps * steps,
                (picture.height + steps - 1) / steps * steps,
            );
            let Ok((shown, canvas)) =
                self.pool
                    .create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
            else {
                continue;
            };
            canvas.fill(0);
            for (to, from) in canvas
                .chunks_exact_mut((w * 4) as usize)
                .zip(picture.px.chunks_exact((picture.width * 4) as usize))
            {
                to[..from.len()].copy_from_slice(from);
            }
            let around = 2 * pane.margin / steps;
            let (wide, high) = (w / steps, h / steps);
            let scale = pane.spot.scale.max(0.1);
            let room = |length: i32| (f64::from(length) / scale).round() as i32;
            let place = |all: i32, size: i32, percent: u8| {
                start_at(0, room(all), size - around, percent) - around / 2
            };
            let surface = pane.layer.wl_surface();
            surface.set_buffer_scale(steps);
            surface.damage_buffer(0, 0, w, h);
            if shown.attach_to(surface).is_err() {
                continue;
            }
            pane.layer.set_size(wide as u32, high as u32);
            pane.layer.set_margin(
                place(pane.spot.all[3], high, scene.statistics.y),
                0,
                0,
                place(pane.spot.all[2], wide, scene.statistics.x),
            );
            pane.layer.commit();
            pane.shown = Some(shown);
            pane.visible = true;
        }
    }
}

/// The time as this PC writes it, without seconds.
fn clock() -> String {
    static HALF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let said = |format: &str| {
        core_system::os::hidden_command("date")
            .arg(format)
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    // Whether there is something for the two halves of the day.
    let half = *HALF.get_or_init(|| {
        let whole = said("+%X").to_lowercase();
        let word = said("+%p").to_lowercase();
        !word.is_empty() && whole.contains(&word)
    });
    said(if half { "+%-I:%M %p" } else { "+%H:%M" })
}

impl CompositorHandler for Hud {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl LayerShellHandler for Hud {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.panes.retain(|pane| &pane.layer != layer);
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        for pane in self.panes.iter_mut().filter(|pane| &pane.layer == layer) {
            pane.stale |= !pane.ready;
            pane.ready = true;
        }
    }
}

impl OutputHandler for Hud {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Hud {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Hud {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

delegate_registry!(Hud);
sctk::delegate_dispatch2!(Hud);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_is_round_and_as_dark_as_asked() {
        let picture = panel(60, 40, [10.0, 10.0, 40.0, 20.0], 8.0, 50);
        let alpha = |x: usize, y: usize| picture.px[(y * 60 + x) * 4 + 3];
        assert_eq!((alpha(30, 20), alpha(10, 10), alpha(5, 20)), (128, 0, 0));
    }

    #[test]
    fn the_time_is_there() {
        assert!(clock().contains(':'));
    }
}
