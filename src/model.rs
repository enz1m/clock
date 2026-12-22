//! Use CLOCK_BOOTTIME for durations (including suspend) and UTC for civil time and restarts.
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const MAX_MS: u64 = 359_999_000; // 99:59:59
pub const MAX_LAPS: usize = 500;
pub const MAX_ZONES: usize = 32;
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub ms: u64,
    pub utc: Timestamp,
}
impl Sample {
    pub fn now() -> Self {
        let t = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
        Self {
            ms: Duration::new(t.tv_sec as u64, t.tv_nsec as u32).as_millis() as u64,
            utc: Timestamp::now(),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Counter {
    pub base: u64,
    pub since: Option<u64>,
}
impl Counter {
    pub fn read(&self, t: u64) -> u64 {
        self.base
            .saturating_add(self.since.map_or(0, |from| t.saturating_sub(from)))
    }
    pub fn toggle(&mut self, t: u64) {
        if self.since.is_none() {
            self.since = Some(t)
        } else {
            self.base = self.read(t);
            self.since = None
        }
    }
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
}
#[derive(Default, Debug)]
pub struct Watch {
    pub counter: Counter,
    pub laps: Vec<u64>,
}
impl Watch {
    pub fn lap(&mut self, t: u64) -> bool {
        let now = self.counter.read(t);
        if !self.counter.running()
            || self.laps.len() >= MAX_LAPS
            || now <= self.laps.last().copied().unwrap_or(0)
        {
            return false;
        }
        self.laps.push(now);
        true
    }
    pub fn split(&self, i: usize) -> u64 {
        self.laps[i] - if i == 0 { 0 } else { self.laps[i - 1] }
    }
    pub fn reset(&mut self) {
        if !self.counter.running() {
            *self = Watch::default()
        }
    }
}
#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Ready,
    Running,
    Paused,
    Done,
}

#[derive(Debug)]
pub struct Timer {
    pub duration: u64,
    pub elapsed: Counter,
    pub phase: Phase,
}
impl Default for Timer {
    fn default() -> Self {
        Self::new(300_000)
    }
}
impl Timer {
    pub fn new(duration: u64) -> Self {
        Self {
            duration,
            elapsed: Counter::default(),
            phase: Phase::Ready,
        }
    }
    pub fn remaining(&self, t: u64) -> u64 {
        self.duration.saturating_sub(self.elapsed.read(t))
    }
    /// Idempotent completion edge, including a late pause or a delayed frame.
    pub fn advance(&mut self, t: u64) -> bool {
        if self.phase == Phase::Running && self.remaining(t) == 0 {
            self.elapsed = Counter {
                base: self.duration,
                since: None,
            };
            self.phase = Phase::Done;
            return true;
        }
        false
    }
    pub fn toggle(&mut self, t: u64) {
        if self.advance(t) {
            return;
        }
        if self.phase == Phase::Done {
            self.reset()
        }
        self.elapsed.toggle(t);
        self.phase = if self.elapsed.running() {
            Phase::Running
        } else {
            Phase::Paused
        };
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.duration)
    }
    /// Runs with `left` to go. More time than there was makes the timer longer.
    pub fn set_remaining(&mut self, left: u64, t: u64) {
        let elapsed = if self.phase == Phase::Running {
            self.elapsed.read(t)
        } else {
            self.duration.saturating_sub(left)
        };
        // Durations are whole seconds.
        let whole = (elapsed + left + 500) / 1000 * 1000;
        self.duration = self.duration.max(whole).min(MAX_MS);
        self.elapsed = Counter {
            base: self.duration.saturating_sub(left),
            since: Some(t),
        };
        self.phase = Phase::Running;
    }
    pub fn add_minute(&mut self) {
        if matches!(self.phase, Phase::Running | Phase::Paused) && self.duration <= MAX_MS - 60_000
        {
            self.duration += 60_000
        }
    }
}
/// The editor has three fields; a temporarily blank field is zero.
pub fn duration(draft: &[String; 3]) -> Result<u64, String> {
    let mut v = 0;
    for (i, s) in draft.iter().enumerate() {
        if !s.as_bytes().iter().all(u8::is_ascii_digit) || s.len() > 2 {
            return Err(crate::i18n::tr("Use up to two digits per field."));
        }
        let value = if s.is_empty() {
            0
        } else {
            s.parse::<u64>()
                .map_err(|_| crate::i18n::tr("Enter a number."))?
        };
        if i > 0 && value > 59 {
            return Err(crate::i18n::tr("Minutes and seconds must be 0–59."));
        }
        v = v * 60 + value;
    }
    if v == 0 {
        return Err(crate::i18n::tr("Set at least one second."));
    }
    Ok(v * 1000)
}
pub fn fields(duration: u64) -> [String; 3] {
    let v = duration / 1000;
    [v / 3600, v / 60 % 60, v % 60].map(|x| format!("{x:02}"))
}
pub fn fmt(ms: u64, subseconds: bool) -> String {
    let v = if subseconds {
        ms / 1000
    } else {
        ms.div_ceil(1000)
    };
    let mut out = if v >= 3600 {
        format!("{:02}:{:02}:{:02}", v / 3600, v / 60 % 60, v % 60)
    } else {
        format!("{:02}:{:02}", v / 60, v % 60)
    };
    if subseconds {
        out.push_str(&format!(".{:02}", ms / 10 % 100))
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Saved {
    pub version: u8,
    pub zones: Vec<String>,
    pub twelve: bool,
    pub reduce: bool,
    pub saved_at: i64,
    pub watch_ms: u64,
    pub active: bool,
    pub laps: Vec<u64>,
    pub duration: u64,
    pub timer_ms: u64,
    pub phase: Phase,
}
impl Saved {
    pub fn check(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.version == 1
            && Timestamp::from_millisecond(self.saved_at).is_ok()
            && self.zones.len() <= MAX_ZONES
            && self
                .zones
                .iter()
                .all(|z| z.len() <= 100 && ids.insert(z) && crate::zones::known(z))
            && self.laps.len() <= MAX_LAPS
            && self.laps.windows(2).all(|p| p[0] < p[1])
            && self.laps.first().is_none_or(|n| *n > 0)
            && self.laps.last().is_none_or(|n| *n <= self.watch_ms)
            && self.watch_ms <= 315_576_000_000
            && (1000..=MAX_MS).contains(&self.duration)
            && self.duration.is_multiple_of(1000)
            && match self.phase {
                Phase::Ready => self.timer_ms == 0,
                Phase::Done => self.timer_ms == self.duration,
                Phase::Paused | Phase::Running => self.timer_ms < self.duration,
            }
    }
    pub fn restore(&self, now: Sample) -> (Watch, Timer) {
        let away = now
            .utc
            .as_millisecond()
            .saturating_sub(self.saved_at)
            .max(0) as u64;
        let counter = |base: u64, run: bool| Counter {
            base: if run {
                base.saturating_add(away).min(315_576_000_000)
            } else {
                base
            },
            since: run.then_some(now.ms),
        };
        let mut timer = Timer {
            duration: self.duration,
            elapsed: counter(self.timer_ms, self.phase == Phase::Running),
            phase: self.phase,
        };
        timer.advance(now.ms);
        (
            Watch {
                counter: counter(self.watch_ms, self.active),
                laps: self.laps.clone(),
            },
            timer,
        )
    }
}
