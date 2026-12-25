//! The desktop keeps the alarms and rings them, also while Clock is closed. This is the client.
use crate::{
    app::{Clock, Msg, Sheet, focus},
    i18n::tr,
    model::{Phase, Sample, fields},
};
use enzui_core::time_of_day::{HourCycle, TimeFormat, TimeOfDay};
use enzui_widgets::time_field::TimeFieldEvent;
use iced::{
    Subscription, Task,
    futures::{SinkExt, StreamExt, channel::mpsc::Sender},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;

const SERVICE: &str = "dev.enzim.Alarms1";
const PATH: &str = "/dev/enzim/Alarms1";
/// The page's place in `Clock::tab`.
pub const TAB: usize = 3;
pub const MAX_ALARMS: usize = 64;
const MAX_LABEL: usize = 64;
/// How far the desktop's timer may be from this one before it was changed there.
const DRIFT: u64 = 1500;
/// Sounds the desktop knows, and their names.
pub const SOUNDS: [(&str, &str); 4] = [
    ("alarm", "Alarm"),
    ("ringtone", "Ringtone"),
    ("bell", "Bell"),
    ("chime", "Chime"),
];

/// Bit 0 of `days` is Monday; without days the alarm rings once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, zbus::zvariant::Type)]
pub struct Alarm {
    pub id: u32,
    pub hour: u8,
    pub minute: u8,
    pub days: u8,
    pub label: String,
    pub sound: String,
    pub enabled: bool,
}
impl Alarm {
    pub fn time(&self) -> TimeOfDay {
        TimeOfDay::hm(self.hour.into(), self.minute.into()).unwrap_or(TimeOfDay::MIDNIGHT)
    }
}
/// An alarm, when it rings next in milliseconds since the epoch and whether that is a snooze.
pub type Listed = (Alarm, i64, bool);

#[derive(Clone, Debug)]
pub enum Event {
    Connected(mpsc::UnboundedSender<Command>),
    List(Vec<Listed>, bool, Option<Held>),
    /// This desktop does not ring alarms.
    Unavailable,
    Failed,
}
/// The milliseconds left on the desktop's timer, once it knew of so many of ours.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub left: u64,
    pub after: u32,
}
#[derive(Debug)]
pub enum Command {
    Refresh,
    Set(Alarm),
    Remove(u32),
    Timer(u64),
    Preview(&'static str),
}
#[derive(Clone, Debug)]
pub enum AlarmMsg {
    Desktop(Event),
    Refresh,
    New,
    Open(u32),
    Toggle(u32, bool),
    Time(TimeFieldEvent),
    Day(usize),
    Label(String),
    Sound(usize),
    Save,
    Delete,
}

pub struct Draft {
    pub alarm: Alarm,
    pub time: String,
    pub refused: bool,
}
#[derive(Default)]
pub struct Alarms {
    pub list: Option<Vec<Listed>>,
    pub muted: bool,
    pub failed: bool,
    pub draft: Option<Draft>,
    /// The end of the timer that the desktop will ring.
    handed: Option<u64>,
    /// How many times a timer was handed over.
    sent: u32,
    /// The desktop has been heard from since Clock started.
    known: bool,
    commands: Option<mpsc::UnboundedSender<Command>>,
}
impl Alarms {
    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }
    fn hand_over(&mut self, left: u64) {
        if let Some(commands) = &self.commands
            && commands.send(Command::Timer(left)).is_ok()
        {
            self.sent += 1;
        }
    }
    pub fn any_on(&self) -> bool {
        self.list
            .iter()
            .flatten()
            .any(|(alarm, _, _)| alarm.enabled)
    }
    /// Whether the desktop has said what it holds, or that it holds nothing.
    pub fn answered(&self) -> bool {
        self.list.is_some() || self.known
    }
    pub fn rings_timer(&self) -> bool {
        self.list.is_some() && self.handed.is_some()
    }
}

async fn follow(output: &mut Sender<Event>) -> zbus::Result<()> {
    let connection = zbus::Connection::session().await?;
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, SERVICE)])
        .await?;
    let proxy = zbus::Proxy::new(&connection, SERVICE, PATH, SERVICE).await?;
    let mut changes = proxy.receive_signal("Changed").await?;
    let mut present = bus.name_has_owner(SERVICE.try_into()?).await?;
    let (sender, mut commands) = mpsc::unbounded_channel();
    let mut after = 0;
    let _ = output.send(Event::Connected(sender)).await;
    loop {
        let event = if !present {
            Event::Unavailable
        } else {
            match proxy.call::<_, _, (Vec<Listed>, bool)>("List", &()).await {
                Ok((alarms, muted)) => {
                    // An older desktop does not tell.
                    let left = proxy.call::<_, _, u64>("Timer", &()).await.ok();
                    Event::List(alarms, muted, left.map(|left| Held { left, after }))
                }
                Err(_) => Event::Unavailable,
            }
        };
        let _ = output.send(event).await;
        tokio::select! {
            Some(change) = owners.next() => {
                present = change.args().is_ok_and(|args| args.new_owner().is_some());
            }
            Some(_) = changes.next() => {}
            Some(command) = commands.recv() => {
                let result = match command {
                    Command::Refresh => Ok(()),
                    Command::Set(alarm) => proxy.call::<_, _, u32>("Set", &(alarm,)).await.map(drop),
                    Command::Remove(id) => proxy.call("Remove", &(id,)).await,
                    Command::Timer(left) => {
                        after += 1;
                        proxy.call("SetTimer", &(left,)).await
                    }
                    Command::Preview(sound) => proxy.call("Preview", &(sound,)).await,
                };
                if result.is_err() {
                    let _ = output.send(Event::Failed).await;
                }
            }
            else => return Ok(()),
        }
    }
}

pub fn subscription(clock: &Clock) -> Subscription<Msg> {
    let desktop = Subscription::run(|| {
        iced::stream::channel(8, async |mut output| {
            let _ = follow(&mut output).await;
            let _ = output.send(Event::Unavailable).await;
        })
    })
    .map(|event| Msg::Alarm(AlarmMsg::Desktop(event)));
    // The page says when the sound is muted, which sends no signal.
    let watching = clock.tab == TAB && clock.sheet == Sheet::Main && clock.alarms.any_on();
    if watching {
        let ticks = iced::time::every(Duration::from_secs(5));
        Subscription::batch([desktop, ticks.map(|_| Msg::Alarm(AlarmMsg::Refresh))])
    } else {
        desktop
    }
}

impl Clock {
    /// The pages in their order on screen.
    pub fn tabs(&self) -> &'static [usize] {
        if self.alarms.list.is_some() {
            &[0, TAB, 1, 2]
        } else {
            &[0, 1, 2]
        }
    }
    pub fn time_format(&self) -> TimeFormat {
        if self.twelve {
            TimeFormat::new(HourCycle::H12).with_day_period_labels(
                enzui_core::time_of_day::DayPeriodLabels::new(tr("AM"), tr("PM")),
            )
        } else {
            TimeFormat::new(HourCycle::H23)
        }
    }
    /// Lets the desktop ring the running timer, also when Clock is closed.
    pub(crate) fn hand_over_timer(&mut self, now: Sample) {
        if self.alarms.list.is_none() {
            return;
        }
        match self.timer.phase {
            Phase::Running => {
                let end = now.ms.saturating_add(self.timer.remaining(now.ms));
                if self.alarms.handed != Some(end) {
                    self.alarms.handed = Some(end);
                    self.alarms.hand_over(end - now.ms);
                }
            }
            // It may still be ringing.
            Phase::Done => {
                self.alarms.handed.get_or_insert(0);
            }
            Phase::Ready | Phase::Paused => {
                if self.alarms.handed.take().is_some() {
                    self.alarms.hand_over(0);
                }
            }
        }
    }
    /// Follows a timer that was stopped or given more time on the desktop.
    fn follow_timer(&mut self, held: Held, now: Sample) {
        let known = std::mem::replace(&mut self.alarms.known, true);
        let ours = self.alarms.handed.is_some() || !known;
        if held.after != self.alarms.sent || !ours {
            return;
        }
        let remaining = self.timer.remaining(now.ms);
        match self.timer.phase {
            Phase::Running if held.left == 0 => {
                // Both end at the same time, and this one does so by itself.
                if remaining <= DRIFT {
                    return;
                }
                self.timer.reset();
                self.alarms.handed = None;
            }
            Phase::Running | Phase::Done if held.left > 0 => {
                if self.timer.phase == Phase::Done || remaining.abs_diff(held.left) > DRIFT {
                    self.timer.set_remaining(held.left, now.ms);
                }
                self.alarms.handed = Some(now.ms + self.timer.remaining(now.ms));
            }
            _ => return,
        }
        self.draft = fields(self.timer.duration);
        self.flash = None;
        self.save();
    }
    fn edit_alarm(&mut self, alarm: Alarm) -> Task<Msg> {
        self.alarms.failed = false;
        self.alarms.draft = Some(Draft {
            time: self.time_format().format(alarm.time()),
            alarm,
            refused: false,
        });
        self.sheet = Sheet::Alarm;
        focus("alarm-time")
    }
    pub(crate) fn close_alarm(&mut self) -> Task<Msg> {
        self.alarms.draft = None;
        self.alarms.send(Command::Preview(""));
        self.sheet = Sheet::Main;
        focus("add-alarm")
    }
    pub(crate) fn alarm(&mut self, msg: AlarmMsg) -> Task<Msg> {
        let format = self.time_format();
        match msg {
            // The window follows the desktop anew after a start without one.
            AlarmMsg::Desktop(Event::Connected(commands)) => {
                self.alarms.commands = Some(commands);
                self.alarms.sent = 0;
                self.alarms.known = false;
            }
            AlarmMsg::Desktop(Event::List(mut list, muted, held)) => {
                list.sort_by_key(|(alarm, _, _)| (alarm.hour, alarm.minute, alarm.id));
                self.alarms.list = Some(list);
                self.alarms.muted = muted;
                if let Some(held) = held {
                    self.follow_timer(held, self.now);
                }
            }
            AlarmMsg::Desktop(Event::Unavailable) => {
                self.alarms.list = None;
                self.alarms.handed = None;
                self.alarms.known = true;
                if self.tab == TAB {
                    self.tab = 0;
                    self.sheet = Sheet::Main;
                    self.alarms.draft = None;
                }
            }
            AlarmMsg::Desktop(Event::Failed) => self.alarms.failed = true,
            AlarmMsg::Refresh => self.alarms.send(Command::Refresh),
            AlarmMsg::New => {
                if self
                    .alarms
                    .list
                    .as_ref()
                    .is_some_and(|l| l.len() < MAX_ALARMS)
                {
                    return self.edit_alarm(Alarm {
                        id: 0,
                        hour: 7,
                        minute: 0,
                        days: 0,
                        label: String::new(),
                        sound: SOUNDS[0].0.into(),
                        enabled: true,
                    });
                }
            }
            AlarmMsg::Open(id) => {
                if let Some(alarm) = self.listed(id) {
                    return self.edit_alarm(alarm);
                }
            }
            AlarmMsg::Toggle(id, enabled) => {
                self.alarms.failed = false;
                if let Some(alarm) = self.listed(id) {
                    self.alarms.send(Command::Set(Alarm { enabled, ..alarm }));
                }
            }
            AlarmMsg::Delete => {
                if let Some(draft) = &self.alarms.draft {
                    self.alarms.send(Command::Remove(draft.alarm.id));
                    return self.close_alarm();
                }
            }
            edit => {
                let Some(draft) = &mut self.alarms.draft else {
                    return Task::none();
                };
                match edit {
                    AlarmMsg::Time(TimeFieldEvent::Drafted(text)) => {
                        draft.time = text;
                        draft.refused = false;
                    }
                    AlarmMsg::Time(TimeFieldEvent::Committed(time)) => {
                        draft.alarm.hour = time.hour() as u8;
                        draft.alarm.minute = time.minute() as u8;
                        draft.time = format.format(draft.alarm.time());
                        draft.refused = false;
                    }
                    AlarmMsg::Time(TimeFieldEvent::Refused(_)) => draft.refused = true,
                    AlarmMsg::Day(day) => draft.alarm.days ^= 1 << (day % 7),
                    AlarmMsg::Label(label) => {
                        draft.alarm.label = label.chars().take(MAX_LABEL).collect();
                    }
                    AlarmMsg::Sound(index) => {
                        if let Some((sound, _)) = SOUNDS.get(index) {
                            draft.alarm.sound = (*sound).into();
                            self.alarms.send(Command::Preview(sound));
                        }
                    }
                    AlarmMsg::Save => {
                        // The field commits its text only when it loses focus.
                        let Ok(time) = format.parse(&draft.time) else {
                            draft.refused = true;
                            return focus("alarm-time");
                        };
                        draft.alarm.hour = time.hour() as u8;
                        draft.alarm.minute = time.minute() as u8;
                        draft.alarm.enabled = true;
                        let alarm = draft.alarm.clone();
                        self.alarms.send(Command::Set(alarm));
                        return self.close_alarm();
                    }
                    _ => {}
                }
            }
        }
        Task::none()
    }
    fn listed(&self, id: u32) -> Option<Alarm> {
        self.alarms
            .list
            .iter()
            .flatten()
            .find(|(alarm, _, _)| alarm.id == id)
            .map(|(alarm, _, _)| alarm.clone())
    }
}
