// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The statistics and the keys on Linux: surfaces of the layer shell above
//! everything, full screen included, that let every click through.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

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

use super::board::Board;
use super::layout::{Layout, Part, arranged, layout_keys, parts};
use super::picture::{Palette, Picture, SHADOWS, ink_of, letters_of, set};
use super::presses::Presses;
use super::readout::{Line, lines};
use super::{Message, Scene, Spot, start_at};

static THREAD: Mutex<Option<Sender<Message>>> = Mutex::new(None);

pub fn show(scene: Scene) {
    let mut thread = THREAD.lock().unwrap();
    let wanted = scene
        .spots
        .iter()
        .any(|spot| spot.keys || spot.statistics && !scene.statistics.metrics.is_empty());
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
                tracing::warn!(error, "what is on the screen ended");
            }
        });
    *thread = started.is_ok().then_some(to);
}

pub fn tell(message: Message) {
    if let Some(to) = THREAD.lock().unwrap().as_ref() {
        let _ = to.send(message);
    }
}

/// The fonts of this PC. The library has a name of its own for the usual one,
/// which need not be there; the system knows which it is.
fn fonts() -> FontSystem {
    let mut all = FontSystem::new();
    let usual = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "sans-serif"])
        .output()
        .ok()
        .and_then(|said| String::from_utf8(said.stdout).ok())
        .filter(|name| !name.is_empty());
    if let Some(name) = usual {
        all.db_mut().set_sans_serif_family(name);
    }
    all
}

/// The weight the font of this PC has that comes closest. Asked for one it
/// lacks, the library would take any other font that has it.
fn weight_near(fonts: &FontSystem, wanted: Weight) -> Weight {
    let db = fonts.db();
    db.query(&cosmic_text::fontdb::Query {
        families: &[Family::SansSerif],
        weight: wanted,
        ..Default::default()
    })
    .and_then(|id| db.face(id))
    .map_or(wanted, |face| face.weight)
}

/// Letters, with the fonts of this PC.
pub struct Pen {
    fonts: FontSystem,
    glyphs: SwashCache,
}

fn palette_of(scene: &Scene) -> Palette {
    let dark = match scene.look.mode.as_str() {
        "dark" => true,
        "light" => false,
        _ => core_system::os::apps_are_dark(),
    };
    Palette::of(&scene.look.theme, dark)
}

impl Pen {
    pub fn new() -> Self {
        Self {
            fonts: fonts(),
            glyphs: SwashCache::new(),
        }
    }

    /// One line in the middle of a place.
    pub fn centred(
        &mut self,
        to: &mut Picture,
        text: &str,
        size: f32,
        [x, y, w, h]: [f32; 4],
        [r, g, b, a]: [u8; 4],
    ) {
        if text.is_empty() {
            return;
        }
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.35));
        buffer.set_size(None, None);
        let weight = weight_near(&self.fonts, Weight::SEMIBOLD);
        let attrs = Attrs::new().family(Family::SansSerif).weight(weight);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let wide = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);
        let left = (x + (w - wide) / 2.0).round() as i32;
        let top = (y + (h - size * 1.35) / 2.0).round() as i32;
        let color = Color::rgba(r, g, b, a);
        buffer.draw(
            &mut self.fonts,
            &mut self.glyphs,
            color,
            |x, y, bw, bh, color| {
                for y in y + top..y + top + bh as i32 {
                    for x in x + left..x + left + bw as i32 {
                        dot(to, x, y, color.as_rgba());
                    }
                }
            },
        );
    }

    fn text(&mut self, text: &str, bold: bool, size: f32) -> Buffer {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.35));
        buffer.set_size(None, None);
        let weight = if bold { Weight::BOLD } else { Weight::MEDIUM };
        let weight = weight_near(&self.fonts, weight);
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
        let ink = ink_of(settings, &palette_of(scene));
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Statistics,
    Keys(Part),
}

/// One surface.
struct Pane {
    what: What,
    spot: Spot,
    board: Option<Board>,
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
    layout: Layout,
    presses: Presses,
    /// When something that is lit changes by itself.
    next: Option<Duration>,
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
        pen: Pen::new(),
        scene: None,
        panes: Vec::new(),
        layout: Layout::default(),
        presses: Presses::default(),
        next: None,
    };
    queue
        .roundtrip(&mut hud)
        .map_err(|error| error.to_string())?;
    loop {
        // The values come once a second, which is often enough to hear from
        // the desktop as well. A new surface is waited for.
        let wait = if hud.panes.iter().any(|pane| pane.stale) {
            Duration::from_millis(40)
        } else {
            Duration::from_secs(1)
        };
        match from.recv_timeout(hud.next.map_or(wait, |next| next.min(wait))) {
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
    /// Those that are there at the beginning are known already.
    fn screens_changed(&self) {
        if self.scene.is_some() {
            crate::overlay::screens_changed();
        }
    }
    fn hear(&mut self, message: Message, handle: &QueueHandle<Self>) {
        match message {
            Message::Scene(scene) => {
                let mut scene = *scene;
                if let Some(old) = self.scene.take() {
                    // What was heard since is newer.
                    scene.snapshot = old.snapshot.or(scene.snapshot);
                    (scene.voice, scene.away) = (old.voice, old.away);
                } else {
                    self.presses.apply(scene.input.clone(), Instant::now());
                }
                self.layout = layout_keys(&scene.keyboard.keys);
                self.scene = Some(scene);
                self.arrange(handle);
            }
            Message::Snapshot(snapshot) => {
                if let Some(scene) = &mut self.scene {
                    scene.snapshot = Some(*snapshot);
                }
                self.stale(|what| what == What::Statistics);
            }
            Message::Away(away) => {
                if let Some(scene) = &mut self.scene {
                    scene.away = away;
                }
                self.stale(|_| true);
            }
            Message::Preview(settings) => {
                self.layout = layout_keys(&settings.keys);
                if let Some(scene) = &mut self.scene {
                    let enabled = scene.keyboard.enabled;
                    scene.keyboard = *settings;
                    scene.keyboard.enabled = enabled;
                }
                self.arrange(handle);
            }
            Message::Input(input) => {
                self.presses.apply(input, Instant::now());
                self.stale(|what| what != What::Statistics);
            }
            Message::Voice(state) => {
                if let Some(scene) = &mut self.scene {
                    scene.voice = state;
                }
                self.stale(|what| what != What::Statistics);
            }
        }
    }

    fn stale(&mut self, of: impl Fn(What) -> bool) {
        for pane in self.panes.iter_mut().filter(|pane| of(pane.what)) {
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
        let mut wanted: Vec<(What, Spot)> = Vec::new();
        for scene in &self.scene {
            for spot in &scene.spots {
                if spot.statistics && !scene.statistics.metrics.is_empty() {
                    wanted.push((What::Statistics, spot.clone()));
                }
                if spot.keys {
                    let all = parts(&scene.keyboard).into_iter();
                    wanted.extend(all.map(|(part, ..)| (What::Keys(part), spot.clone())));
                }
            }
        }
        self.panes.retain(|pane| {
            wanted
                .iter()
                .any(|(what, spot)| *what == pane.what && spot.key == pane.spot.key)
        });
        for (what, spot) in wanted {
            if let Some(pane) = self
                .panes
                .iter_mut()
                .find(|pane| pane.what == what && pane.spot.key == spot.key)
            {
                pane.spot = spot;
                pane.board = None;
                pane.said.clear();
                pane.stale = true;
                continue;
            }
            let surface = self.compositor.create_surface(handle);
            let layer = self.shell.create_layer_surface(
                handle,
                surface,
                Layer::Overlay,
                Some(match what {
                    What::Statistics => "glassisle-statistics",
                    What::Keys(_) => "glassisle-keys",
                }),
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
                what,
                spot,
                board: None,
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
        let now = Instant::now();
        let moved = self.next.is_some();
        self.next = self.presses.settle(now);
        if moved {
            self.stale(|what| what != What::Statistics);
        }
        let Some(scene) = &self.scene else { return };
        // The clock is another program: not asked for every key.
        let asked = self
            .panes
            .iter()
            .any(|pane| pane.what == What::Statistics && pane.ready && pane.stale);
        let said = if asked {
            lines(&scene.statistics.metrics, scene.snapshot.as_ref(), &clock())
        } else {
            Vec::new()
        };
        for pane in self
            .panes
            .iter_mut()
            .filter(|pane| pane.ready && pane.stale)
        {
            pane.stale = false;
            let hides = match pane.what {
                What::Statistics => scene.statistics.hide_idle,
                What::Keys(_) => scene.keyboard.hide_idle,
            };
            let rests = hides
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
            if pane.what == What::Statistics && said == pane.said && pane.visible {
                continue;
            }
            // Drawn larger by whole steps, and the desktop makes it fit.
            let steps = pane.spot.scale.ceil().max(1.0) as i32;
            let place = match pane.what {
                What::Statistics => {
                    pane.margin = 10 * steps;
                    let picture = self.pen.statistics(&said, scene, steps as f32, pane.margin);
                    pane.said.clone_from(&said);
                    pane.picture = Some(picture);
                    (scene.statistics.x, scene.statistics.y)
                }
                What::Keys(part) => {
                    let settings = &scene.keyboard;
                    if pane.board.is_none() {
                        let drawn = f64::from(steps);
                        let more = drawn / pane.spot.scale.max(0.1);
                        let [_, _, w, h] = pane.spot.work.map(|side| f64::from(side) * more);
                        let places = arranged(settings, &self.layout, (w, h), drawn, part);
                        if places.keys_at.is_none() && places.mouse_at.is_none() {
                            // Nothing is chosen: one clear dot.
                            pane.margin = 0;
                            pane.picture = Some(Picture {
                                width: 1,
                                height: 1,
                                px: vec![0; 4],
                            });
                        } else {
                            // Whole steps, so that both sides are the same.
                            let edge = (0.45 * places.key.max(places.mouse)).max(9.0 * drawn);
                            pane.margin = (edge / drawn).ceil() as i32 * steps;
                            pane.board = Some(Board::new(
                                &mut self.pen,
                                settings,
                                &scene.letters,
                                &self.layout,
                                &places,
                                steps as f32,
                                palette_of(scene),
                                scene.look.motion == "full",
                                pane.margin,
                            ));
                        }
                    }
                    if let Some(board) = &pane.board {
                        let voice = if settings.voice_dot { scene.voice } else { 0 };
                        let lit = |id| self.presses.lit(id, now);
                        pane.picture = Some(board.press(&mut self.pen, lit, voice));
                    }
                    let all = parts(settings);
                    let own = all.iter().find(|(own, ..)| *own == part);
                    own.map_or((0, 0), |(_, x, y)| (*x, *y))
                }
            };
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
            // The keys keep off the panels, as on Windows.
            let ([left, top, ..], [x, y, within_w, within_h]) = (
                pane.spot.all,
                if pane.what == What::Statistics {
                    pane.spot.all
                } else {
                    pane.spot.work
                },
            );
            let start = |from: i32, length: i32, size: i32, percent: u8| {
                start_at(room(from), room(length), size - around, percent) - around / 2
            };
            let surface = pane.layer.wl_surface();
            surface.set_buffer_scale(steps);
            surface.damage_buffer(0, 0, w, h);
            if shown.attach_to(surface).is_err() {
                continue;
            }
            pane.layer.set_size(wide as u32, high as u32);
            pane.layer.set_margin(
                start(y - top, within_h, high, place.1),
                0,
                0,
                start(x - left, within_w, wide, place.0),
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
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.screens_changed();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.screens_changed();
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.screens_changed();
    }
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
    fn letters_come_from_the_usual_font() {
        let mut pen = Pen::new();
        for bold in [false, true] {
            let buffer = pen.text("CPU UTIL", bold, 14.0);
            let used: Vec<_> = buffer
                .layout_runs()
                .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.font_id))
                .collect();
            let db = pen.fonts.db();
            let usual = db.family_name(&Family::SansSerif).to_owned();
            // A PC for tests may have no fonts at all.
            if db.faces().any(|face| face.families[0].0 == usual) {
                assert!(used.iter().all(|id| {
                    db.face(*id)
                        .is_some_and(|face| face.families.iter().any(|f| f.0 == usual))
                }));
            }
        }
    }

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
