//! A countdown's end is a deadline, not a reason to repaint every second.
//! A stable (deadline, period) subscription survives unrelated app updates.
//! Linux CLOCK_BOOTTIME includes suspend without waking a sleeping machine.
use crate::{app::Msg, model::Sample};
use async_io::Async;
use iced::{Subscription, futures::stream};
use rustix::time::{
    Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
    timerfd_settime,
};
use std::{io, os::fd::OwnedFd, time::Duration};

/// Aim for ≤0.5 px of arc motion per sample on a 1,040 px circumference.
/// Coarser periods divide a second to align the numeral change.
pub fn arc_period(duration: u64) -> u64 {
    [1000, 500, 250, 200, 125, 100, 50]
        .into_iter()
        .find(|&ms| ms * 2080 <= duration)
        .unwrap_or(33)
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Plan {
    end: u64,
    frame: Option<u64>,
}
impl Plan {
    fn delay(self, now: u64) -> u64 {
        let left = self.end.saturating_sub(now);
        match self.frame {
            Some(step) if left > 0 => (left - 1) % step + 1,
            _ => left,
        }
    }
    fn open(self) -> io::Result<Async<OwnedFd>> {
        let fd = timerfd_create(
            TimerfdClockId::Boottime,
            TimerfdFlags::CLOEXEC | TimerfdFlags::NONBLOCK,
        )?;
        let now = Sample::now().ms;
        let first = now.saturating_add(self.delay(now)).max(1);
        let ts = |ms: u64| Timespec {
            tv_sec: (ms / 1000) as _,
            tv_nsec: ((ms % 1000) * 1_000_000) as _,
        };
        timerfd_settime(
            &fd,
            TimerfdTimerFlags::ABSTIME,
            &Itimerspec {
                it_value: ts(first),
                it_interval: ts(self.frame.unwrap_or(0)),
            },
        )?;
        Async::new_nonblocking(fd)
    }
    async fn wait(self, fd: &mut Option<Async<OwnedFd>>) {
        if let Some(timer) = fd.as_ref() {
            // Reading consumes all missed expirations at once. Never replay
            // frames after a suspend or a busy event loop.
            let event = timer
                .read_with(|fd| {
                    let mut buf = [0u8; 8];
                    rustix::io::read(fd, &mut buf).map_err(io::Error::from)
                })
                .await;
            if matches!(event, Ok(8)) {
                return;
            }
            *fd = None;
        }
        // If timerfd is unavailable, sample BOOTTIME at most a second apart
        // to catch resume. These checks don't emit messages to a hidden view.
        loop {
            let wait = self.delay(Sample::now().ms);
            if wait == 0 {
                return;
            }
            async_io::Timer::after(Duration::from_millis(wait.min(1000))).await;
            if self.frame.is_some() && wait <= 1000 {
                return;
            }
        }
    }
}
pub fn ticks(frame: Option<u64>, end: Option<u64>) -> Subscription<Msg> {
    let Some(end) = end else {
        return frame.map_or_else(Subscription::none, |ms| {
            iced::time::every(Duration::from_millis(ms)).map(|_| Msg::Tick)
        });
    };
    Subscription::run_with(Plan { end, frame }, |plan| {
        let p = *plan;
        // Iced starts the stream on the Tokio executor. Dropping the recipe
        // on a pause, reset, new deadline, mode change or exit closes the fd.
        stream::unfold(
            (false, None, false),
            move |(started, mut fd, finished)| async move {
                if finished {
                    return None;
                }
                if !started {
                    fd = p.open().ok();
                }
                p.wait(&mut fd).await;
                let finished = p.frame.is_none() || Sample::now().ms >= p.end;
                Some((Msg::Tick, (true, fd, finished)))
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::{advanced::subscription::into_recipes, futures::StreamExt};
    #[test]
    fn arc_sampling_and_alignment() {
        assert_eq!(arc_period(15_000), 33);
        assert_eq!(arc_period(300_000), 125);
        assert_eq!(arc_period(3_600_000), 1000);
        for period in [50, 100, 125, 200, 250, 500, 1000] {
            let threshold = period * 2080;
            assert_eq!(arc_period(threshold), period);
            assert!(arc_period(threshold - 1) < period);
        }
        let p = Plan {
            end: 100_000,
            frame: Some(125),
        };
        assert_eq!(p.delay(11), 114);
        assert_eq!(p.delay(99_997), 3);
        assert_eq!(p.delay(99_875), 125);
        assert_eq!(p.delay(100_002), 0);
        assert_eq!(Plan { frame: None, ..p }.delay(15), 99_985);
    }
    #[test]
    fn direct_deadline_once_and_portable_fallback() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let end = Sample::now().ms + 80;
                let recipe = into_recipes(ticks(None, Some(end))).pop().unwrap();
                let mut source = recipe.stream(Box::pin(stream::empty()));
                let event = tokio::time::timeout(Duration::from_secs(3), source.next())
                    .await
                    .unwrap();
                assert!(matches!(event, Some(Msg::Tick)));
                assert!(Sample::now().ms >= end);
                assert!(source.next().await.is_none());
                let p = Plan {
                    end: Sample::now().ms + 25,
                    frame: None,
                };
                p.wait(&mut None).await;
                assert!(Sample::now().ms >= p.end);
            })
    }
}
