//! The computer itself: how busy it is, the task manager, calls, screens, wireless devices, browsers, and choosing pictures.
use crate::app::{App, Msg, Post};
use crate::parts::jobs::{Report, StatsAsk};
use crate::state::*;
use crate::views::taskman::{Ask, Do, Meter, PAST};
use crate::views::topic;
use crate::windows::Order;
use smooth_core::config::{DiskShows, DownloadSource, Gauge, Island};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::stats::By;
use smooth_core::Rect;
use smooth_platform::{self as os, batteries, browsers, displays, downloads, machine, net, privacy, procs, services, startup, stats, voice};
use std::time::Instant;
use std::collections::HashSet;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

/// Measures the computer when asked, on a thread of its own: reading all processes takes a moment.
fn measure(post: Post) -> Sender<(StatsAsk, HashSet<u32>)> {
    let (tx, rx) = channel::<(StatsAsk, HashSet<u32>)>();
    std::thread::spawn(move || {
        let mut s = stats::Sampler::default();
        // Exists only while the task manager is open.
        let mut watch: Option<(machine::Watch, procs::List)> = None;
        while let Ok(mut ask) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                ask = next;
            }
            let (ask, windows) = ask;
            let now = s.sample(&stats::Ask { disks: ask.disks, disk_activity: ask.disk_activity, gpu: ask.gpu, celsius: ask.celsius, ..Default::default() });
            let top = ask.top.map(|by| s.top(6, by, &windows));
            if top.is_none() {
                s.clear_top();
            }
            if ask.tasks.is_none() {
                watch = None;
            }
            let report = ask.tasks.map(|need| {
                let (machine, all) = watch.get_or_insert_with(Default::default);
                Box::new(Report {
                    machine: machine.look(&now.gpus),
                    procs: need.procs.then(|| {
                        let graphics = s.graphics();
                        let mut all = all.look();
                        all.iter_mut().for_each(|p| p.gpu = graphics.get(&p.pid).copied().unwrap_or(0.0));
                        all
                    }),
                    users: need.procs.then(procs::users),
                    services: need.services.then(services::list),
                    startup: need.startup.then(startup::list),
                })
            });
            post(Msg::Stats(now, top, report));
        }
    });
    tx
}

/// Everything here that runs on its own.
pub struct Tools {
    stats: Sender<(StatsAsk, HashSet<u32>)>,
    batteries: Sender<batteries::Cmd>,
    voice: Sender<voice::Cmd>,
    downloads: Sender<downloads::Cmd>,
    /// Whether anybody wants to know of them, and of which.
    wanted: (bool, Vec<DownloadSource>),
    pub steam: bool,
    /// Whether the picture of the call can be seen.
    watched: bool,
    /// The number of the call that was written down last.
    told: Option<u8>,
    /// The browser that was opened last by the search button, and the newest window before that.
    web: Option<(&'static str, isize)>,
    /// That window gets its size when it comes, if that is not too late.
    sized: Option<Instant>,
}
impl Tools {
    pub fn new(post: &Post) -> Tools {
        let (a, b, c) = (post.clone(), post.clone(), post.clone());
        privacy::watch(Arc::new(move |v| c(Msg::InUse(v))));
        let (d, e) = (post.clone(), post.clone());
        os::badges::start(Arc::new(move |s| d(Msg::Said(s))));
        let downloads = downloads::start(Arc::new(move |r| e(Msg::Downloads(r))));
        Tools {
            downloads,
            wanted: (false, vec![]),
            steam: false,
            stats: measure(post.clone()),
            batteries: batteries::start(Arc::new(move |v| a(Msg::Batteries(v)))),
            voice: voice::start(Arc::new(move |v| b(Msg::Voice(v)))),
            watched: false,
            told: None,
            web: None,
            sized: None,
        }
    }
}

/// Let somebody pick a picture. Waits for it.
fn picture() -> Option<String> {
    os::util::pick_file(tr("Choose a picture"), "image/png image/jpeg image/webp image/svg+xml")
}

impl App {
    /// Ask for the numbers that something shows now.
    pub fn numbers(&mut self) {
        let widget = match &self.open {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        let cfg = &self.st.cfg.bar;
        let on = |i| cfg.order.contains(&i);
        let manager = widget == Some(Island::TaskManager);
        let (disk, tasks) = (on(Island::Disk), on(Island::TaskManager));
        let ask = StatsAsk {
            disks: widget == Some(Island::Disk) || disk || manager || tasks,
            disk_activity: widget == Some(Island::Disk) || disk && cfg.disk == DiskShows::Activity || manager || tasks,
            gpu: tasks && cfg.gauges.contains(&Gauge::Gpu) || widget == Some(Island::Gpu) || on(Island::Gpu) || manager,
            celsius: widget == Some(Island::Gpu) || manager,
            top: match widget {
                Some(Island::Memory) => Some(By::Memory),
                Some(Island::Cpu) => Some(By::Cpu),
                Some(Island::Gpu) => Some(By::Gpu),
                _ => None,
            },
            tasks: manager.then(|| self.st.tm.need()),
        };
        let windows = self.st.wins.iter().map(|w| w.pid).collect();
        let _ = self.tools.stats.send((ask, windows));
    }
    pub fn measured(&mut self, s: stats::Stats, top: Option<Vec<stats::Process>>, report: Option<Box<Report>>) {
        let st = &mut self.st;
        st.cpu.push_back(s.cpu);
        st.traffic.push_back((s.down as f32, s.up as f32));
        st.graphics.next(s.gpus.iter().map(|g| (g.id, g.load)), 60);
        while st.cpu.len() > 60 {
            st.cpu.pop_front();
        }
        while st.traffic.len() > 60 {
            st.traffic.pop_front();
        }
        st.stats = s;
        if let Some(t) = top {
            st.top = t;
        }
        let Some(r) = report else { return };
        st.tm.machine = r.machine;
        for (meter, v) in crate::views::taskman::readings(st) {
            let past = st.tm.past.entry(meter).or_default();
            past.push_back(v);
            while past.len() > PAST {
                past.pop_front();
            }
        }
        // The lists hold still while one of them asks something.
        if st.tm.ask.is_none() {
            r.procs.into_iter().for_each(|v| st.tm.procs = v);
            crate::views::taskman::name_all(st);
            r.users.into_iter().for_each(|v| st.tm.users = v);
            r.services.into_iter().for_each(|v| st.tm.services = v);
            r.startup.into_iter().for_each(|v| st.tm.startup = v);
        }
    }
    /// Something has been opened, or closed: what it needs is looked up.
    pub fn opened(&mut self) {
        let post = self.post.clone();
        match self.open.clone() {
            Some(What::Widget(i @ (Island::Memory | Island::Cpu | Island::Gpu | Island::Disk | Island::Network | Island::TaskManager))) => {
                self.st.top.clear();
                if i == Island::TaskManager {
                    // The minute before it was closed is not the last one any more, but these two were watched for the bar.
                    let (cpu, net) = (self.st.cpu.iter().map(|v| (*v, 0.0)).collect(), self.st.traffic.clone());
                    let tm = &mut self.st.tm;
                    tm.past.clear();
                    tm.past.extend([(Meter::Processor, cpu), (Meter::Network, net)]);
                    (tm.ask, tm.chosen) = (None, None);
                    tm.labels.clear();
                    self.st.drafts.insert(Field::Tasks, TextBox::default());
                }
                self.numbers();
            }
            Some(What::Widget(Island::Wallpaper)) => drop(std::thread::spawn(move || post(Msg::Wallpapers(os::wallpaper::choices(60))))),
            Some(What::Widget(Island::ScreenTime)) => {
                self.st.screen_day = 0;
                self.count_time(None);
            }
            Some(What::Widget(Island::Ai)) => self.look_again(),
            Some(What::Widget(Island::Find) | What::Menu(Menu::Search)) => {
                self.st.browsers = browsers::installed();
                self.st.web_ask = None;
                if matches!(self.open, Some(What::Widget(_))) {
                    self.st.field = Some(Field::Search);
                }
            }
            Some(What::Quick(_)) => {
                let _ = self.tools.batteries.send(batteries::Cmd::Look);
                let _ = self.net.send(net::Cmd::Devices);
                std::thread::spawn(move || post(Msg::Displays(displays::now())));
            }
            Some(What::Settings(_)) => {
                self.st.autostart = crate::kde::autostart();
                if self.st.icon_themes.is_empty() {
                    self.st.icon_themes = os::apps::icon_themes();
                }
                self.st.claude_ready = crate::claude::ready();
                self.st.browsers = browsers::installed();
            }
            _ => {}
        }
        self.call_looked_at();
        self.downloads_wanted();
        if self.open == Some(What::Widget(Island::Steam)) {
            self.look_at_steam();
        }
    }
    /// The microphone is listened to only while somebody sees how loud it is.
    fn call_looked_at(&mut self) {
        let panel = self.open == Some(What::Widget(Island::Voice));
        let seen = self.st.voice.is_some() && (panel || self.st.cfg.bar.order.contains(&Island::Voice));
        if self.tools.watched != seen {
            self.tools.watched = seen;
            let _ = self.tools.voice.send(voice::Cmd::Look { seen, panel });
        }
    }
    /// What the icon of the voice program says. A plain one means something only once there was another in this call.
    pub fn voice_look(&mut self) {
        let now = self.st.voice.as_ref().and_then(|c| self.st.tray.iter().find(|i| i.available() && voice::is_its_icon(c, &i.pin_key, &i.tip))).and_then(|i| i.image.as_deref()).map(voice::mark);
        let now = now.filter(|m| *m != voice::Mark::Plain || self.st.voice_mark.is_some());
        if self.st.voice_mark != now {
            self.st.voice_mark = now;
            self.touch(topic::VOICE);
        }
        self.tell_voice();
    }
    /// The window with the tools has a dot among the keys on the screen, and reads the number of the call here.
    pub fn tell_voice(&mut self) {
        let state = self.st.voice.as_ref().map_or(0, |_| self.st.voice_state().number());
        if self.trial || self.tools.told == Some(state) {
            return;
        }
        self.tools.told = Some(state);
        if let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR") {
            let _ = std::fs::write(std::path::Path::new(&folder).join("glassisle-voice"), format!("{state} {}\n", std::process::id()));
        }
    }
    pub fn call(&mut self, c: Option<voice::Call>) {
        self.st.voice = c;
        self.voice_look();
        self.call_looked_at();
    }
    pub fn recorded(&mut self, v: privacy::InUse) {
        let _ = self.tools.voice.send(voice::Cmd::Mics(v.microphone.clone()));
        self.st.in_use = v;
    }
    pub fn call_volume(&mut self, v: f32) {
        if let Some(c) = &mut self.st.voice {
            c.volume = Some(v);
        }
        let _ = self.tools.voice.send(voice::Cmd::Volume(v));
    }

    /// What an app has said about its button.
    pub fn said(&mut self, s: os::badges::Said) {
        let st = &mut self.st;
        if s.count > 0 && st.cfg.bar.badges {
            st.numbers.insert(s.app.clone(), if s.count > 99 { "99+".into() } else { s.count.to_string() });
        } else {
            st.numbers.remove(&s.app);
        }
        // All of its windows show it.
        for w in st.wins.iter().filter(|w| st.owner.get(&w.hwnd).is_some_and(|o| o.to_lowercase() == s.app)) {
            match s.progress {
                Some(p) => drop(st.progress.insert(w.hwnd, os::tray::Progress { percent: (p * 100.0) as u8, pace: os::tray::Pace::Going })),
                None => drop(st.progress.remove(&w.hwnd)),
            }
        }
    }
    /// Look for downloads only while something shows them.
    pub fn downloads_wanted(&mut self) {
        let c = &self.st.cfg;
        let on = |i| c.bar.order.contains(&i) || self.open == Some(What::Widget(i));
        let listed = on(Island::Downloads) || on(Island::Steam) || c.notch.shows(smooth_core::notch::Activity::Downloads);
        let mut from = if listed { c.downloads.sources.clone() } else { vec![] };
        // The ring is around the browser, whatever the list shows.
        if c.downloads.ring && !from.contains(&smooth_core::config::DownloadSource::Browsers) {
            from.push(smooth_core::config::DownloadSource::Browsers);
        }
        let want = (listed || c.downloads.ring, from);
        if self.tools.wanted != want {
            let _ = self.tools.downloads.send(downloads::Cmd::Sources(want.1.clone()));
            let _ = self.tools.downloads.send(downloads::Cmd::On(want.0));
            self.tools.wanted = want;
        }
        let steam = on(Island::Steam);
        if self.tools.steam != steam {
            self.tools.steam = steam;
            if steam {
                self.look_at_steam();
            }
        }
    }
    pub fn look_at_steam(&self) {
        let post = self.post.clone();
        std::thread::spawn(move || post(Msg::Steam(os::steam::now(), Some(os::steam::games()))));
    }
    pub fn downloads(&mut self, r: downloads::Report) {
        self.st.downloads = r.all;
        let c = self.st.cfg.downloads.clone();
        for d in r.ready {
            if c.ring && d.source == DownloadSource::Browsers {
                let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
                self.st.web_full.retain(|f| f.0 != d.from && f.1 > std::time::Instant::now());
                self.st.web_full.push((d.from, until));
            }
            if c.tell {
                self.say(&tr("{} is ready").replace("{}", &d.name), d.from);
            }
        }
    }

    fn task(&mut self, d: Do) {
        let tm = &mut self.st.tm;
        let mut done = true;
        match d {
            Do::Page(s) => {
                (tm.sheet, tm.sort, tm.ask, tm.chosen) = (s, Default::default(), None, None);
                self.st.drafts.insert(Field::Tasks, TextBox::default());
                self.scrolled_to(0.0);
            }
            Do::Find(s, words) => {
                (tm.sheet, tm.sort, tm.ask, tm.chosen) = (s, Default::default(), None, None);
                self.st.drafts.insert(Field::Tasks, TextBox::new(&words));
                self.scrolled_to(0.0);
            }
            Do::Meter(m) => tm.meter = m,
            Do::Sort(c) => tm.sort_by(c),
            Do::Choose(k) => tm.chosen = Some(k),
            Do::Expand(k) => {
                if !tm.open.remove(&k) {
                    tm.open.insert(k);
                }
            }
            Do::Ask(a) => tm.ask = a,
            Do::Sure => match tm.ask.take() {
                Some(Ask::End { which, .. }) => done = procs::end_all(which),
                Some(Ask::Stop { name, order, .. }) => return self.task(Do::Service(name, order)),
                None => {}
            },
            Do::Efficient(all, on) => done = all.into_iter().filter(|w| procs::set_efficient(*w, on)).count() > 0,
            Do::Priority(w, p) => done = procs::set_priority(w, p),
            // The last one cannot be taken away.
            Do::Affinity(w, mask) => done = mask == 0 || procs::set_affinity(w, mask),
            Do::Properties(p) => drop(std::thread::spawn(move || procs::properties(&p))),
            Do::Startup(name, everybody, on) => {
                if let Some(e) = tm.startup.iter().find(|e| e.name == name && e.everybody == everybody).cloned() {
                    done = startup::set(&e, on);
                }
            }
            Do::Service(name, order) => drop(std::thread::spawn(move || services::order(&name, order))),
            Do::Disconnect(session) => done = procs::disconnect(session),
            Do::Run => os::apps::run_dialog(),
        }
        if !done {
            self.say(tr("That did not work"), "");
        }
        self.numbers();
    }

    /// Start a browser with a page of the search, or as it starts by itself.
    /// `false`: it has to be said first which browser, and the panel stays for that.
    fn browse(&mut self, url: Option<String>) -> bool {
        if self.st.browsers.is_empty() {
            self.st.browsers = browsers::installed();
        }
        let set = self.st.browsers.iter().find(|b| b.kind.id == self.st.cfg.search.browser).cloned();
        let Some(b) = set.or_else(|| self.st.browsers.first().filter(|_| self.st.browsers.len() == 1).cloned()) else {
            if self.st.browsers.is_empty() {
                os::apps::open(url.as_deref().unwrap_or("https://duckduckgo.com"));
                return true;
            }
            let panel = What::Widget(Island::Find);
            if self.open.as_ref() != Some(&panel) {
                self.show(Some(panel), self.from, std::time::Instant::now());
            }
            self.st.web_ask = Some(Some(url.unwrap_or_default()));
            self.st.drafts.insert(Field::Search, Default::default());
            self.st.results.clear();
            return false;
        };
        self.tools.web = Some((b.kind.id, self.st.wins.iter().map(|w| w.hwnd).max().unwrap_or(0)));
        self.tools.sized = Some(Instant::now() + std::time::Duration::from_secs(15));
        os::apps::run(&b.exe, browsers::window_args(b.kind.family, url.as_deref()));
        true
    }
    /// The window of the search button is there: it gets the size that was chosen, above the bar.
    pub fn browser_sized(&mut self) {
        use smooth_core::config::WebSize;
        if self.tools.sized.is_none_or(|t| t < Instant::now()) {
            return;
        }
        let Some((kind, before)) = self.tools.web else { return };
        let own = |w: &&os::wins::Win| w.hwnd > before && browsers::kind_of(&w.aumid).is_some_and(|k| k.id == kind);
        let Some(uuid) = self.st.wins.iter().find(own).and_then(|w| self.uuids.get(&w.hwnd)).filter(|u| !u.is_empty()) else { return };
        // As large as on Windows.
        let size = match self.st.cfg.search.window {
            WebSize::Small => Some((520.0, 460.0)),
            WebSize::Medium => Some((660.0, 580.0)),
            WebSize::Large => Some((900.0, 720.0)),
            WebSize::Full => None,
        };
        os::wins::sized(uuid, size.map(|(w, h)| ((w * self.scale) as i32, (h * self.scale) as i32)));
        self.tools.sized = None;
    }
    /// The window the search button has opened: forward, or away if it is in front. `false`: there is none any more.
    fn browser_again(&mut self) -> bool {
        let Some((kind, before)) = self.tools.web else { return false };
        // The first one of that browser that came after it was asked for.
        let own = self.st.wins.iter().filter(|w| w.hwnd > before && browsers::kind_of(&w.aumid).is_some_and(|k| k.id == kind)).min_by_key(|w| w.hwnd);
        let Some((h, minimized)) = own.map(|w| (w.hwnd, w.minimized)) else { return false };
        self.orders.push(if self.st.active == h && !minimized { Order::Minimize(h) } else { Order::Activate(h) });
        true
    }

    /// What this file knows about. `None` if it is something else; else whether what is open is to close.
    /// `from`: what was clicked.
    pub fn tool_act(&mut self, a: &Act, from: Rect, now: std::time::Instant) -> Option<bool> {
        match a {
            Act::Task(d) => {
                self.task(d.clone());
                return Some(matches!(d, Do::Properties(_) | Do::Run) || matches!(self.open, Some(What::Menu(_))));
            }
            Act::EndProcess(pid) => {
                if !procs::which(*pid).is_some_and(procs::end) {
                    self.say(tr("That did not work"), "");
                }
                return Some(matches!(self.open, Some(What::Menu(_))));
            }
            Act::EndTask(id) => {
                let pids: HashSet<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(id)).map(|w| w.pid).collect();
                if !procs::end_all(pids.into_iter().filter_map(procs::which).collect()) {
                    self.say(tr("That did not work"), "");
                }
                return Some(true);
            }
            Act::Tray(i) | Act::TrayMenu(i) => {
                use os::tray::{click, menu, Click};
                let c = if matches!(a, Act::TrayMenu(_)) { Click::Right } else { Click::Left };
                let t = self.st.tray.get(*i)?.clone();
                if t.has_menu(c) {
                    let (x, y) = self.at();
                    self.from = smooth_core::rect(x, y, 0.0, 0.0);
                    let post = self.post.clone();
                    std::thread::spawn(move || post(Msg::TrayRows(t.pin_key.clone(), menu(&t, 0))));
                    return Some(false);
                }
                // Its window cannot come to the front by itself; the bar may bring it there.
                let own = self.st.wins.iter().find(|w| self.st.owner.get(&w.hwnd).is_some_and(|id| id == "glassisle-utility")).map(|w| w.hwnd);
                if let (Click::Left, Some(h), true) = (c, own, t.is_utility()) {
                    self.orders.push(crate::windows::Order::Activate(h));
                    return Some(true);
                }
                click(&t, c, self.from.cx() as i32, self.from.y as i32);
                return Some(true);
            }
            Act::TrayPick(key, row, more) => {
                let t = self.st.tray.iter().find(|t| t.pin_key == *key)?.clone();
                if *more {
                    let (row, post) = (*row, self.post.clone());
                    std::thread::spawn(move || post(Msg::TrayRows(t.pin_key.clone(), os::tray::menu(&t, row))));
                    return Some(false);
                }
                os::tray::pick(&t, *row);
                return Some(true);
            }
            Act::DownloadShow(key) => self.st.download_open = key.clone(),
            Act::DownloadPause(key, pause) => drop(self.tools.downloads.send(downloads::Cmd::Pause(key.clone(), *pause))),
            Act::Device(id, on) => drop(self.net.send(net::Cmd::Ask(*id, *on))),
            Act::Display(show) => {
                self.st.displays.0 = Some(*show);
                let (show, post) = (*show, self.post.clone());
                std::thread::spawn(move || {
                    displays::set(show);
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    post(Msg::Displays(displays::now()));
                });
            }
            Act::VoiceMute(m) => {
                if let Some(c) = &mut self.st.voice {
                    c.muted = *m;
                }
                let _ = self.tools.voice.send(voice::Cmd::Mute(*m));
                self.touch(topic::VOICE);
            }
            Act::VoiceOpen => {
                let exe = self.st.voice.as_ref()?.exe.to_lowercase();
                let window = self.st.wins.iter().find(|w| procs::file_of(w.pid).to_lowercase() == exe).map(|w| w.hwnd);
                match window {
                    Some(h) => self.orders.push(Order::Activate(h)),
                    None => {
                        let app = self.st.apps.iter().find(|a| a.target.rsplit('/').next().is_some_and(|t| t.to_lowercase() == exe)).map(|a| a.id.clone());
                        app.into_iter().for_each(|a| os::apps::launch(&a));
                    }
                }
                return Some(true);
            }
            Act::Web => {
                // Another click closes it.
                let panel = What::Widget(Island::Find);
                self.show((self.open.as_ref() != Some(&panel)).then_some(panel), from, now);
            }
            Act::WebWindow => {
                let panel = self.open == Some(What::Widget(Island::Find));
                return Some(!panel && self.browser_again() || self.browse(None));
            }
            Act::WebAsk if self.st.web_ask.is_some() => self.st.web_ask = None,
            Act::WebAsk => {
                let panel = What::Widget(Island::Find);
                if self.open.as_ref() != Some(&panel) {
                    self.show(Some(panel), from, now);
                }
                self.st.web_ask = Some(None);
                self.st.drafts.insert(Field::Search, Default::default());
                self.st.results.clear();
            }
            Act::Browser(id) => {
                let then = self.st.web_ask.take();
                self.set(|c| c.search.browser = (*id).into());
                if let Some(Some(url)) = then {
                    return Some(self.browse(Some(url).filter(|u| !u.is_empty())));
                }
            }
            Act::Private(exe) => {
                let switch = browsers::kind_of(exe).and_then(|k| browsers::private_switch(k.family))?;
                os::apps::run(exe, vec![switch.into()]);
                return Some(true);
            }
            Act::HideApp(id) => {
                self.set(|c| c.bar.hidden_apps.push(id.clone()));
                self.refresh();
                return Some(true);
            }
            Act::ChooseIcon(id) => {
                let (id, post) = (id.clone(), self.post.clone());
                std::thread::spawn(move || picture().into_iter().for_each(|p| post(Msg::ChosenIcon(id.clone(), p))));
                return Some(true);
            }
            Act::ResetIcon(id) => {
                self.set(|c| drop(c.bar.icons.remove(id)));
                self.new_icon(id);
                return Some(true);
            }
            Act::StartPicture => {
                let post = self.post.clone();
                std::thread::spawn(move || picture().into_iter().for_each(|p| post(Msg::StartPicture(p))));
                return Some(true);
            }
            // The shop of Plasma asks before it removes anything, and knows how everything got here.
            Act::Uninstall(id) => {
                os::apps::shop(id);
                return Some(true);
            }
            Act::WindowsStart => {
                self.show(Some(What::Start), from, now);
            }
            _ => return None,
        }
        Some(false)
    }
    pub fn new_icon(&mut self, id: &str) {
        self.st.icons.borrow_mut().remove(id);
        self.asked.remove(id);
        self.touch(topic::ICONS | topic::APPS);
    }
}
