//! Desktop services are discovered, never started. No discovery on redraw ticks.
use crate::{
    APP_ID, activity,
    app::{Clock, Msg},
    model::*,
};
use enzui_agent::center::background::{
    BackgroundApp, BackgroundExit, DEFAULT_IDLE_EXIT, Disposition, run as run_background_loop,
};
use enzui_agent::center::task_host::{TaskHost, TaskHostError};
use enzui_agent::center::{
    AppFunction, AppFunctionRegistry, AppMetadata, CenterCall, CenterFailure, CenterHost,
    CenterOutcome, CenterProvision, CenterStatus, CenterTurn, ConnectorEvent, ConsentScope,
    FunctionRisk, FunctionSpec, Uuid, object_schema as object,
};
use iced::{Subscription, Task};
use serde::Deserialize;
use serde_json::json;
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

pub(crate) fn private_socket(path: &Path) -> bool {
    let uid = rustix::process::geteuid().as_raw();
    path.is_absolute()
        && path
            .parent()
            .and_then(|p| p.symlink_metadata().ok())
            .is_some_and(|m| m.is_dir() && m.uid() == uid && m.mode() & 0o7777 == 0o700)
        && path.symlink_metadata().is_ok_and(|m| {
            m.file_type().is_socket() && m.uid() == uid && m.mode() & 0o7777 == 0o600
        })
}

fn provision() -> Option<CenterProvision> {
    let p = CenterProvision::discover(APP_ID)?;
    let key = p.credential_path.symlink_metadata().ok()?;
    (p.credential_path.is_absolute()
        && key.is_file()
        && key.uid() == rustix::process::geteuid().as_raw()
        && key.mode() & 0o7777 == 0o600
        && private_socket(&p.socket_path))
    .then_some(p)
}

pub(crate) fn diagnose() {
    let center = provision().is_some();
    let activity = activity::endpoint().is_some();
    println!("{}", crate::i18n::diagnose(center, activity));
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Start {
    seconds: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Status {
    timer_id: String,
    #[serde(default)]
    wait: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cancel {
    timer_id: String,
}

pub(crate) enum Request {
    Start(Start),
    Status(Status),
    List,
    Cancel(Cancel),
}

pub(crate) fn metadata() -> AppMetadata {
    AppMetadata {
        id: APP_ID.into(),
        name: "Clock".into(),
        description: "Countdown timer".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

pub(crate) fn registry() -> AppFunctionRegistry<Request> {
    let id = json!({"type":"string", "minLength":36, "maxLength":36});
    let output = object(
        json!({
            "timer_id":id, "remaining_ms":{"type":"integer","minimum":0,"maximum":MAX_MS},
            "state":{"type":"string","enum":["running","paused","finished","cancelled"]}
        }),
        &["timer_id", "remaining_ms", "state"],
    );
    let start = FunctionSpec::new("start_timer", "Start a timer",
        "Start a countdown in Clock and return its private timer ID. Never replaces a running or paused timer.",
        object(json!({"seconds":{"type":"integer","minimum":1,"maximum":MAX_MS / 1000}}), &["seconds"]),
        output.clone(), FunctionRisk::Mutating,vec![ConsentScope::Once])
        .max_result_bytes(512);
    let status = FunctionSpec::new("timer_status", "Check a timer",
        "Read your latest Clock timer. With wait=true, return on change or finish if at most 20 seconds remain and the call deadline allows. Otherwise return current state.",
        object(json!({"timer_id":id, "wait":{"type":"boolean"}}), &["timer_id"]),
        output.clone(),FunctionRisk::SensitiveRead,vec![ConsentScope::Once, ConsentScope::Session])
        .supports_cancellation(true).max_result_bytes(512);
    let list = FunctionSpec::new(
        "list_timers",
        "List timers",
        "Lists the current Clock countdown timer (if any) with its timer_id, state, and remaining milliseconds.",
        object(json!({}), &[]),
        object(
            json!({
                "timers": {"type": "array", "items": output}
            }),
            &["timers"],
        ),
        FunctionRisk::SensitiveRead,
        vec![ConsentScope::Once, ConsentScope::Session, ConsentScope::Always],
    )
    .max_result_bytes(1024);
    let cancel = FunctionSpec::new(
        "cancel_timer",
        "Cancel a timer",
        "Cancels and resets the active Clock countdown timer owned by this caller. Pass timer_id from list_timers or start_timer.",
        object(json!({"timer_id": id}), &["timer_id"]),
        object(
            json!({
                "cancelled": {"type": "boolean"},
                "timer_id": {"type": "string"}
            }),
            &["cancelled", "timer_id"],
        ),
        FunctionRisk::Destructive,
        vec![ConsentScope::Once],
    )
    .max_result_bytes(512);
    AppFunctionRegistry::from_functions(vec![
        AppFunction::typed(start, Request::Start).expect("start_timer schema"),
        AppFunction::typed(status, Request::Status).expect("timer_status schema"),
        AppFunction::new(list, |_| Request::List).expect("list_timers schema"),
        AppFunction::typed(cancel, Request::Cancel).expect("cancel_timer schema"),
    ])
    .expect("fixed Clock schema")
}

// Invocation IDs and timer handles must stay out of persistent state.
struct Ticket {
    id: String,
    owner: String,
    terminal: Option<&'static str>,
}
impl Ticket {
    fn result(&self, timer: &Timer, now: u64) -> CenterOutcome {
        let state = self.terminal.unwrap_or(match timer.phase {
            Phase::Running => "running",
            Phase::Paused => "paused",
            Phase::Done => "finished",
            Phase::Ready => "cancelled",
        });
        let left = if matches!(state, "running" | "paused") {
            timer.remaining(now)
        } else {
            0
        };
        Ok(json!({"timer_id": self.id, "remaining_ms":left, "state":state}))
    }
}

#[derive(Default)]
pub(crate) struct Local {
    enabled: bool,
    generation: u64,
    host: Option<Box<CenterHost<Request>>>,
    ticket: Option<Ticket>,
    waiting: Option<CenterCall>,
    activity: activity::Publisher,
}

impl Local {
    fn discover(&mut self) {
        if !cfg!(test)
            && self.enabled
            && self.host.is_none()
            && let Some(provision) = provision()
            && let Ok(host) = CenterHost::spawn(provision, metadata(), registry())
        {
            self.generation = self.generation.wrapping_add(1);
            self.host = Some(Box::new(host));
        }
    }
    fn disconnect(&mut self) {
        self.waiting = None;
        if let Some(host) = self.host.take() {
            host.shutdown();
        }
    }
    pub(crate) fn subscriptions(&self) -> Subscription<Msg> {
        let Some(host) = self.host.as_ref() else {
            return Subscription::none();
        };
        let epoch = self.generation;
        let events = host.subscription(move |e| Msg::Center(epoch, Box::new(e)));
        let Some(deadline) = host.next_deadline() else {
            return events;
        };
        let once = Subscription::run_with(
            (epoch, deadline),
            |&(generation, at): &(u64, SystemTime)| {
                iced::futures::stream::once(async move {
                    async_io::Timer::after(
                        at.duration_since(SystemTime::now()).unwrap_or_default(),
                    )
                    .await;
                    Msg::CenterDeadline(generation)
                })
            },
        );
        Subscription::batch([events, once])
    }
    fn reap(&mut self) {
        if let Some(host) = self.host.as_mut() {
            let _ = host.poll_ended();
            if self
                .waiting
                .as_ref()
                .is_some_and(|call| !host.is_live(call))
            {
                self.waiting = None;
            }
        }
    }
}

impl Clock {
    pub(crate) fn connect_local(&mut self, enabled: bool) -> Task<Msg> {
        self.local_services.enabled = enabled;
        if !enabled {
            return Task::none();
        }
        self.local_services.discover();
        self.publish(true)
    }
    fn publish(&mut self, refresh: bool) -> Task<Msg> {
        let state = activity::State::of(&self.timer, &self.watch, self.now.ms);
        self.local_services.activity.update(state, refresh)
    }

    pub(crate) fn dispatch(&mut self, msg: Msg, now: Sample) -> (Task<Msg>, bool) {
        let enabled = self.local_services.enabled;
        if !enabled {
            return self.apply(msg, now);
        }
        let before = (self.timer.phase, self.timer.duration);
        let watch = (self.watch.counter.since, self.watch.counter.base);
        let reconnect = matches!(msg, Msg::Activate | Msg::LocalRefresh);
        let closing = matches!(
            msg,
            Msg::Close | Msg::Window(enzui_widgets::title_bar_gesture::WindowCommand::Close)
        );
        let (task, done) = self.apply(msg, now);
        if closing && self.timer.phase != Phase::Running {
            self.local_services.disconnect();
            self.local_services.activity = activity::Publisher::default();
            return (task, done);
        }
        if reconnect {
            self.local_services.discover()
        }
        // Compare absolute deadlines, not the changing remaining milliseconds.
        if done || before != (self.timer.phase, self.timer.duration) {
            let local = &mut self.local_services;
            if let Some(ticket) = local.ticket.as_mut() {
                if ticket.terminal.is_none() {
                    if done {
                        ticket.terminal = Some("finished")
                    } else if self.timer.phase == Phase::Ready {
                        ticket.terminal = Some("cancelled")
                    }
                }
                if let (Some(host), Some(call)) = (&mut local.host, local.waiting.take()) {
                    if host.is_live(&call) {
                        host.answer(call, ticket.result(&self.timer, now.ms))
                    } else {
                        let _ = host.poll_ended();
                    }
                }
            }
        }
        if !reconnect
            && !done
            && before == (self.timer.phase, self.timer.duration)
            && watch == (self.watch.counter.since, self.watch.counter.base)
        {
            return (task, done);
        }
        let publisher = self.publish(reconnect);
        (Task::batch([task, publisher]), done)
    }

    pub(crate) fn center_deadline(&mut self, generation: u64) {
        if generation == self.local_services.generation {
            self.local_services.reap()
        }
    }

    pub(crate) fn center(&mut self, generation: u64, event: ConnectorEvent) {
        let local = &mut self.local_services;
        if !local.enabled || generation != local.generation {
            return;
        }
        let Some(host) = local.host.as_mut() else {
            return;
        };
        if matches!(&event, ConnectorEvent::Invoke(_)) && !host.is_available() {
            return;
        }
        let owner = match &event {
            ConnectorEvent::Invoke(inv) => Some(inv.caller.credential_id.clone()),
            _ => None,
        };
        let lost = matches!(
            &event,
            ConnectorEvent::Disconnected { .. } | ConnectorEvent::Stopped { .. }
        );
        let turn = host.receive_with_ends(event).turn;
        if lost {
            local.disconnect();
            return;
        }
        local.reap();
        let (CenterTurn::Call(call, request), Some(owner), Some(host)) =
            (turn, owner, local.host.as_mut())
        else {
            return;
        };
        if !host.is_live(&call) {
            let _ = host.poll_ended();
            return;
        }
        let now = self.now.ms;
        let mut save = false;
        let outcome = match request {
            Request::Start(Start { seconds }) => {
                if !(1..=MAX_MS / 1000).contains(&seconds) {
                    Err(CenterFailure::new(
                        "invalid_arguments",
                        crate::i18n::tr("Expected 1 to 359999 whole seconds."),
                    ))
                } else if self.timer.phase != Phase::Ready
                    || self.draft != fields(self.timer.duration)
                {
                    Err(CenterFailure::new(
                        "busy",
                        crate::i18n::tr("Finish or reset the current timer in Clock first."),
                    ))
                } else if let Ok(id) = Uuid::new_v4() {
                    let ticket = Ticket {
                        id: id.as_str().to_owned(),
                        owner,
                        terminal: None,
                    };
                    self.timer = Timer::new(seconds * 1000);
                    self.timer.toggle(now);
                    self.draft = fields(self.timer.duration);
                    if self.sheet == crate::app::Sheet::Main {
                        self.tab = 2;
                        self.warn = None;
                        self.flash = None
                    }
                    save = true;
                    let result = ticket.result(&self.timer, now);
                    local.ticket = Some(ticket);
                    result
                } else {
                    Err(CenterFailure::new(
                        "unavailable",
                        crate::i18n::tr("Timer identity unavailable."),
                    ))
                }
            }
            Request::Status(Status { timer_id, wait }) => match &local.ticket {
                Some(t) if t.id == timer_id && t.owner == owner => {
                    let left = self.timer.remaining(now);
                    if wait
                        && t.terminal.is_none()
                        && self.timer.phase == Phase::Running
                        && left <= 20_000
                        && local.waiting.is_none()
                        && host.deadline(&call).is_none_or(|d| {
                            d.duration_since(SystemTime::now())
                                .is_ok_and(|budget| budget > Duration::from_millis(left + 500))
                        })
                    {
                        local.waiting = Some(call);
                        return;
                    }
                    t.result(&self.timer, now)
                }
                _ => Err(CenterFailure::new(
                    "not_found",
                    crate::i18n::tr("No matching timer for this caller."),
                )),
            },
            Request::List => {
                let mut timers = Vec::new();
                if let Some(t) = &local.ticket
                    && t.owner == owner
                    && let Ok(val) = t.result(&self.timer, now)
                {
                    timers.push(val);
                } else if local.ticket.is_none()
                    && matches!(self.timer.phase, Phase::Running | Phase::Paused)
                    && let Ok(id) = Uuid::new_v4()
                {
                    let ticket = Ticket {
                        id: id.as_str().to_owned(),
                        owner,
                        terminal: None,
                    };
                    if let Ok(val) = ticket.result(&self.timer, now) {
                        timers.push(val);
                    }
                    local.ticket = Some(ticket);
                }
                Ok(json!({ "timers": timers }))
            }
            Request::Cancel(Cancel { timer_id }) => {
                let matches_ticket = local
                    .ticket
                    .as_ref()
                    .is_some_and(|t| t.id == timer_id && t.owner == owner);
                if !matches_ticket {
                    Err(CenterFailure::new(
                        "not_found",
                        crate::i18n::tr("No matching timer for this caller."),
                    ))
                } else if self.timer.phase == Phase::Ready {
                    Err(CenterFailure::new(
                        "not_found",
                        crate::i18n::tr("No active timer to cancel."),
                    ))
                } else {
                    if let Some(ticket) = local.ticket.as_mut() {
                        ticket.terminal = Some("cancelled");
                    }
                    self.timer = Timer::new(self.timer.duration);
                    self.draft = fields(self.timer.duration);
                    save = true;
                    Ok(json!({ "cancelled": true, "timer_id": timer_id }))
                }
            }
        };
        host.answer(call, outcome);
        if save {
            self.save()
        }
    }
}

#[derive(Clone, Debug)]
enum BgMsg {
    App(Msg),
    TaskRefused,
    #[cfg(test)]
    TestStartAndList,
}

struct Background {
    app: Clock,
    present: bool,
    tasks: Arc<TaskHost<BgMsg>>,
    #[cfg(test)]
    allow_idle_without_host: bool,
    #[cfg(test)]
    test_timers: Option<serde_json::Value>,
}

impl BackgroundApp for Background {
    type Message = BgMsg;

    fn update(&mut self, message: BgMsg) -> Task<BgMsg> {
        match message {
            BgMsg::App(msg) => {
                if matches!(msg, Msg::Activate) {
                    if !self.app.desktop.drain::<()>(None).0.is_empty() {
                        self.present = true;
                    }
                    return Task::none();
                }
                self.app.update(msg).map(BgMsg::App)
            }
            BgMsg::TaskRefused => Task::none(),
            #[cfg(test)]
            BgMsg::TestStartAndList => {
                self.app.timer = Timer::new(150);
                self.app.timer.toggle(self.app.now.ms);
                self.test_timers = Some(serde_json::json!({
                    "running": self.app.timer.phase == Phase::Running,
                    "remaining_ms": self.app.timer.remaining(self.app.now.ms),
                }));
                Task::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<BgMsg> {
        let cadence = (self.app.timer.phase == Phase::Running)
            .then(|| self.app.cadence())
            .flatten();
        Subscription::batch([
            self.app.local_services.subscriptions().map(BgMsg::App),
            self.app
                .desktop
                .subscription(|_| Msg::Activate)
                .map(BgMsg::App),
            crate::wake::ticks(cadence, self.app.deadline()).map(BgMsg::App),
            self.tasks
                .subscription(1, |res| res.unwrap_or(BgMsg::TaskRefused)),
        ])
    }

    fn disposition(&self) -> Disposition {
        if self.present {
            return Disposition::Present;
        }
        let live_calls = self
            .app
            .local_services
            .host
            .as_ref()
            .map_or(0, |h| h.live_calls());
        if live_calls > 0 || self.tasks.has_work() || self.app.timer.phase == Phase::Running {
            return Disposition::Working;
        }
        let Some(host) = self.app.local_services.host.as_ref() else {
            #[cfg(test)]
            if self.allow_idle_without_host {
                return Disposition::Idle;
            }
            return Disposition::Exit;
        };
        match host.status() {
            CenterStatus::Stopped(_) | CenterStatus::Disconnected(_) => Disposition::Exit,
            _ => Disposition::Idle,
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        let deadline = self.app.local_services.host.as_ref()?.next_deadline()?;
        let wait = deadline
            .duration_since(SystemTime::now())
            .unwrap_or_default();
        Some(Instant::now() + wait)
    }

    fn wake(&mut self) -> Task<BgMsg> {
        self.app.local_services.reap();
        Task::none()
    }

    fn refused(&mut self, _error: TaskHostError) -> Task<BgMsg> {
        Task::none()
    }
}

pub(crate) fn run_background(
    instance: enzui_widgets::single_instance::SingleInstance,
) -> Result<Option<Clock>, String> {
    let tasks =
        Arc::new(TaskHost::spawn().map_err(|error| format!("task host did not start: {error}"))?);
    let (app, boot) = Clock::new(instance, None, false, true);
    match run_background_loop(
        Background {
            app,
            present: false,
            tasks: Arc::clone(&tasks),
            #[cfg(test)]
            allow_idle_without_host: false,
            #[cfg(test)]
            test_timers: None,
        },
        boot.map(BgMsg::App),
        &tasks,
        DEFAULT_IDLE_EXIT,
    )
    .map_err(|error| error.to_string())?
    {
        BackgroundExit::Present(bg) => Ok(Some(bg.app)),
        BackgroundExit::Idle(mut bg) | BackgroundExit::Exit(mut bg) => {
            bg.app.local_services.disconnect();
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[test]
fn background_worker_delivers_tasks_and_exits_on_idle() {
    let tasks = Arc::new(TaskHost::spawn().expect("task host"));
    let (app, boot) = Clock::new(
        enzui_widgets::single_instance::SingleInstance::standalone(),
        None,
        false,
        false,
    );
    let check_task = Task::perform(async {}, |()| BgMsg::TestStartAndList);
    let exit = run_background_loop(
        Background {
            app,
            present: false,
            tasks: Arc::clone(&tasks),
            allow_idle_without_host: true,
            test_timers: None,
        },
        Task::batch([boot.map(BgMsg::App), check_task]),
        &tasks,
        std::time::Duration::from_millis(80),
    )
    .expect("background loop");
    let BackgroundExit::Idle(bg) = exit else {
        panic!("expected BackgroundExit::Idle");
    };
    assert_eq!(bg.test_timers.as_ref().expect("started")["running"], true);
    assert_eq!(bg.app.timer.phase, Phase::Done, "background timer must tick to Done");
    assert!(!tasks.has_work());
}
