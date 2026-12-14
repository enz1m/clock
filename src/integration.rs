//! Desktop services are discovered, never started. No discovery on redraw ticks.
use crate::{
    APP_ID, activity,
    app::{Clock, Msg},
    model::*,
};
use enzui_agent::center::{
    AppFunction, AppFunctionRegistry, AppMetadata, CenterCall, CenterFailure, CenterHost,
    CenterOutcome, CenterProvision, CenterTurn, ConnectorEvent, ConsentScope, FunctionRisk,
    FunctionSpec, Uuid, object_schema as object,
};
use iced::{Subscription, Task};
use serde::Deserialize;
use serde_json::json;
use std::{
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
    time::{Duration, SystemTime},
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
struct Start {
    seconds: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    timer_id: String,
    #[serde(default)]
    wait: bool,
}

enum Request {
    Start(Start),
    Status(Status),
}

fn metadata() -> AppMetadata {
    AppMetadata {
        id: APP_ID.into(),
        name: "Clock".into(),
        description: "Countdown timer".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

fn registry() -> AppFunctionRegistry<Request> {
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
        output,FunctionRisk::SensitiveRead,vec![ConsentScope::Once, ConsentScope::Session])
        .supports_cancellation(true).max_result_bytes(512);
    AppFunctionRegistry::from_functions(vec![
        AppFunction::typed(start, Request::Start).expect("start_timer schema"),
        AppFunction::typed(status, Request::Status).expect("timer_status schema"),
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
        };
        host.answer(call, outcome);
        if save {
            self.save()
        }
    }
}

#[cfg(test)]
mod tests;
