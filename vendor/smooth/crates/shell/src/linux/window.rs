//! The window everything is in: a surface of the layer shell of Wayland along the lower edge of the screen, which KWin puts above
//! windows and beside panels. It is as high as what is open needs.
use crate::app::{App, Msg, Part, Post};
use crate::windows::{Order, Windows};
use sctk::background_effect::{BackgroundEffectHandler, BackgroundEffectState};
use sctk::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{channel, EventLoop, LoopHandle};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch};
use sctk::reexports::client::{Connection, Dispatch, QueueHandle};
use sctk::reexports::protocols::ext::background_effect::v1::client::{ext_background_effect_manager_v1::Capability as Effect, ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1};
use sctk::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{self, ExtIdleNotificationV1};
use sctk::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use sctk::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use sctk::reexports::protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3;
use sctk::reexports::protocols::wp::text_input::zv3::client::zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3};
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use sctk::seat::pointer::cursor_shape::CursorShapeManager;
use sctk::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
use sctk::seat::touch::TouchHandler;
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

/// The window of the island at the top.
struct Top {
    layer: LayerSurface,
    /// Left, top, width and height, in units of the screen.
    at: (i32, i32, i32, i32),
    waiting: bool,
    ready: bool,
    /// In front of what fills the screen.
    over: bool,
}

/// The window of the cards on the wallpaper.
struct Desk {
    layer: LayerSurface,
    keys: KeyboardInteractivity,
    focused: bool,
    waiting: bool,
    ready: bool,
    /// All behind it is blurred, and it lies over the windows.
    veil: bool,
    blur: Option<ExtBackgroundEffectSurfaceV1>,
}

/// What maximised windows leave free, in units of the desktop.
fn zone(app: &App) -> i32 {
    match app.in_place {
        // Over all of the screen, whatever is kept free at its edges.
        true if crate::layout::split(&app.st) => -1,
        true if app.reserves() => (crate::layout::strip(&app.st) * app.factor()).round() as i32,
        _ => 0,
    }
}
/// The same at the upper and at the lower edge while something is at both.
fn zones(app: &App) -> [i32; 2] {
    if zone(app) != -1 || !app.st.cfg.bar.reserve_space {
        return [0; 2];
    }
    // What goes away by itself leaves its place to the windows.
    if !app.reserves() {
        return [0; 2];
    }
    [crate::layout::HEAD_STRIP, crate::layout::strip(&app.st)].map(|v| (v * app.factor()).round() as i32)
}
/// A line at an edge that nobody sees and that takes no clicks. A window can only keep one edge free.
struct Keep {
    layer: LayerSurface,
    zone: i32,
}
/// From units of the interface to those of the desktop, without a gap between two that touch.
fn outward((x, y, w, h): (i32, i32, i32, i32), f: f32) -> (i32, i32, i32, i32) {
    let at = |v: i32| (v as f32 * f).round() as i32;
    (at(x), at(y), at(x + w) - at(x), at(y + h) - at(y))
}
/// The window of the switchers with a depth: over everything, as large as the screen.
struct Stage {
    layer: LayerSurface,
    waiting: bool,
    ready: bool,
    /// It takes clicks.
    open: bool,
}

pub struct Bar {
    shell: LayerShell,
    stage: Option<Stage>,
    top: Option<Top>,
    desk: Option<Desk>,
    /// Says when nobody uses the computer, after so many seconds.
    idler: Option<ExtIdleNotifierV1>,
    idle: Option<(u32, ExtIdleNotificationV1)>,

    pub timers: LoopHandle<'static, Bar>,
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
    /// The pictures the bar was last shown with, to be used again, and where there is something in each.
    sheets: Vec<(sctk::shm::slot::Buffer, Vec<Part>)>,
    effects: BackgroundEffectState,
    /// What is blurred behind the bar, and whether anything is at the moment.
    blur: Option<ExtBackgroundEffectSurfaceV1>,
    blurs: bool,
    pub layer: LayerSurface,
    pub app: App,
    pub windows: Windows,
    /// The height that was asked for last, in units of the desktop.
    asked: f32,
    above: bool,
    /// Input methods, for Tamil, Chinese and many more.
    texts: Option<ZwpTextInputManagerV3>,
    ime: Option<Ime>,
    /// It lies over a game that fills the screen.
    over: bool,
    /// Whether it has the keyboard, or may get it.
    keys: KeyboardInteractivity,
    focused: bool,
    lost: bool,
    serial: u32,
    /// The compositor will say when it wants the next picture.
    waiting: bool,
    /// Since when, and whether there is something new to show by then.
    since: Instant,
    missed: bool,
    ready: bool,
    pace: Pace,
    /// The screen it is on, its name, and that of the main one.
    on: Option<wl_output::WlOutput>,
    own: String,
    main: String,
    /// The bars of the other screens, and when each was started.
    guests: std::collections::HashMap<String, (std::process::Child, Instant)>,
    pub drop: crate::carry::Carry,
    reader: accesskit_unix::Adapter,
    touch: Option<wl_touch::WlTouch>,
    finger: Option<Finger>,
    /// One on the island, the cards or the switcher.
    other: Option<(i32, wl_surface::WlSurface)>,
    /// The next moment the program looks round by itself, besides once a second.
    wake: Option<Instant>,
    /// So much of the screen is kept free of windows.
    reserved: i32,
    keeps: [Option<Keep>; 2],
}

/// A finger on the screen: where it began, where it is, and when it came.
struct Finger {
    id: i32,
    from: (f32, f32),
    at: (f32, f32),
    since: Instant,
    /// It moves a list, and is no click any more.
    scrolls: bool,
    done: bool,
}

/// How fast pictures came while something moved.
#[derive(Default)]
struct Pace {
    last: Option<Instant>,
    apart: Vec<f32>,
    work: Vec<f32>,
    /// Of those that took long: painting, handing over, and the number of the picture.
    slow: Vec<(f32, f32, usize)>,
    /// How long the pictures of the switcher took is asked for, too.
    say_all: bool,
    /// Whether anybody will ask.
    kept: bool,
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
    /// Only on the screen with this name, besides the bar on the second.
    pub screen: Option<(String, String)>,
    /// Click this app again and again, and say what its windows do.
    pub click: Option<String>,
    /// The weather for this town.
    pub town: Option<String>,
}

pub fn run(o: Options) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland here: {e}"))?;
    let (globals, mut queue) = registry_queue_init::<Bar>(&conn).map_err(|e| text(&e))?;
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
    let mut app = App::new(post, o.trial, o.in_place, o.screen.is_some()).map_err(|e| text(&e))?;
    if let Some(name) = &o.town {
        match app.town(name) {
            Some(t) => println!("weather for {}, {}", t.name, t.region),
            None => return Err(format!("no town called {name} was found")),
        }
    }
    let layer = shell.create_layer_surface(&qh, compositor.create_surface(&qh), Layer::Top, Some("glassisle"), None);
    layer.set_anchor(edge(app.above()));
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, (app.rest() * app.factor()).ceil() as u32);
    let reserved = zone(&app);
    if reserved != 0 {
        // Maximised windows end above it.
        layer.set_exclusive_zone(reserved);
    }
    let pool = SlotPool::new(1920 * 100 * 8, &shm).map_err(|e| text(&e))?;
    let effects = BackgroundEffectState::new(&globals, &qh);
    let blur = effects.get_background_effect(layer.wl_surface(), &qh).ok();
    let reader = crate::reader::start(&app.post);
    let mut bar = Bar {
        effects,
        blur,
        blurs: false,
        timers: events.handle(),
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        cursors: CursorShapeManager::bind(&globals, &qh).ok(),
        cursor: None,
        pointer: None,
        keyboard: None,
        asked: (app.rest() * app.factor()).ceil(),
        above: app.above(),
        texts: globals.bind::<ZwpTextInputManagerV3, _, _>(&qh, 1..=1, ()).ok(),
        ime: None,
        over: false,
        app,
        windows: Windows::new(&globals, &qh),
        keys: KeyboardInteractivity::None,
        focused: false,
        lost: false,
        serial: 0,
        waiting: false,
        since: Instant::now(),
        missed: false,
        ready: false,
        on: None,
        own: o.screen.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
        main: o.screen.as_ref().map(|s| s.1.clone()).unwrap_or_default(),
        guests: Default::default(),
        pace: Pace { say_all: o.demo, kept: o.demo || std::env::var_os("GLASSISLE_PACE").is_some(), ..Default::default() },
        drop: crate::carry::Carry::new(&globals, &qh),
        reader,
        touch: None,
        finger: None,
        other: None,
        wake: None,
        reserved,
        keeps: [None, None],
        compositor,
        shm,
        pool,
        sheets: vec![],
        layer,
        shell,
        top: None,
        desk: None,
        stage: None,
        idler: None,
        idle: None,
    };
    if !bar.windows.told() {
        eprintln!("KWin does not say which windows are open. Run this once: smooth-linux --install");
    }
    // Until now nobody knows the screens. With one there is nothing to choose.
    queue.roundtrip(&mut bar).map_err(|e| text(&e))?;
    bar.choose();
    if let Some(to) = bar.on.clone() {
        let layer = bar.shell.create_layer_surface(&qh, bar.compositor.create_surface(&qh), Layer::Top, Some("glassisle"), Some(&to));
        layer.set_anchor(edge(bar.above));
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, bar.asked as u32);
        if bar.reserved != 0 {
            layer.set_exclusive_zone(bar.reserved);
        }
        bar.blur = bar.effects.get_background_effect(layer.wl_surface(), &qh).ok();
        bar.layer = layer;
    } else if o.screen.is_some() {
        return Err("that screen is not there".into());
    }
    bar.layer.commit();
    if let Ok(n) = globals.bind::<ExtIdleNotifierV1, _, _>(&qh, 1..=1, ()) {
        if let Some(seat) = bar.seats.seats().next() {
            n.get_idle_notification(180_000, &seat, &qh, false);
        }
        bar.idler = Some(n);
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
        b.others();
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
    bar.app.save_stash();
    bar.app.count_time(None);
    bar.app.save_day();
    if bar.lost {
        return Err("the screen is gone".into());
    }
    let guest = bar.app.guest;
    for (_, (mut c, _)) in bar.guests.drain() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if o.in_place && !o.trial && !guest && !bar.app.followed {
        // Somebody has ended it, and is not to be left without any bar.
        crate::kde::leave();
    }
    if !o.trial && !guest && !bar.app.followed {
        // What it has changed on the desktop and the lock screen goes with it.
        crate::lockcards::restore();
        crate::kde::icons(false);
    }
    if o.demo || std::env::var_os("GLASSISLE_PACE").is_some() {
        bar.pace.say();
    }
    Ok(())
}

/// More than one screen.
impl Bar {
    /// Their names and what to call them, the main one first and then from left to right.
    fn screens(&self) -> Vec<(String, String, wl_output::WlOutput)> {
        let mut all: Vec<_> = self.outputs.outputs().filter_map(|o| Some((self.outputs.info(&o)?, o))).filter(|(i, _)| i.logical_size.is_some()).collect();
        all.sort_by_key(|(i, _)| (i.name.as_ref() != Some(&self.main), i.logical_position));
        let called = |i: &sctk::output::OutputInfo, name: &str| {
            if ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p)) || i.model.is_empty() {
                name.to_string()
            } else {
                format!("{} ({name})", i.model)
            }
        };
        all.into_iter()
            .filter_map(|(i, o)| {
                let n = i.name.clone()?;
                let c = called(&i, &n);
                Some((n, c, o))
            })
            .collect()
    }
    /// The screens that are to have a bar.
    fn wanted(&self) -> Vec<String> {
        let here: Vec<String> = self.screens().into_iter().map(|s| s.0).collect();
        let off = self.app.st.cfg.bar.off_here(&here);
        let on: Vec<String> = here.iter().filter(|k| !off.contains(k)).cloned().collect();
        if on.is_empty() {
            here.into_iter().take(1).collect()
        } else {
            on
        }
    }
    /// Which screen is its own, before there is a window.
    fn choose(&mut self) {
        if self.own.is_empty() {
            if self.screens().len() < 2 {
                return;
            }
            self.main = smooth_platform::displays::first().unwrap_or_default();
            self.own = self.wanted().into_iter().next().unwrap_or_default();
        }
        self.on = self.screens().into_iter().find(|s| s.0 == self.own).map(|s| s.2);
        if let Some(n) = (self.screens().len() > 1).then(|| smooth_platform::displays::number(&self.own)).flatten() {
            smooth_platform::wallpaper::SCREEN.store(n, std::sync::atomic::Ordering::Relaxed);
        }
        self.placed();
    }
    /// The screens are others, or elsewhere.
    fn placed(&mut self) {
        let all = self.screens();
        if let Some(n) = self.on.as_ref().and_then(|o| self.outputs.info(o)?.name) {
            self.own = n;
        }
        self.app.own.clone_from(&self.own);
        if self.main.is_empty() {
            self.main = self.own.clone();
        }
        self.app.model = self.on.as_ref().and_then(|o| self.outputs.info(o)).map(|i| i.model).unwrap_or_default();
        self.app.cabled = !self.own.is_empty() && !["eDP", "LVDS", "DSI"].iter().any(|k| self.own.starts_with(k));
        let at = self.on.as_ref().and_then(|o| {
            let i = self.outputs.info(o)?;
            Some((i.logical_position?, i.logical_size?))
        });
        self.windows.screen = match at {
            Some(((x, y), (w, h))) if all.len() > 1 => rect(x as f32, y as f32, w as f32, h as f32),
            _ => rect(0.0, 0.0, 0.0, 0.0),
        };
        self.app.st.connected = all.into_iter().map(|s| (s.0, s.1)).collect();
        // The apps of all screens may be on the main one only.
        self.app.st.main = if self.own == self.main { 0 } else { -1 };
        self.app.twins = self.app.guest || self.app.st.connected.len() > 1;
        let (list, active, attention) = self.windows.list();
        self.app.windows(list, active, attention, Instant::now());
        self.app.placed(self.windows.places(), Instant::now());
    }
    /// Every other screen that is to have a bar gets one, and no other. Each is a program of its own that ends with this one.
    fn others(&mut self) {
        if self.app.guest || !self.ready || self.guests.is_empty() && self.app.st.connected.len() < 2 || !self.app.in_place {
            return;
        }
        let all = self.wanted();
        if !all.contains(&self.own) && !all.is_empty() {
            // Its own is not to have one any more. It is started again, on another.
            (self.app.quit, self.lost) = (true, true);
            return;
        }
        let own = self.own.clone();
        self.guests.retain(|n, (c, since)| {
            let there = all.contains(n) && *n != own;
            if !there {
                let _ = c.kill();
                let _ = c.wait();
                return false;
            }
            // One that ended by itself is not started again at once.
            matches!(c.try_wait(), Ok(None)) || since.elapsed() < Duration::from_secs(10)
        });
        let Ok(program) = std::env::current_exe() else { return };
        for n in all.into_iter().filter(|n| *n != own) {
            if self.guests.contains_key(&n) {
                continue;
            }
            let mut c = std::process::Command::new(&program);
            c.args(["--in-place", "--screen", &n, &self.main]).stdin(std::process::Stdio::null());
            smooth_platform::util::tied(&mut c);
            if let Ok(c) = c.spawn() {
                self.guests.insert(n, (c, Instant::now()));
            }
        }
    }
}

/// Where the bar is held.
fn edge(above: bool) -> Anchor {
    Anchor::LEFT | Anchor::RIGHT | if above { Anchor::TOP } else { Anchor::BOTTOM }
}
impl Bar {
    /// Something has changed.
    pub fn wants(&mut self, qh: &QueueHandle<Self>) {
        let orders = std::mem::take(&mut self.app.orders);
        let elsewhere = orders.iter().any(|o| matches!(o, Order::Activate(_) | Order::Desktop));
        for o in orders {
            if o == Order::Paste {
                // Not before the other window has the keyboard, and the key that chose it is up again.
                let later = |_, _: &mut (), b: &mut Bar| {
                    b.windows.paste();
                    TimeoutAction::Drop
                };
                let _ = self.timers.insert_source(Timer::from_duration(Duration::from_millis(220)), later);
            }
            if let Order::Take(id) = o {
                self.take(id, qh);
            }
            self.windows.order(o);
        }
        self.wake(qh);
        if !self.ready {
            return;
        }
        self.keep_free(qh);
        self.top_wants(qh);
        self.desk_wants(qh);
        self.stage_wants(qh);
        // What somebody types into takes the keyboard. Once it has it, whoever clicks elsewhere gets it, and then what is open
        // closes.
        let keys = match (self.app.is_open() && !self.app.near.soft || self.app.switches(), self.app.types() && !self.focused) {
            (false, _) => KeyboardInteractivity::None,
            (true, true) => KeyboardInteractivity::Exclusive,
            (true, false) => KeyboardInteractivity::OnDemand,
        };
        if keys != self.keys {
            self.keys = keys;
            if keys == KeyboardInteractivity::None && self.focused && !elsewhere {
                self.windows.back();
            }
            self.layer.set_keyboard_interactivity(keys);
            self.layer.commit();
        }
        if self.above != self.app.above() {
            self.above = self.app.above();
            self.layer.set_anchor(edge(self.above));
            self.layer.commit();
        }
        if self.over != self.app.over_game() {
            self.over = !self.over;
            self.layer.set_layer(if self.over { Layer::Overlay } else { Layer::Top });
            self.layer.commit();
        }
        self.writes();
        let reserved = zone(&self.app);
        if self.reserved != reserved {
            self.reserved = reserved;
            self.layer.set_exclusive_zone(reserved);
            self.layer.commit();
        }
        // First the window grows, then what is in it. It gets smaller again when all has come to rest.
        let now = Instant::now();
        let needs = self.tall();
        if needs > self.asked || needs < self.asked && !self.app.moves(now) {
            self.asked = needs;
            self.layer.set_size(0, needs as u32);
            self.layer.commit();
            return;
        }
        // One picture for each of the screen, however much the pointer does meanwhile. A bar that is not seen may never be asked for
        // one, and has to come back all the same.
        if self.waiting && self.since.elapsed() < Duration::from_millis(150) || !spare(&mut self.pool, &self.sheets) {
            self.missed = true;
            return;
        }
        if self.app.as_painted(now) {
            return;
        }
        self.draw(qh);
    }
    /// Tell the input method whether something is written, and where.
    fn writes(&mut self) {
        let field = self.app.st.field.filter(|f| *f != crate::state::Field::Desk && self.focused);
        let f = self.app.factor();
        let at = field.and_then(|_| self.app.caret()).map(|r| ((r.x * f) as i32, (r.y * f) as i32, (r.w * f).ceil() as i32, (r.h * f).ceil() as i32));
        let Some(i) = self.ime.as_mut().filter(|i| i.here) else { return };
        let is = field.map(|f| (f, at.unwrap_or_default()));
        if i.on == is {
            return;
        }
        let new = i.on.map(|o| o.0) != field;
        i.on = is;
        match is {
            None => i.to.disable(),
            Some((f, r)) => {
                if new {
                    i.to.enable();
                    // Passwords are not to be learnt.
                    let (hint, kind) = if f == crate::state::Field::WifiPassword {
                        (ContentHint::SensitiveData | ContentHint::HiddenText, ContentPurpose::Password)
                    } else {
                        (ContentHint::None, ContentPurpose::Normal)
                    };
                    i.to.set_content_type(hint, kind);
                }
                i.to.set_cursor_rectangle(r.0, r.1, r.2, r.3);
            }
        }
        i.to.commit();
    }
    /// Look round again when something is due before the next full second.
    fn wake(&mut self, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        let Some(at) = self.app.next(now).map(|n| now + n) else { return };
        if self.wake.is_some_and(|w| w <= at + Duration::from_millis(2)) {
            return;
        }
        self.wake = Some(at);
        let h = qh.clone();
        let look = move |_, _: &mut (), b: &mut Bar| {
            // An earlier one may have come in between.
            b.wake.take_if(|w| *w <= at);
            b.app.tick(Instant::now());
            b.wants(&h);
            TimeoutAction::Drop
        };
        let _ = self.timers.insert_source(Timer::from_deadline(at), look);
    }
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let t = Instant::now();
        let (k, f) = (self.app.dense, self.app.factor());
        let surface = self.layer.wl_surface().clone();
        let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        self.app.paint(t);
        let painted = t.elapsed().as_secs_f32() * 1000.0;
        let Some(n) = again(&mut self.pool, &mut self.sheets, self.app.px.get_mut(), &self.app.drawn, own) else { return };
        // Only the glass takes clicks; what is around it belongs to the windows below.
        if let Ok(r) = Region::new(&self.compositor) {
            self.app.glass(t).iter().for_each(|g| {
                let g = g.scale(f);
                r.add(g.x as i32, g.y as i32, g.w.ceil() as i32, g.h.ceil() as i32)
            });
            surface.set_input_region(Some(r.wl_region()));
        }
        if let Some(b) = &self.blur {
            let live = self.app.live();
            if live {
                if let Ok(r) = Region::new(&self.compositor) {
                    self.app.blurred(t).iter().map(|g| outward(*g, f)).for_each(|g| r.add(g.0, g.1, g.2, g.3));
                    b.set_blur_region(Some(r.wl_region()));
                }
            } else if self.blurs {
                b.set_blur_region(None);
            }
            self.blurs = live;
        }
        let moves = self.app.moves(t);
        if !moves {
            let app = &self.app;
            self.reader.update_if_active(|| crate::reader::tree(app));
        }
        surface.set_buffer_scale(k as i32);
        self.app.changed.iter().for_each(|&(x, y, w, h)| surface.damage_buffer(x, y, w, h));
        if !self.waiting {
            surface.frame(qh, FrameCallbackData(surface.clone()));
        }
        (self.waiting, self.since) = (true, t);
        // One more at the end: the window may get smaller then.
        self.missed = moves || self.asked > self.tall();
        if self.sheets[n].0.attach_to(&surface).is_err() {
            return;
        }
        self.layer.commit();
        // Also what only follows the pointer.
        if self.pace.kept {
            let all = t.elapsed().as_secs_f32() * 1000.0;
            self.pace.work.push(all);
            if all > 8.0 {
                self.pace.slow.push((painted, all - painted, self.pace.work.len()));
            }
            if let Some(last) = self.pace.last {
                self.pace.apart.push((t - last).as_secs_f32() * 1000.0);
            }
        }
        self.pace.last = self.pace.kept.then_some(t);
    }
}

/// Whether there is a picture to paint on. The compositor gives them back; more than these it cannot need at once.
fn spare(pool: &mut SlotPool, sheets: &[(sctk::shm::slot::Buffer, Vec<Part>)]) -> bool {
    sheets.len() < 4 || sheets.iter().any(|s| s.0.canvas(pool).is_some())
}
/// Hand over what was painted. `own`: the compositor knows the order of colours that is painted in; every one knows the other.
/// The picture in one that was shown before and is free again: only where there is something in either of the two is copied.
/// Returns which one it is.
fn again(pool: &mut SlotPool, sheets: &mut Vec<(sctk::shm::slot::Buffer, Vec<Part>)>, px: &smooth_compose::painter::Pixmap, drawn: &[Part], own: bool) -> Option<usize> {
    let (w, h) = (px.width() as i32, px.height() as i32);
    // Those of another size are not needed any more.
    sheets.retain(|(b, _)| b.height() == h && b.stride() == w * 4);
    let free = (0..sheets.len()).find(|&n| sheets[n].0.canvas(pool).is_some());
    let Some(n) = free else {
        sheets.push((picture(pool, px, own)?, drawn.to_vec()));
        return Some(sheets.len() - 1);
    };
    let (sheet, there) = &mut sheets[n];
    let canvas = sheet.canvas(pool)?;
    // What is where it was needs to be copied only once.
    for &(x, y, dw, dh) in there.iter().filter(|p| !drawn.contains(p)).chain(drawn) {
        for row in y..y + dh {
            let at = ((row * w + x) * 4) as usize..((row * w + x + dw) * 4) as usize;
            let (to, from) = (&mut canvas[at.clone()], &px.data()[at]);
            if own {
                to.copy_from_slice(from);
            } else {
                for (to, from) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) {
                    *to = [from[2], from[1], from[0], from[3]];
                }
            }
        }
    }
    *there = drawn.to_vec();
    Some(n)
}
fn picture(pool: &mut SlotPool, px: &smooth_compose::painter::Pixmap, own: bool) -> Option<sctk::shm::slot::Buffer> {
    let (w, h) = (px.width() as i32, px.height() as i32);
    let (buffer, canvas) = pool.create_buffer(w, h, w * 4, if own { wl_shm::Format::Abgr8888 } else { wl_shm::Format::Argb8888 }).ok()?;
    if own {
        canvas[..px.data().len()].copy_from_slice(px.data());
    } else {
        for (to, from) in canvas.as_chunks_mut::<4>().0.iter_mut().zip(px.data().as_chunks::<4>().0) {
            *to = [from[2], from[1], from[0], from[3]];
        }
    }
    Some(buffer)
}
/// The island at the top.
impl Bar {
    fn top_wants(&mut self, qh: &QueueHandle<Self>) {
        self.app.top_refresh(Instant::now());
        let k = self.app.dense;
        let Some((b, _)) = self.app.top_berth() else {
            self.app.top_let_go();
            self.top = None;
            return;
        };
        let unit = |v: i32| (v as f32 / k).round() as i32;
        let off = self.app.top_off();
        let at = (unit(b.at.0 + off.0), unit(b.at.1 + off.1), unit(b.at.2), unit(b.at.3));
        let t = self.top.get_or_insert_with(|| {
            let layer = self.shell.create_layer_surface(qh, self.compositor.create_surface(qh), Layer::Top, Some("glassisle-top"), self.on.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::LEFT);
            // Where it is said to be, whatever else is at that edge.
            layer.set_exclusive_zone(-1);
            Top { layer, at: (0, 0, 0, 0), waiting: false, ready: false, over: false }
        });
        let over = self.app.top_over();
        if t.over != over {
            t.over = over;
            t.layer.set_layer(if over { Layer::Overlay } else { Layer::Top });
            t.layer.commit();
        }
        // While it is dragged, one step for each picture of the screen.
        if t.at != at && !(t.waiting && off != (0, 0)) {
            t.at = at;
            t.layer.set_size(at.2 as u32, at.3 as u32);
            t.layer.set_margin(at.1, 0, 0, at.0);
            if t.ready && off != (0, 0) {
                let s = t.layer.wl_surface();
                s.frame(qh, FrameCallbackData(s.clone()));
                t.waiting = true;
            }
            t.layer.commit();
        }
        if t.ready && !t.waiting && self.app.top.dirty {
            self.top_draw(qh);
        }
    }
    fn top_draw(&mut self, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        let k = self.app.dense;
        let region = self.app.top_region(now);
        let Some(t) = &mut self.top else { return };
        let surface = t.layer.wl_surface().clone();
        let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let Some(px) = self.app.top_paint(now) else { return };
        let (w, h) = (px.width() as i32, px.height() as i32);
        let Some(buffer) = picture(&mut self.pool, px, own) else { return };
        if let Ok(r) = Region::new(&self.compositor) {
            let unit = |v: i32| (v as f32 / k).ceil() as i32;
            region.iter().for_each(|g| r.add((g.0 as f32 / k) as i32, (g.1 as f32 / k) as i32, unit(g.2).max(1), unit(g.3).max(1)));
            surface.set_input_region(Some(r.wl_region()));
        }
        surface.set_buffer_scale(k as i32);
        surface.damage_buffer(0, 0, w, h);
        surface.frame(qh, FrameCallbackData(surface.clone()));
        t.waiting = true;
        if self.app.top_moves(now) {
            // The next picture is another one in any case.
            self.app.top.dirty = true;
        } else {
            let app = &self.app;
            self.reader.update_if_active(|| crate::reader::tree(app));
        }
        if buffer.attach_to(&surface).is_ok() {
            t.layer.commit();
        }
    }
    fn desk_wants(&mut self, qh: &QueueHandle<Self>) {
        self.app.cards_refresh(Instant::now());
        let wait = self.app.cards_wait();
        if self.idle.as_ref().map(|i| i.0) != wait {
            if let Some((_, old)) = self.idle.take() {
                old.destroy();
            }
            if let (Some(s), Some(n), Some(seat)) = (wait, &self.idler, self.seats.seats().next()) {
                self.idle = Some((s, n.get_idle_notification(s.saturating_mul(1000), &seat, qh, true)));
            }
        }
        let veil = self.app.cards_veil();
        if !self.app.cards_on() && !veil {
            self.desk = None;
            return;
        }
        let d = self.desk.get_or_insert_with(|| {
            let layer = self.shell.create_layer_surface(qh, self.compositor.create_surface(qh), Layer::Bottom, Some("glassisle-desk"), self.on.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            let blur = self.effects.get_background_effect(layer.wl_surface(), qh).ok();
            Desk { layer, keys: KeyboardInteractivity::None, focused: false, waiting: false, ready: false, veil: false, blur }
        });
        let keys = match (self.app.st.desk.arranging, self.app.cards_keys()) {
            (true, _) if !self.app.is_open() => KeyboardInteractivity::Exclusive,
            (_, true) => KeyboardInteractivity::OnDemand,
            _ => KeyboardInteractivity::None,
        };
        if keys != d.keys {
            d.keys = keys;
            // Over everything while they are being arranged.
            d.layer.set_layer(if self.app.st.desk.arranging { Layer::Top } else { Layer::Bottom });
            d.layer.set_keyboard_interactivity(keys);
            d.layer.commit();
            if keys == KeyboardInteractivity::None && d.focused {
                self.windows.back();
            }
        }
        if veil != d.veil {
            d.veil = veil;
            if let Some(b) = &d.blur {
                let r = Region::new(&self.compositor).ok().filter(|_| veil);
                if let Some(r) = &r {
                    r.add(0, 0, self.app.whole().0 as i32, self.app.whole().1 as i32);
                    // The bar stands out as well, whichever of the two is above the other.
                    let up = self.app.up() as i32;
                    let f = self.app.factor();
                    self.app.blurred(Instant::now()).iter().map(|b| outward((b.0, b.1 + up, b.2, b.3), f)).for_each(|b| r.subtract(b.0, b.1, b.2, b.3));
                }
                b.set_blur_region(r.as_ref().map(Region::wl_region));
            }
            d.layer.set_layer(if veil || self.app.st.desk.arranging { Layer::Top } else { Layer::Bottom });
            d.layer.commit();
            self.app.cards.dirty = true;
        }
        if d.ready && !d.waiting && self.app.cards.dirty {
            self.desk_draw(qh);
        }
    }
    fn desk_draw(&mut self, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        let k = self.app.dense;
        let region = self.app.cards_region();
        let Some(d) = &mut self.desk else { return };
        let surface = d.layer.wl_surface().clone();
        let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let Some(px) = self.app.cards_paint(now) else { return };
        let (w, h) = (px.width() as i32, px.height() as i32);
        let Some(buffer) = picture(&mut self.pool, px, own) else { return };
        if let Ok(r) = Region::new(&self.compositor) {
            region.iter().for_each(|g| r.add((g.x / k) as i32, (g.y / k) as i32, (g.w / k).ceil() as i32, (g.h / k).ceil() as i32));
            surface.set_input_region(Some(r.wl_region()));
        }
        surface.set_buffer_scale(k as i32);
        surface.damage_buffer(0, 0, w, h);
        surface.frame(qh, FrameCallbackData(surface.clone()));
        d.waiting = true;
        if self.app.cards_moves(now) {
            self.app.cards.dirty = true;
        }
        if buffer.attach_to(&surface).is_ok() {
            d.layer.commit();
        }
    }
    fn keep_free(&mut self, qh: &QueueHandle<Self>) {
        for (n, zone) in zones(&self.app).into_iter().enumerate() {
            if zone == 0 {
                self.keeps[n] = None;
                continue;
            }
            let k = self.keeps[n].get_or_insert_with(|| {
                let layer = self.shell.create_layer_surface(qh, self.compositor.create_surface(qh), Layer::Bottom, Some("glassisle-edge"), self.on.as_ref());
                layer.set_anchor(edge(n == 0));
                layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                layer.set_size(0, 1);
                if let Ok(r) = Region::new(&self.compositor) {
                    layer.wl_surface().set_input_region(Some(r.wl_region()));
                }
                Keep { layer, zone: 0 }
            });
            if k.zone != zone {
                k.zone = zone;
                k.layer.set_exclusive_zone(zone);
                k.layer.commit();
            }
        }
    }
    /// How high the window is to be, in units of the desktop.
    fn tall(&self) -> f32 {
        (self.app.needs() * self.app.factor()).ceil()
    }
    /// A point of the window in units of the interface.
    pub fn inward(&self, at: (f64, f64)) -> (f32, f32) {
        let f = self.app.factor();
        (at.0 as f32 / f, at.1 as f32 / f)
    }
    fn stage_wants(&mut self, qh: &QueueHandle<Self>) {
        let Some(paint) = self.app.hall_wants(Instant::now()) else {
            self.stage = None;
            return;
        };
        let s = self.stage.get_or_insert_with(|| {
            let layer = self.shell.create_layer_surface(qh, self.compositor.create_surface(qh), Layer::Overlay, Some("glassisle-switcher"), self.on.as_ref());
            layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer.commit();
            Stage { layer, waiting: false, ready: false, open: true }
        });
        if paint && s.ready && !s.waiting {
            self.stage_draw(qh);
        }
    }
    fn stage_draw(&mut self, qh: &QueueHandle<Self>) {
        let now = Instant::now();
        let k = self.app.dense;
        let (moves, leaves) = (self.app.hall_moves(now), self.app.hall_leaves());
        let Some(s) = &mut self.stage else { return };
        let surface = s.layer.wl_surface().clone();
        let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
        let Some(px) = self.app.hall_paint(now) else { return };
        let (w, h) = (px.width() as i32, px.height() as i32);
        let Some(buffer) = picture(&mut self.pool, px, own) else { return };
        if std::mem::replace(&mut s.open, !leaves) == leaves {
            if let Ok(r) = Region::new(&self.compositor) {
                // Nothing: clicks go to the windows again.
                surface.set_input_region(leaves.then_some(r.wl_region()));
            }
        }
        surface.set_buffer_scale(k as i32);
        surface.damage_buffer(0, 0, w, h);
        if moves {
            surface.frame(qh, FrameCallbackData(surface.clone()));
            s.waiting = true;
        }
        if buffer.attach_to(&surface).is_ok() {
            s.layer.commit();
        }
        if self.pace.say_all {
            self.pace.work.push(now.elapsed().as_secs_f32() * 1000.0);
        }
    }
    pub fn is_desk(&self, s: &wl_surface::WlSurface) -> bool {
        self.desk.as_ref().is_some_and(|d| d.layer.wl_surface() == s)
    }
    pub fn is_top(&self, s: &wl_surface::WlSurface) -> bool {
        self.top.as_ref().is_some_and(|t| t.layer.wl_surface() == s)
    }
}

impl CompositorHandler for Bar {
    fn scale_factor_changed(&mut self, _: &Connection, qh: &QueueHandle<Self>, s: &wl_surface::WlSurface, k: i32) {
        if self.layer.wl_surface() != s {
            return;
        }
        self.app.set_screen(self.app.whole(), k.max(1) as f32);
        self.wants(qh);
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, s: &wl_surface::WlSurface, _: u32) {
        if let Some(t) = self.top.as_mut().filter(|t| t.layer.wl_surface() == s) {
            t.waiting = false;
            self.app.top_came();
            return self.top_wants(qh);
        }
        if let Some(d) = self.desk.as_mut().filter(|d| d.layer.wl_surface() == s) {
            d.waiting = false;
            return self.desk_wants(qh);
        }
        if let Some(t) = self.stage.as_mut().filter(|t| t.layer.wl_surface() == s) {
            t.waiting = false;
            return self.stage_wants(qh);
        }
        self.waiting = false;
        if std::mem::take(&mut self.missed) {
            self.wants(qh);
        }
    }
    fn surface_enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, s: &wl_surface::WlSurface, output: &wl_output::WlOutput) {
        if self.layer.wl_surface() != s {
            return;
        }
        self.on = Some(output.clone());
        self.placed();
        if let Some((w, h)) = self.outputs.info(output).and_then(|i| i.logical_size) {
            self.app.set_screen((w as f32, h as f32), self.app.dense);
            self.wants(qh);
        }
    }
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl BackgroundEffectHandler for Bar {
    fn background_effect_state(&mut self) -> &mut BackgroundEffectState {
        &mut self.effects
    }
    fn update_capabilities(&mut self) {
        self.app.blurs = self.effects.capabilities().is_some_and(|c| c.contains(Effect::Blur));
        self.app.touch(crate::views::topic::ALL);
    }
}
impl LayerShellHandler for Bar {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, l: &LayerSurface) {
        if self.is_top(l.wl_surface()) {
            self.top = None;
            return;
        }
        if self.is_desk(l.wl_surface()) {
            self.desk = None;
            return;
        }
        if self.stage.as_ref().is_some_and(|s| s.layer == *l) {
            (self.stage, self.app.hall) = (None, None);
            return;
        }
        if let Some(k) = self.keeps.iter_mut().find(|k| k.as_ref().is_some_and(|k| k.layer == *l)) {
            *k = None;
            return;
        }
        // Its screen is gone. It is started again, and then there is one.
        (self.app.quit, self.lost) = (true, true);
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, l: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        if let Some(t) = self.top.as_mut().filter(|t| t.layer == *l) {
            t.ready = true;
            self.top_draw(qh);
            return;
        }
        if let Some(d) = self.desk.as_mut().filter(|d| d.layer == *l) {
            d.ready = true;
            self.desk_draw(qh);
            return;
        }
        if let Some(s) = self.stage.as_mut().filter(|s| s.layer == *l) {
            s.ready = true;
            self.stage_draw(qh);
            return;
        }
        if self.keeps.iter().flatten().any(|k| k.layer == *l) {
            if let Some(px) = smooth_compose::painter::Pixmap::new(c.new_size.0.max(1), 1) {
                let own = self.shm.formats().contains(&wl_shm::Format::Abgr8888);
                if picture(&mut self.pool, &px, own).is_some_and(|b| b.attach_to(l.wl_surface()).is_ok()) {
                    l.commit();
                }
            }
            return;
        }
        let (w, h) = c.new_size;
        let tall = if h > 0 { h as f32 } else { self.asked };
        self.app.height = tall / self.app.factor();
        if !self.ready {
            // Of the size there is no more to know than that until the screen is known.
            let size = self.outputs.outputs().find_map(|o| self.outputs.info(&o)?.logical_size).map_or((w as f32, 1080.0), |s| (s.0 as f32, s.1 as f32));
            self.app.set_screen(size, self.app.dense);
        }
        self.app.height = tall / self.app.factor();
        self.ready = true;
        self.waiting = false;
        self.app.greets();
        self.draw(qh);
    }
}
/// Lists follow the finger, so up is down there. A volume does not: up is louder, whichever way lists go.
fn upside_down(a: &sctk::seat::pointer::AxisScroll) -> bool {
    a.relative_direction == Some(wl_pointer::AxisRelativeDirection::Inverted)
}
impl PointerHandler for Bar {
    fn pointer_frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        let mut new = false;
        let (top, desk) = (self.top.as_ref().map(|t| t.layer.wl_surface().clone()), self.desk.as_ref().map(|d| d.layer.wl_surface().clone()));
        for e in events.iter().filter(|e| Some(&e.surface) == top.as_ref()) {
            let k = self.app.dense;
            let at = Some((e.position.0 as f32 * k, e.position.1 as f32 * k));
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.serial = serial;
                    self.app.top_let_go();
                    self.app.top_moved(at);
                }
                PointerEventKind::Leave { .. } => self.app.top_moved(None),
                PointerEventKind::Motion { .. } => self.app.top_moved(at),
                PointerEventKind::Press { button, .. } if button == BTN_LEFT || button == BTN_RIGHT => self.app.top_pressed(button == BTN_RIGHT, Instant::now()),
                PointerEventKind::Release { .. } => self.app.top_released(),
                PointerEventKind::Axis { vertical, .. } => {
                    let steps = if vertical.value120 != 0 { vertical.value120 as f32 / 120.0 } else { vertical.absolute as f32 / 75.0 };
                    self.app.louder(if upside_down(&vertical) { steps } else { -steps }, Instant::now());
                }
                _ => continue,
            }
            new = true;
            if let Some(c) = &self.cursor {
                c.set_shape(self.serial, if self.app.top_hand() { Shape::Pointer } else { Shape::Default });
            }
        }
        for e in events.iter().filter(|e| Some(&e.surface) == desk.as_ref()) {
            let k = self.app.dense;
            let at = Some((e.position.0 as f32 * k, e.position.1 as f32 * k));
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.serial = serial;
                    self.app.cards_moved(at);
                }
                PointerEventKind::Leave { .. } => self.app.cards_moved(None),
                PointerEventKind::Motion { .. } => self.app.cards_moved(at),
                PointerEventKind::Press { button, .. } if button == BTN_LEFT || button == BTN_RIGHT => self.app.cards_pressed(button == BTN_RIGHT, Instant::now()),
                PointerEventKind::Release { button, .. } if button == BTN_LEFT || button == BTN_RIGHT => self.app.cards_released(button == BTN_RIGHT, Instant::now()),
                _ => continue,
            }
            new = true;
            if let Some(c) = &self.cursor {
                c.set_shape(self.serial, [Shape::Default, Shape::Pointer, Shape::Text][self.app.cards_shape() as usize]);
            }
        }
        let stage = self.stage.as_ref().map(|s| s.layer.wl_surface().clone());
        for e in events.iter().filter(|e| Some(&e.surface) == stage.as_ref()) {
            let k = self.app.dense;
            let at = Some((e.position.0 as f32 * k, e.position.1 as f32 * k));
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.serial = serial;
                    self.app.hall_moved(at);
                }
                PointerEventKind::Leave { .. } => self.app.hall_moved(None),
                PointerEventKind::Motion { .. } => self.app.hall_moved(at),
                PointerEventKind::Press { button: BTN_LEFT, .. } => self.app.hall_pressed(),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.app.hall_released(Instant::now()),
                PointerEventKind::Axis { vertical, .. } => {
                    let steps = if vertical.value120 != 0 { vertical.value120 as f32 / 120.0 } else { vertical.absolute as f32 / 30.0 };
                    if steps.abs() >= 0.5 {
                        self.app.switch(steps < 0.0, Instant::now());
                    }
                }
                _ => continue,
            }
            new = true;
            if let Some(c) = &self.cursor {
                c.set_shape(self.serial, if self.app.hall_hand() { Shape::Pointer } else { Shape::Default });
            }
        }
        let own = self.layer.wl_surface().clone();
        for e in events.iter().filter(|e| e.surface == own) {
            let at = Some(self.inward(e.position));
            match e.kind {
                PointerEventKind::Enter { serial } => {
                    self.serial = serial;
                    new |= self.app.moved(at);
                }
                PointerEventKind::Leave { .. } => new |= self.app.moved(None),
                PointerEventKind::Motion { .. } => new |= self.app.moved(at),
                PointerEventKind::Press { button, serial, .. } if [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE].contains(&button) => {
                    self.drop.pressed = Some((serial, own.clone()));
                    self.app.pressed(button == BTN_RIGHT, Instant::now());
                    new = true;
                }
                PointerEventKind::Axis { vertical, .. } => {
                    // Wheels say how many steps, touchpads only how far.
                    let steps = if vertical.value120 != 0 { vertical.value120 as f32 / 120.0 } else { vertical.absolute as f32 / 30.0 };
                    self.app.wheel(steps, vertical.value120 == 0, upside_down(&vertical), Instant::now());
                    new = true;
                }
                PointerEventKind::Release { button, .. } => {
                    self.app.released(button == BTN_MIDDLE, Instant::now());
                    new = true;
                }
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
/// A finger does what the pointer does. One that rests asks for the menu, and one that goes up or down moves the list.
impl Bar {
    /// A finger where otherwise only the mouse goes: 0 it comes, 1 it moves, 2 it leaves.
    fn touches(&mut self, at: (f64, f64), step: u8) {
        let Some((_, s)) = self.other.clone() else { return };
        let (k, now) = (self.app.dense, Instant::now());
        let at = Some((at.0 as f32 * k, at.1 as f32 * k));
        let (top, desk) = (self.is_top(&s), self.is_desk(&s));
        let a = &mut self.app;
        match step {
            0 | 1 if top => a.top_moved(at),
            0 | 1 if desk => a.cards_moved(at),
            0 | 1 => a.hall_moved(at),
            _ => {}
        }
        match step {
            0 if top => a.top_pressed(false, now),
            0 if desk => a.cards_pressed(false, now),
            0 => a.hall_pressed(),
            2 if top => {
                a.top_released();
                a.top_moved(None);
            }
            2 if desk => {
                a.cards_released(false, now);
                a.cards_moved(None);
            }
            2 => {
                a.hall_released(now);
                a.hall_moved(None);
            }
            _ => {}
        }
    }
}
impl TouchHandler for Bar {
    fn down(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, s: wl_surface::WlSurface, id: i32, at: (f64, f64)) {
        if s != *self.layer.wl_surface() {
            if self.other.is_none() {
                self.other = Some((id, s));
                self.touches(at, 0);
                self.wants(qh);
            }
            return;
        }
        if self.finger.is_some() {
            return;
        }
        let (at, now) = (self.inward(at), Instant::now());
        self.finger = Some(Finger { id, from: at, at, since: now, scrolls: false, done: false });
        self.app.moved(Some(at));
        self.app.pressed(false, now);
        let h = qh.clone();
        let rests = move |_, _: &mut (), b: &mut Bar| {
            if let Some(f) = b.finger.as_mut().filter(|f| f.since == now && !f.scrolls && (f.at.0 - f.from.0).hypot(f.at.1 - f.from.1) < 10.0) {
                f.done = true;
                b.app.drop_hold();
                b.app.pressed(true, Instant::now());
                b.app.released(false, Instant::now());
                b.wants(&h);
            }
            TimeoutAction::Drop
        };
        let _ = self.timers.insert_source(Timer::from_duration(Duration::from_millis(500)), rests);
        self.wants(qh);
    }
    fn up(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, id: i32) {
        if self.other.as_ref().is_some_and(|o| o.0 == id) {
            self.touches((0.0, 0.0), 2);
            self.other = None;
            return self.wants(qh);
        }
        let Some(f) = self.finger.take_if(|f| f.id == id) else { return };
        if !f.done && !f.scrolls {
            self.app.released(false, Instant::now());
        }
        self.app.moved(None);
        self.wants(qh);
    }
    fn motion(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, id: i32, at: (f64, f64)) {
        if self.other.as_ref().is_some_and(|o| o.0 == id) {
            self.touches(at, 1);
            return self.wants(qh);
        }
        let at = self.inward(at);
        let Some(f) = self.finger.as_mut().filter(|f| f.id == id && !f.done) else { return };
        let was = f.at;
        f.at = at;
        if !f.scrolls && (at.1 - f.from.1).abs() > 10.0 && self.app.scrolls_at(f.from) {
            f.scrolls = true;
            self.app.drop_hold();
        }
        if f.scrolls {
            self.app.scroll_by(was.1 - at.1, Instant::now());
        } else {
            self.app.moved(Some(at));
        }
        self.wants(qh);
    }
    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}
    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}
    fn cancel(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        (self.finger, self.other) = (None, None);
        self.app.top_moved(None);
        self.app.cards_moved(None);
        self.app.drop_hold();
        self.app.moved(None);
        self.wants(qh);
    }
}
impl KeyboardHandler for Bar {
    fn enter(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, s: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        if let Some(d) = self.desk.as_mut().filter(|d| d.layer.wl_surface() == s) {
            d.focused = true;
            return;
        }
        self.focused = true;
        self.reader.update_window_focus_state(true);
        self.wants(qh);
    }
    fn leave(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, s: &wl_surface::WlSurface, _: u32) {
        if let Some(d) = self.desk.as_mut().filter(|d| d.layer.wl_surface() == s) {
            d.focused = false;
            self.app.cards_left();
            return self.wants(qh);
        }
        self.focused = false;
        self.reader.update_window_focus_state(false);
        if self.app.switches() {
            self.app.switch_over(Instant::now());
        }
        if self.app.is_open() {
            self.app.left(Instant::now());
            self.wants(qh);
        }
    }
    fn press_key(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) {
        let name = e.keysym.name().unwrap_or_default().trim_start_matches("XK_");
        if self.desk.as_ref().is_some_and(|d| d.focused) {
            self.app.cards_key(name, e.utf8.as_deref(), Instant::now());
        } else {
            self.app.key(name, e.utf8.as_deref(), Instant::now());
        }
        self.wants(qh);
    }
    fn repeat_key(&mut self, c: &Connection, qh: &QueueHandle<Self>, k: &wl_keyboard::WlKeyboard, serial: u32, e: KeyEvent) {
        self.press_key(c, qh, k, serial, e);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: RawModifiers, _: u32) {
        (self.app.ctrl, self.app.shift) = (m.ctrl, m.shift);
        if self.focused && self.app.switches() {
            self.app.alt(m.alt, Instant::now());
            self.wants(qh);
        }
    }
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
        if c == Capability::Keyboard && self.ime.is_none() {
            self.ime = self.texts.as_ref().map(|m| Ime { to: m.get_text_input(&seat, qh, ()), here: false, on: None, gone: (0, 0), done: None, pre: None });
        }
        if c == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seats.get_keyboard(qh, &seat, None).ok();
        }
        if c == Capability::Touch && self.touch.is_none() {
            self.touch = self.seats.get_touch(qh, &seat).ok();
        }
        self.drop.seat(qh, &seat);
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        if c == Capability::Touch {
            if let Some(t) = self.touch.take() {
                t.release();
            }
        }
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
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.placed();
    }
    fn update_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        // Another resolution, another scale or another place.
        self.placed();
        let size = self.outputs.info(&output).and_then(|i| i.logical_size).map(|(w, h)| (w as f32, h as f32));
        let ours = self.on.as_ref().is_none_or(|o| *o == output);
        if let Some(size) = size.filter(|s| ours && self.ready && *s != self.app.whole()) {
            self.app.set_screen(size, self.app.dense);
            self.wants(qh);
        }
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.placed();
    }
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
struct Ime {
    to: ZwpTextInputV3,
    /// The keyboard is on a window of ours.
    here: bool,
    /// The field it was told of, and where its caret is.
    on: Option<(crate::state::Field, (i32, i32, i32, i32))>,
    gone: (usize, usize),
    done: Option<String>,
    pre: Option<(String, usize)>,
}
impl Dispatch<ZwpTextInputV3, ()> for Bar {
    fn event(b: &mut Self, _: &ZwpTextInputV3, e: zwp_text_input_v3::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        use zwp_text_input_v3::Event;
        let Some(i) = &mut b.ime else { return };
        match e {
            Event::Enter { .. } => i.here = true,
            Event::Leave { .. } => {
                (i.here, i.on) = (false, None);
                i.to.disable();
                i.to.commit();
            }
            Event::PreeditString { text, cursor_begin, .. } => {
                i.pre = text.filter(|t| !t.is_empty()).map(|t| {
                    let n = usize::try_from(cursor_begin).unwrap_or(t.len());
                    (t, n)
                })
            }
            Event::CommitString { text } => i.done = text,
            Event::DeleteSurroundingText { before_length, after_length } => i.gone = (before_length as usize, after_length as usize),
            Event::Done { .. } => {
                let (gone, done, pre) = (std::mem::take(&mut i.gone), i.done.take(), i.pre.take());
                b.app.composed(gone, done, pre, Instant::now());
            }
            _ => return,
        }
        b.wants(qh);
    }
}
sctk::reexports::client::delegate_noop!(Bar: ZwpTextInputManagerV3);
sctk::reexports::client::delegate_noop!(Bar: ExtIdleNotifierV1);
/// `true`: for the cards.
impl Dispatch<ExtIdleNotificationV1, bool> for Bar {
    fn event(b: &mut Self, _: &ExtIdleNotificationV1, e: ext_idle_notification_v1::Event, cards: &bool, _: &Connection, qh: &QueueHandle<Self>) {
        let on = matches!(e, ext_idle_notification_v1::Event::Idled);
        b.app.hear(if *cards { Msg::Idle(on) } else { Msg::Away(on) }, Instant::now());
        b.wants(qh);
    }
}
delegate_registry!(Bar);
sctk::delegate_dispatch2!(Bar);
