use crate::{model::*, storage::Store, zones};
use enzui_core::theme_file::integration::{ThemeEvent, ThemeIntegration};
use enzui_widgets::{single_instance::SingleInstance, title_bar_gesture::WindowCommand};
use iced::{
    Size, Subscription, Task,
    keyboard::{Key, key::Named},
};
use jiff::tz::TimeZone;
use std::path::PathBuf;

pub const DEFAULT_SIZE: Size = Size::new(418., 552.);
pub const MIN_SIZE: Size = Size::new(320., 408.);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sheet {
    #[default]
    Main,
    Edit,
    Search,
    Help,
    Alarm,
}

#[derive(Clone, Debug)]
pub enum Msg {
    AppAbout(enzui_widgets::about_dialog::AboutAction),
    Tick,
    Resize(Size),
    Window(WindowCommand),
    Close,
    Activate,
    Center(u64, Box<enzui_agent::center::ConnectorEvent>),
    CenterDeadline(u64),
    ActivityClosed,
    LocalRefresh,
    Theme(Box<ThemeEvent>),
    Menu,
    HideMenu,
    Twelve,
    Reduce,
    Help,
    Back,
    Tab(usize),
    Edit,
    Search,
    Query(String),
    Add(String),
    CommitCity,
    Remove(String),
    Shift(String, i32),
    WatchToggle,
    Lap,
    WatchReset,
    Field(usize, String),
    Preset(u64),
    TimerToggle,
    Reset,
    Minute,
    Key(Key, bool),
    Alarm(crate::alarms::AlarmMsg),
}
pub struct Clock {
    pub themes: ThemeIntegration,
    pub window: Size,
    pub about_open: bool,
    pub menu: bool,
    pub sheet: Sheet,
    pub query: String,
    pub tab: usize,
    pub now: Sample,
    pub local: TimeZone,
    pub zones: Vec<String>,
    pub twelve: bool,
    pub reduced: bool,
    pub forced_reduce: bool,
    pub timer: Timer,
    pub watch: Watch,
    pub draft: [String; 3],
    pub warn: Option<String>,
    pub store_warning: bool,
    pub flash: Option<u64>,
    pub alarms: crate::alarms::Alarms,
    pub(crate) local_services: crate::integration::Local,
    pub(crate) desktop: SingleInstance,
    store: Option<Store>,
    next_local_sync: u64,
}
pub(crate) fn focus(id: &'static str) -> Task<Msg> {
    iced::advanced::widget::operate(enzui_core::focus::focus_and_reveal_id(
        iced::advanced::widget::Id::new(id),
    ))
}
fn notify() -> Task<Msg> {
    let localizer = crate::i18n::from_environment();
    let _ = std::thread::Builder::new()
        .name("clock-notification".into())
        .spawn(move || {
            localizer.scope(|| {
                if std::path::Path::new("/.flatpak-info").exists() {
                    let _ = std::process::Command::new("/usr/bin/gdbus")
                        .args([
                            "call",
                            "--session",
                            "--dest",
                            "org.freedesktop.portal.Desktop",
                            "--object-path",
                            "/org/freedesktop/portal/desktop",
                            "--method",
                            "org.freedesktop.portal.Notification.AddNotification",
                            "countdown",
                            &format!(
                                "{{'title': <'{}'>, 'body': <'{}'>, 'priority': <'urgent'>}}",
                                crate::i18n::variant_string("Timer finished"),
                                crate::i18n::variant_string("Time’s up.")
                            ),
                        ])
                        .output();
                    return;
                }
                let _ = std::process::Command::new("/usr/bin/notify-send")
                    .args([
                        "--app-name=Clock",
                        "--urgency=critical",
                        "--icon=dev.enzim.Clock",
                        "--hint=string:sound-name:alarm-clock-elapsed",
                        &crate::i18n::tr("Timer finished"),
                        &crate::i18n::tr("Time’s up."),
                    ])
                    .status();
            })
        });
    iced::window::latest().then(|id| {
        id.map_or_else(Task::none, |id| {
            iced::window::request_user_attention(id, Some(iced::window::UserAttention::Critical))
        })
    })
}
impl Clock {
    pub fn new(
        desktop: SingleInstance,
        dark: Option<bool>,
        reduced: bool,
        local: bool,
    ) -> (Self, Task<Msg>) {
        let path = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .map(|x| x.join("enzim-clock/state.json"));
        let (mut app, t) = Self::from_path(
            desktop,
            dark,
            reduced,
            Sample::now(),
            TimeZone::system(),
            path,
        );
        if app.timer.phase == Phase::Done {
            app.tab = 2;
            app.save()
        }
        let services = app.connect_local(local);
        (app, Task::batch([t, services]))
    }
    /// Continues in a first window. Only a window can ask for the desktop's
    /// light or dark mode, so the theme is read again.
    pub fn present(mut self) -> (Self, Task<Msg>) {
        let (themes, task) = ThemeIntegration::boot();
        self.themes = themes;
        (self, task.map(|e| Msg::Theme(Box::new(e))))
    }
    pub fn from_path(
        desktop: SingleInstance,
        dark: Option<bool>,
        reduced: bool,
        now: Sample,
        local: TimeZone,
        path: Option<PathBuf>,
    ) -> (Self, Task<Msg>) {
        let (mut themes, task) = ThemeIntegration::boot();
        if let Some(dark) = dark {
            themes.set_mode_override(Some(if dark {
                enzui_theme::EnzThemeMode::Dark
            } else {
                enzui_theme::EnzThemeMode::Light
            }));
        }
        let (store, saved) = match path.and_then(|p| Store::open(p).ok()) {
            Some((store, data)) => (Some(store), data),
            None => (None, None),
        };
        let (watch, timer) = saved.as_ref().map(|s| s.restore(now)).unwrap_or_default();
        let draft = fields(timer.duration);
        let local_id = zones::local_id(&local);
        let mut defaults: Vec<_> = [
            "America/New_York",
            "Europe/London",
            "Asia/Tokyo",
            "Australia/Sydney",
            "Europe/Paris",
        ]
        .iter()
        .filter(|&&z| local_id != Some(z))
        .take(4)
        .map(|s| s.to_string())
        .collect();
        if let Some(s) = &saved {
            defaults.clone_from(&s.zones)
        }
        (
            Self {
                themes,
                alarms: Default::default(),
                local_services: Default::default(),
                window: DEFAULT_SIZE,
                desktop,
                about_open: false,
                menu: false,
                sheet: Sheet::Main,
                query: String::new(),
                tab: 0,
                now,
                local,
                zones: defaults,
                twelve: saved
                    .as_ref()
                    .map_or_else(crate::i18n::twelve_hours, |s| s.twelve),
                reduced: saved.as_ref().is_some_and(|s| s.reduce),
                forced_reduce: reduced,
                timer,
                watch,
                draft,
                warn: None,
                store_warning: store.is_none(),
                store,
                flash: None,
                next_local_sync: now.ms + 60_000,
            },
            task.map(|e| Msg::Theme(Box::new(e))),
        )
    }
    pub fn theme(&self) -> iced::Theme {
        self.themes.iced_theme()
    }
    pub fn reduce(&self) -> bool {
        self.forced_reduce || self.reduced || self.themes.theme().motion.reduced_motion
    }
    #[cfg(test)]
    pub fn freeze_zone(&mut self) {
        self.next_local_sync = u64::MAX
    }
    /// Redraw demand only. Expiry stays armed independently of the visible page.
    pub fn cadence(&self) -> Option<u64> {
        if self.sheet != Sheet::Main || self.window.width <= 0. || self.window.height <= 0. {
            return None;
        }
        let reduced = self.reduce();
        if self.flash.is_some() && !reduced && matches!(self.tab, 1 | 2) {
            return Some(33);
        }
        match self.tab {
            0 => Some(1000), // real second hand, even in reduced motion
            1 if self.watch.counter.running() => Some(if reduced { 100 } else { 33 }),
            2 if self.timer.phase == Phase::Running => Some(if reduced {
                1000
            } else {
                crate::wake::arc_period(self.timer.duration)
            }),
            _ => None,
        }
    }
    pub(crate) fn deadline(&self) -> Option<u64> {
        (self.timer.phase == Phase::Running).then(|| {
            self.now
                .ms
                .saturating_add(self.timer.remaining(self.now.ms))
        })
    }
    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            self.themes.subscription().map(|e| Msg::Theme(Box::new(e))),
            self.local_services.subscriptions(),
            self.desktop.subscription(|_| Msg::Activate),
            iced::event::listen_with(events),
            crate::wake::ticks(self.cadence(), self.deadline()),
            if self.local_services.enabled() {
                crate::alarms::subscription(self)
            } else {
                Subscription::none()
            },
        ])
    }
    pub fn snapshot(&self) -> Saved {
        Saved {
            version: 1,
            zones: self.zones.clone(),
            twelve: self.twelve,
            reduce: self.reduced,
            saved_at: self.now.utc.as_millisecond(),
            active: self.watch.counter.running(),
            watch_ms: self.watch.counter.read(self.now.ms),
            laps: self.watch.laps.clone(),
            timer_ms: self
                .timer
                .elapsed
                .read(self.now.ms)
                .min(self.timer.duration),
            duration: self.timer.duration,
            phase: self.timer.phase,
        }
    }
    pub(crate) fn save(&mut self) {
        if let Some(store) = &self.store {
            self.store_warning = store.write(&self.snapshot()).is_err()
        }
    }
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        let now = Sample::now();
        let rings = self.alarms.rings_timer();
        let (task, alert) = self.dispatch(msg, now);
        self.hand_over_timer(now);
        if alert && !rings {
            Task::batch([task, notify()])
        } else {
            task
        }
    }
    pub(crate) fn apply(&mut self, msg: Msg, now: Sample) -> (Task<Msg>, bool) {
        self.now = now;
        if now.ms >= self.next_local_sync
            && (self.tab != 1 || matches!(msg, Msg::Tab(_) | Msg::Search | Msg::Key(..)))
        {
            self.next_local_sync = now.ms + 60_000;
            self.local = TimeZone::system();
        }
        if self.flash.is_some_and(|t| now.ms.saturating_sub(t) >= 500) || self.reduce() {
            self.flash = None
        }
        let done = self.timer.advance(now.ms);
        if done {
            if self.tab == 2 && self.sheet == Sheet::Main && !self.reduce() {
                self.flash = Some(now.ms);
            }
            self.save()
        }
        match msg {
            Msg::Center(generation, event) => {
                self.center(generation, *event);
                return (Task::none(), done);
            }
            Msg::CenterDeadline(generation) => {
                self.center_deadline(generation);
                return (Task::none(), done);
            }
            Msg::LocalRefresh | Msg::ActivityClosed => return (Task::none(), done),
            _ => {}
        }
        let msg = match msg {
            Msg::Key(..) if self.about_open => return (Task::none(), done),
            Msg::Key(key, ctrl) => match self.dispatch_key(key, ctrl) {
                Some(action) => action,
                None => return (Task::none(), done),
            },
            other => other,
        };
        // Ignore stale timer controls at expiry, not unrelated shortcuts.
        if done && matches!(msg, Msg::TimerToggle | Msg::Reset | Msg::Minute) {
            return (Task::none(), true);
        }
        let mut task = Task::none();
        let mut persist = false;
        if !matches!(msg, Msg::Menu | Msg::Theme(_) | Msg::Tick | Msg::Resize(_)) {
            self.menu = false
        }
        match msg {
            Msg::Tick | Msg::HideMenu => {}
            Msg::Resize(s) => self.window = s,
            Msg::Theme(e) => task = self.themes.update(*e).map(|e| Msg::Theme(Box::new(e))),
            Msg::Window(WindowCommand::Close) | Msg::Close
                if self.timer.phase == Phase::Running && !self.alarms.rings_timer() =>
            {
                self.save();
                task = iced::window::latest()
                    .then(|id| id.map_or_else(Task::none, |id| iced::window::minimize(id, true)));
            }
            Msg::Window(WindowCommand::Close) | Msg::Close => {
                self.save();
                task = iced::exit()
            }
            Msg::Activate => task = self.desktop.drain(None).1,
            Msg::Window(c) => {
                task = iced::window::latest()
                    .then(move |id| id.map_or_else(Task::none, |id| c.into_task(id)))
            }
            Msg::AppAbout(event) => {
                self.menu = false;
                return (event.update(&mut self.about_open), done);
            }
            Msg::Menu => self.menu = !self.menu,
            Msg::Twelve => {
                self.twelve = !self.twelve;
                persist = true
            }
            Msg::Reduce => {
                self.reduced = !self.reduced;
                self.flash = None;
                persist = true
            }
            Msg::Help => {
                self.sheet = Sheet::Help;
                task = focus(crate::view::HELP_DONE)
            }
            Msg::Alarm(msg) => task = self.alarm(msg),
            Msg::Tab(tab) if self.tabs().contains(&tab) => {
                self.tab = tab;
                self.sheet = Sheet::Main;
                self.warn = if tab == 2 && self.timer.phase == Phase::Ready {
                    duration(&self.draft).err()
                } else {
                    None
                };
                self.flash = None
            }
            Msg::Back if self.sheet == Sheet::Alarm => task = self.close_alarm(),
            Msg::Back => {
                self.sheet = Sheet::Main;
                self.warn = if self.tab == 2 && self.timer.phase == Phase::Ready {
                    duration(&self.draft).err()
                } else {
                    None
                };
                task = focus(match self.tab {
                    0 => "add-city",
                    crate::alarms::TAB => "add-alarm",
                    _ => "primary",
                })
            }
            Msg::Edit if self.tab == 0 => {
                self.sheet = Sheet::Edit;
                task = focus("done")
            }
            Msg::Search => {
                self.tab = 0;
                self.sheet = Sheet::Search;
                self.query.clear();
                self.warn = None;
                task = focus("query")
            }
            Msg::Query(s) if self.sheet == Sheet::Search => {
                self.query = s.chars().take(64).collect();
                self.warn = None;
                task = scroll_start("places")
            }
            Msg::CommitCity if self.sheet == Sheet::Search => {
                let places = zones::results(&self.query);
                if let Some(p) = zones::commit_target(&self.query, &places) {
                    let (t, _) = self.dispatch(Msg::Add(p.id.clone()), now);
                    task = t
                } else if !places.is_empty() && !zones::normalize(&self.query).is_empty() {
                    self.warn = Some(crate::i18n::tr("Choose a city below or keep typing."))
                }
            }
            Msg::Add(id) if self.sheet == Sheet::Search => {
                if self.zones.len() >= MAX_ZONES {
                    self.warn = Some(crate::i18n::tr(
                        "Remove a city first. You can keep up to 32.",
                    ))
                } else if self.zones.contains(&id)
                    || zones::local_id(&self.local) == Some(id.as_str())
                {
                    self.warn = Some(crate::i18n::tr("That time zone is already shown."))
                } else if zones::results(&self.query).iter().any(|p| p.id == id) {
                    self.zones.insert(0, id);
                    self.sheet = Sheet::Main;
                    self.warn = None;
                    persist = true;
                    task = Task::batch([scroll_start("cities"), focus("add-city")]);
                }
            }
            Msg::Remove(id) if self.sheet == Sheet::Edit => {
                self.zones.retain(|z| *z != id);
                persist = true;
                if self.zones.is_empty() {
                    self.sheet = Sheet::Main;
                    task = focus("add-city")
                }
            }
            Msg::Shift(id, delta) if self.sheet == Sheet::Edit && matches!(delta, -1 | 1) => {
                if let Some(i) = self.zones.iter().position(|z| *z == id)
                    && let Some(j) = i.checked_add_signed(delta as isize)
                    && j < self.zones.len()
                {
                    self.zones.swap(i, j);
                    persist = true;
                }
            }
            Msg::WatchToggle if self.tab == 1 => {
                self.watch.counter.toggle(now.ms);
                persist = true
            }
            Msg::Lap if self.tab == 1 => {
                if self.watch.lap(now.ms) {
                    self.flash = Some(now.ms);
                    persist = true;
                    task = scroll_start("laps")
                }
            }
            Msg::WatchReset if self.tab == 1 => {
                self.watch.reset();
                persist = true
            }
            Msg::Field(i, s) if i < 3 && self.timer.phase == Phase::Ready => {
                self.draft[i] = s.chars().take(8).collect();
                self.warn = duration(&self.draft).err();
            }
            Msg::Preset(ms)
                if self.timer.phase == Phase::Ready
                    && (1000..=MAX_MS).contains(&ms)
                    && ms.is_multiple_of(1000) =>
            {
                self.draft = fields(ms);
                self.warn = None;
                self.timer = Timer::new(ms);
                persist = true
            }
            Msg::TimerToggle if self.tab == 2 => {
                if self.timer.phase == Phase::Ready {
                    match duration(&self.draft) {
                        Ok(ms) => {
                            self.timer = Timer::new(ms);
                            self.draft = fields(ms);
                            self.warn = None
                        }
                        Err(e) => {
                            self.warn = Some(e);
                            return (Task::none(), done);
                        }
                    }
                }
                self.timer.toggle(now.ms);
                self.flash = None;
                persist = true;
            }
            Msg::Minute if self.tab == 2 => {
                self.timer.add_minute();
                persist = true
            }
            Msg::Reset => {
                self.timer.reset();
                self.draft = fields(self.timer.duration);
                self.warn = None;
                self.flash = None;
                persist = true
            }
            _ => {}
        }
        if persist {
            self.save()
        }
        (task, done)
    }
    pub fn dispatch_key(&self, key: Key, ctrl: bool) -> Option<Msg> {
        let k = key.as_ref();
        if self.menu {
            return matches!(k, Key::Named(Named::Escape)).then_some(Msg::HideMenu);
        }
        if ctrl {
            return match k {
                Key::Character(key @ ("1" | "2" | "3" | "4")) => {
                    let index = usize::from(key.as_bytes()[0] - b'1');
                    self.tabs().get(index).copied().map(Msg::Tab)
                }
                Key::Character("n" | "f") => Some(Msg::Search),
                Key::Character("/") => Some(Msg::Help),
                Key::Character("q") => Some(Msg::Close),
                _ => None,
            };
        }
        if self.sheet != Sheet::Main {
            return matches!(k, Key::Named(Named::Escape)).then_some(Msg::Back);
        }
        match (self.tab, k) {
            (1, Key::Named(Named::Space)) => Some(Msg::WatchToggle),
            (1, Key::Character("l")) => Some(Msg::Lap),
            (1, Key::Character("r")) if !self.watch.counter.running() => Some(Msg::WatchReset),
            (2, Key::Named(Named::Space)) => Some(Msg::TimerToggle),
            (2, Key::Character("r")) if self.timer.phase != Phase::Running => Some(Msg::Reset),
            _ => None,
        }
    }
}
fn scroll_start(id: &'static str) -> Task<Msg> {
    iced::widget::operation::snap_to(
        iced::advanced::widget::Id::new(id),
        iced::widget::scrollable::RelativeOffset { x: 0., y: 0. },
        iced::widget::operation::Animation::Instant,
    )
}
fn events(event: iced::Event, status: iced::event::Status, _: iced::window::Id) -> Option<Msg> {
    match event {
        iced::Event::Window(iced::window::Event::Focused) => Some(Msg::LocalRefresh),
        iced::Event::Window(iced::window::Event::Resized(size)) => Some(Msg::Resize(size)),
        iced::Event::Window(iced::window::Event::CloseRequested) => Some(Msg::Close),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        }) if !modifiers.alt()
            && !modifiers.logo()
            && (status == iced::event::Status::Ignored || modifiers.control()) =>
        {
            Some(Msg::Key(key, modifiers.control()))
        }
        _ => None,
    }
}
