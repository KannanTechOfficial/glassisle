//! The window everything is in: a surface of the layer shell of Wayland along the lower edge of the screen, which KWin puts above
//! windows and beside panels. It is as high as what is open needs.
use crate::app::{App, Msg, Post};
use crate::windows::Windows;
use sctk::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{channel, EventLoop};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use sctk::reexports::client::{Connection, QueueHandle};
use sctk::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use sctk::seat::pointer::cursor_shape::CursorShapeManager;
use sctk::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT, BTN_RIGHT};
use sctk::seat::{Capability, SeatHandler, SeatState};
use sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use sctk::shell::WaylandSurface;
use sctk::shm::slot::SlotPool;
use sctk::shm::{Shm, ShmHandler};
use sctk::{delegate_registry, registry_handlers};
use smithay_client_toolkit as sctk;
use smooth_core::rect;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Bar {
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    shm: Shm,
    cursors: Option<CursorShapeManager>,
    cursor: Option<WpCursorShapeDeviceV1>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pool: SlotPool,
    layer: LayerSurface,
    pub app: App,
    pub windows: Windows,
    /// The height that was asked for last.
    asked: f32,
    /// Whether it has the keyboard, or may get it.
    keys: KeyboardInteractivity,
    focused: bool,
    lost: bool,
    serial: u32,
    /// The compositor will say when it wants the next picture.
    waiting: bool,
    ready: bool,
    pace: Pace,
}

/// How fast pictures came while something moved.
#[derive(Default)]
struct Pace {
    last: Option<Instant>,
    apart: Vec<f32>,
    work: Vec<f32>,
    /// Of those that took long: painting, handing over, and the number of the picture.
    slow: Vec<(f32, f32, usize)>,
}
impl Pace {
    fn say(&mut self) {
        for (paint, rest, n) in &self.slow {
            println!("picture {n}: painted in {paint:.1} ms, handed over in {rest:.1} ms");
        }
        for (name, v) in [("from picture to picture", &mut self.apart), ("painting one", &mut self.work)] {
            v.sort_by(f32::total_cmp);
            if let Some(most) = v.last() {
                println!("{name}: {} times, half within {:.2} ms, 95 % within {:.2} ms, longest {most:.2} ms", v.len(), v[v.len() / 2], v[v.len() * 95 / 100]);
            }
        }
    }
}

/// `demo`: opens and closes the home panel by itself. `seconds`: ends after that long.
pub struct Options {
    pub demo: bool,
    pub open: Option<crate::state::What>,
    pub seconds: Option<u64>,
    pub trial: bool,
    /// Instead of the panels of Plasma.
    pub in_place: bool,
    /// Click this app again and again, and say what its windows do.
    pub click: Option<String>,
    /// The weather for this town.
    pub town: Option<String>,
}

pub fn run(o: Options) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland here: {e}"))?;
    let (globals, queue) = registry_queue_init::<Bar>(&conn).map_err(|e| text(&e))?;
    let qh = queue.handle();
    let mut events: EventLoop<Bar> = EventLoop::try_new().map_err(|e| text(&e))?;
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| text(&e))?;
    let shell = LayerShell::bind(&globals, &qh).map_err(|_| "this desktop has no layer shell")?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| text(&e))?;
    let (send, get) = channel::channel::<Msg>();
    let send = Mutex::new(send);
    let post: Post = Arc::new(move |m| {
        if let Ok(s) = send.lock() {
            let _ = s.send(m);
        }
    });
    let mut app = App::new(post, o.trial, o.in_place).map_err(|e| text(&e))?;
    if let Some(name) = &o.town {
        match app.town(name) {
            Some(t) => println!("weather for {}, {}", t.name, t.region),
            None => return Err(format!("no town called {name} was found")),
        }
    }
    let layer = shell.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Top, Some("glassisle"), None);
    layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, app.rest() as u32);
    if o.in_place && app.st.cfg.bar.reserve_space {
        // Maximised windows end above it.
        layer.set_exclusive_zone(crate::layout::STRIP as i32);
    }
    layer.commit();
    let pool = SlotPool::new(1920 * 100 * 8, &shm).map_err(|e| text(&e))?;
    let mut bar = Bar {
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        cursors: CursorShapeManager::bind(&globals, &qh).ok(),
        cursor: None,
        pointer: None,
        keyboard: None,
        asked: app.rest(),
        app,
        windows: Windows::new(&globals, &qh),
        keys: KeyboardInteractivity::None,
        focused: false,
        lost: false,
        serial: 0,
        waiting: false,
        ready: false,
        pace: Pace::default(),
        compositor,
        shm,
        pool,
        layer,
    };
    if !bar.windows.told() {
        eprintln!("KWin does not say which windows are open. Run this once: smooth-linux --install");
    }
    let timers = events.handle();
    WaylandSource::new(conn, queue).insert(timers.clone()).map_err(|e| text(&e))?;
    let h = qh.clone();
    let heard = move |e, _: &mut (), b: &mut Bar| {
        if let channel::Event::Msg(m) = e {
            b.app.hear(m, Instant::now());
            b.wants(&h);
        }
    };
    timers.insert_source(get, heard).map_err(|e| text(&e))?;
    let h = qh.clone();
    let tick = move |_, _: &mut (), b: &mut Bar| {
        b.app.tick(Instant::now());
        b.wants(&h);
        // A little after each full second, so that the clock is right.
        let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_millis());
        let second = Duration::from_millis(u64::from(1015 - into.min(980)));
        TimeoutAction::ToDuration(b.app.next(Instant::now()).map_or(second, |n| n.min(second)))
    };
    timers.insert_source(Timer::from_duration(Duration::from_millis(300)), tick).map_err(|e| text(&e))?;
    if o.demo || o.open.is_some() {
        let (h, what, demo) = (qh.clone(), o.open.unwrap_or(crate::state::What::Home), o.demo);
        let turn = move |_, _: &mut (), b: &mut Bar| {
            let to = (!b.app.is_open()).then(|| what.clone());
            b.app.show(to, rect(b.app.screen.0 / 2.0 - 50.0, b.app.screen.1 - 50.0, 100.0, 40.0), Instant::now());
            b.wants(&h);
            if demo {
                TimeoutAction::ToDuration(Duration::from_millis(1200))
            } else {
                TimeoutAction::Drop
            }
        };
        timers.insert_source(Timer::from_duration(Duration::from_millis(900)), turn).map_err(|e| text(&e))?;
    }
    if let Some(id) = o.click {
        let (h, mut n) = (qh.clone(), 0);
        let step = move |_, _: &mut (), b: &mut Bar| {
            println!("{}", b.app.windows_of(&id));
            n += 1;
            if n < 5 {
                b.app.click(&id);
                b.wants(&h);
            }
            TimeoutAction::ToDuration(Duration::from_millis(900))
        };
        timers.insert_source(Timer::from_duration(Duration::from_millis(1500)), step).map_err(|e| text(&e))?;
    }
    // Once the bar itself is there.
    let warm = |_, _: &mut (), b: &mut Bar| {
        b.app.warm();
        TimeoutAction::Drop
    };
    timers.insert_source(Timer::from_duration(Duration::from_millis(500)), warm).map_err(|e| text(&e))?;
    if let Some(n) = o.seconds {
        let end = |_, _: &mut (), b: &mut Bar| {
            b.app.quit = true;
            TimeoutAction::Drop
        };
        timers.insert_source(Timer::from_duration(Duration::from_secs(n)), end).map_err(|e| text(&e))?;
    }
    while !bar.app.quit {
        events.dispatch(None, &mut bar).map_err(|e| text(&e))?;
    }
    if bar.lost {
        return Err("the screen is gone".into());
    }
    if o.in_place {
        // Somebody has ended it, and is not to be left without any bar.
        crate::kde::leave();
    }
    if o.demo {
        bar.pace.say();
    }
    Ok(())
}

impl Bar {
    /// Something has changed.
    pub fn wants(&mut self, qh: &QueueHandle<Self>) {
        for o in std::mem::take(&mut self.app.orders) {
            self.windows.order(o);
        }
        if !self.ready {
            return;
        }
        // What somebody types into takes the keyboard. Once it has it, whoever clicks elsewhere gets it, and then what is open
        // closes.
        let keys = match (self.app.is_open(), self.app.types() && !self.focused) {
            (false, _) => KeyboardInteractivity::None,
            (true, true) => KeyboardInteractivity::Exclusive,
            (true, false) => KeyboardInteractivity::OnDemand,
        };
        if keys != self.keys {
            self.keys = keys;
            self.layer.set_keyboard_interactivity(keys);
            self.layer.commit();
        }
        // First the window grows, then what is in it. It gets smaller again when all has come to rest.
        let now = Instant::now();
        let needs = self.app.needs(now);
        if needs > self.asked || needs < self.asked && !self.app.moves(now) {
            self.asked = needs;
            self.layer.set_size(0, needs as u32);
            self.layer.commit();
            return;
        }
        if !self.waiting {
            self.draw(qh);
        }
    }
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let t = Instant::now();
        let k = self.app.scale;
        let surface = self.layer.wl_surface().clone();
        // The order of colours that is painted in, if the compositor knows it. Every one knows the other.
        let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let px = self.app.paint(t);
        let (w, h) = (px.width() as i32, px.height() as i32);
        let painted = t.elapsed().as_secs_f32() * 1000.0;
        let Ok((buffer, canvas)) = self.pool.create_buffer(w, h, w * 4, if own { wl_shm::Format::Abgr8888 } else { wl_shm::Format::Argb8888 }) else { return };
        if own {
            canvas[..px.data().len()].copy_from_slice(px.data());
        } else {
            for (to, from) in canvas.as_chunks_mut::<4>().0.iter_mut().zip(px.data().as_chunks::<4>().0) {
                *to = [from[2], from[1], from[0], from[3]];
            }
        }
        // Only the glass takes clicks; what is around it belongs to the windows below.
        if let Ok(r) = Region::new(&self.compositor) {
            self.app.glass(t).iter().for_each(|g| r.add(g.x as i32, g.y as i32, g.w.ceil() as i32, g.h.ceil() as i32));
            surface.set_input_region(Some(r.wl_region()));
        }
        let moves = self.app.moves(t);
        surface.set_buffer_scale(k as i32);
        let (x, y, dw, dh) = self.app.changed;
        surface.damage_buffer(x, y, dw, dh);
        // One more at the end: the window may get smaller then.
        if moves || self.asked > self.app.needs(t) {
            surface.frame(qh, FrameCallbackData(surface.clone()));
            self.waiting = true;
        }
        if buffer.attach_to(&surface).is_err() {
            return;
        }
        self.layer.commit();
        if moves {
            let all = t.elapsed().as_secs_f32() * 1000.0;
            self.pace.work.push(all);
            if all > 8.0 {
                self.pace.slow.push((painted, all - painted, self.pace.work.len()));
            }
            if let Some(last) = self.pace.last {
                self.pace.apart.push((t - last).as_secs_f32() * 1000.0);
            }
        }
        self.pace.last = moves.then_some(t);
    }
}

impl CompositorHandler for Bar {
    fn scale_factor_changed(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, k: i32) {
        self.app.set_screen(self.app.screen, k.max(1) as f32);
        self.wants(qh);
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.waiting = false;
        self.wants(qh);
    }
    fn surface_enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, output: &wl_output::WlOutput) {
        if let Some((w, h)) = self.outputs.info(output).and_then(|i| i.logical_size) {
            self.app.set_screen((w as f32, h as f32), self.app.scale);
            self.wants(qh);
        }
    }
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl LayerShellHandler for Bar {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // Its screen is gone. It is started again, and then there is one.
        (self.app.quit, self.lost) = (true, true);
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        let (w, h) = c.new_size;
        self.app.height = if h > 0 { h as f32 } else { self.asked };
        if !self.ready {
            // Of the size there is no more to know than that until the screen is known.
            let size = self.outputs.outputs().find_map(|o| self.outputs.info(&o)?.logical_size).map_or((w as f32, 1080.0), |s| (s.0 as f32, s.1 as f32));
            self.app.set_screen(size, self.app.scale);
        }
        self.ready = true;
        self.waiting = false;
        self.draw(qh);
    }
}
impl PointerHandler for Bar {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        let mut new = false;
        for e in events.iter().filter(|e| &e.surface == self.layer.wl_surface()) {
            let at = Some((e.position.0 as f32, e.position.1 as f32));
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.serial = serial;
                    new |= self.app.moved(at);
                }
                PointerEventKind::Leave { .. } => new |= self.app.moved(None),
                PointerEventKind::Motion { .. } => new |= self.app.moved(at),
                PointerEventKind::Press { button, .. } if button == BTN_LEFT || button == BTN_RIGHT => {
                    self.app.pressed(button == BTN_RIGHT, Instant::now());
                    new = true;
                }
                PointerEventKind::Axis { vertical, .. } => {
                    // Wheels say how many steps, touchpads only how far.
                    let steps = if vertical.value120 != 0 { vertical.value120 as f32 / 120.0 } else { vertical.absolute as f32 / 30.0 };
                    self.app.wheel(steps, Instant::now());
                    new = true;
                }
                PointerEventKind::Release { .. } => self.app.released(),
                _ => continue,
            }
            if let Some(c) = &self.cursor {
                c.set_shape(self.serial, if self.app.hand() { Shape::Pointer } else { Shape::Default });
            }
        }
        if new {
            self.wants(qh);
        }
    }
}
impl KeyboardHandler for Bar {
    fn enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.focused = true;
        self.wants(qh);
    }
    fn leave(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        self.focused = false;
        if self.app.is_open() {
            self.app.show(None, rect(0.0, 0.0, 0.0, 0.0), Instant::now());
            self.wants(qh);
        }
    }
    fn press_key(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) {
        self.app.key(e.keysym.name().unwrap_or_default().trim_start_matches("XK_"), e.utf8.as_deref(), Instant::now());
        self.wants(qh);
    }
    fn repeat_key(&mut self, c: &Connection, qh: &QueueHandle<Self>, k: &wl_keyboard::WlKeyboard, serial: u32, e: KeyEvent) {
        self.press_key(c, qh, k, serial, e);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: RawModifiers, _: u32) {}
}
impl SeatHandler for Bar {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seats.get_pointer(qh, &seat).ok();
            self.cursor = self.cursors.as_ref().zip(self.pointer.as_ref()).map(|(m, p)| m.get_shape_device(p, qh));
        }
        if c == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seats.get_keyboard(qh, &seat, None).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Keyboard {
            if let Some(k) = self.keyboard.take() {
                k.release();
            }
        }
        if c == Capability::Pointer {
            if let Some(c) = self.cursor.take() {
                c.destroy();
            }
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}
impl OutputHandler for Bar {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}
impl ShmHandler for Bar {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
impl ProvidesRegistryState for Bar {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}
delegate_registry!(Bar);
sctk::delegate_dispatch2!(Bar);
