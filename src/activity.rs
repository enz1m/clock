//! Activity v1. A latest-value mailbox and a single bounded connection:
//! unlike the general-purpose SDK publisher, do not retry when activityd goes away.
use crate::{
    APP_ID,
    app::Msg,
    integration::private_socket,
    model::{Phase, Sample, Timer, Watch},
};
use iced::Task;
use serde_json::{Value, json};
use std::{io, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    net::UnixStream,
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum PhaseView {
    #[default]
    Off,
    Running(Option<u64>),
    Paused,
    Finished,
}
impl PhaseView {
    fn active(self) -> bool {
        matches!(self, Self::Running(_) | Self::Paused)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct State([PhaseView; 2]);
impl State {
    pub(crate) fn of(t: &Timer, watch: &Watch, now: u64) -> Self {
        use PhaseView::*;
        Self([
            match t.phase {
                Phase::Ready => Off,
                Phase::Running => Running(Some(now.saturating_add(t.remaining(now)))),
                Phase::Paused => Paused,
                Phase::Done => Finished,
            },
            if watch.counter.running() {
                Running(None)
            } else if watch.counter.base > 0 {
                Paused
            } else {
                Off
            },
        ])
    }
    fn active(self) -> bool {
        self.0.iter().any(|s| s.active())
    }
}

pub(crate) fn endpoint() -> Option<std::path::PathBuf> {
    let path = dirs::runtime_dir()?.join("enzui-activity/service.sock");
    private_socket(&path).then_some(path)
}

#[derive(Default)]
pub(crate) struct Publisher {
    last: State,
    sender: Option<watch::Sender<State>>,
}
impl Publisher {
    pub(crate) fn update(&mut self, s: State, refresh: bool) -> Task<Msg> {
        if self.last == s && !refresh {
            return Task::none();
        }
        self.last = s;
        if let Some(tx) = &self.sender
            && !tx.is_closed()
        {
            tx.send_if_modified(|old| {
                if *old == s {
                    false
                } else {
                    *old = s;
                    true
                }
            });
            return Task::none();
        }
        self.sender = None;
        if !s.active() || cfg!(test) {
            return Task::none();
        }
        let Some(path) = endpoint() else {
            return Task::none();
        };
        let (tx, rx) = watch::channel(s);
        self.sender = Some(tx);
        Task::perform(
            async move {
                if let Ok(Ok(stream)) = timeout(IO, UnixStream::connect(path)).await
                    && stream
                        .peer_cred()
                        .is_ok_and(|who| who.uid() == rustix::process::geteuid().as_raw())
                {
                    let _ = session(stream, rx).await;
                }
            },
            |()| Msg::ActivityClosed,
        )
    }
}
const IO: Duration = Duration::from_secs(1);
const HEARTBEAT: Duration = Duration::from_secs(30);
const HOLD: Duration = Duration::from_secs(4);

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut BufReader<S>,
    request: Value,
) -> io::Result<()> {
    let hello = request["op"] == "publish";
    timeout(IO, async{
        let mut bytes=serde_json::to_vec(&request)?;
        bytes.push(b'\n');
        stream.get_mut().write_all(&bytes).await?;
        stream.get_mut().flush().await?;
        let mut reply=Vec::with_capacity(160);
        loop {
            let buf=stream.fill_buf().await?;
            let end=buf.iter().position(|&b| b==b'\n');
            let n=end.unwrap_or(buf.len());
            if buf.is_empty() || reply.len()+n>512 {return Err(io::ErrorKind::InvalidData.into())}
            reply.extend_from_slice(&buf[..n]);
            stream.consume(n+usize::from(end.is_some()));
            if end.is_some(){break}
        }
        let reply:Value=serde_json::from_slice(&reply)?;
        let valid=if hello{
            reply==json!({"op":"ready","version":1,"lease_ms":90000,"heartbeat_ms":30000,"rate_per_second":4,"burst":8})
        }else{
            reply["op"]=="ack"&&reply["revision"].is_u64()&&reply["changed"].is_boolean()
        };
        if valid {Ok(())} else {Err(io::ErrorKind::InvalidData.into())}
    }).await?
}

#[derive(Default)]
struct Jobs {
    sent: State,
    keys: [u64; 2],
    hold: Option<Instant>,
}
impl Jobs {
    fn changes(&mut self, state: State, now: u64) -> Vec<Value> {
        let mut commands = Vec::new();
        let mut work = Vec::new();
        for (i, name) in ["Timer", "Stopwatch"].into_iter().enumerate() {
            let next = state.0[i];
            let previous = self.sent.0[i];
            if previous == next {
                continue;
            }
            if next.active() && !previous.active() {
                self.keys[i] = self.keys[i].wrapping_add(1)
            }
            let key = format!("clock-{}-{}", i, self.keys[i]);
            if next.active() {
                let mut w = json!({"job":key,"label":name,"state":if next==PhaseView::Paused{"paused"}else{"running"},"visibility":"always"});
                if let PhaseView::Running(Some(deadline)) = next {
                    w["eta_ms"] = json!(deadline.saturating_sub(now))
                }
                work.push(w);
            } else if previous.active() {
                if next == PhaseView::Finished {
                    commands.push(json!({"op":"finish","job":key,"outcome":"succeeded"}));
                } else {
                    commands.push(json!({"op":"remove","job":key}));
                }
            }
        }
        self.sent = state;
        if !work.is_empty() {
            commands.push(json!({"op":"batch","works":work}))
        }
        commands
    }
}

async fn session<S: AsyncRead + AsyncWrite + Unpin>(
    io: S,
    mut updates: watch::Receiver<State>,
) -> io::Result<()> {
    let mut stream = BufReader::new(io);
    exchange(
        &mut stream,
        json!({"op":"publish","version":1,"app_id":APP_ID}),
    )
    .await?;
    let mut jobs = Jobs::default();
    let mut command_at = Instant::now();
    let mut next_batch = command_at;
    let mut heartbeat = command_at + HEARTBEAT;
    loop {
        // Coalesce rapid edits before reserving keys or advancing the sent state.
        let incoming = *updates.borrow();
        let batch_due = (0..2).any(|i| incoming.0[i].active() && incoming.0[i] != jobs.sent.0[i]);
        if batch_due {
            sleep_until(next_batch).await
        }
        let current = *updates.borrow_and_update();
        for cmd in jobs.changes(current, Sample::now().ms) {
            let batch = cmd["op"] == "batch";
            let finished = cmd["op"] == "finish";
            sleep_until(command_at).await;
            if updates.has_changed().is_err() {
                return Ok(());
            }
            // Recalculate after a rate-limit delay so the shell gets a current ETA.
            let mut cmd = cmd;
            if let Some(works) = cmd.get_mut("works").and_then(Value::as_array_mut) {
                for w in works {
                    if w["label"] == "Timer"
                        && let PhaseView::Running(Some(end)) = current.0[0]
                    {
                        w["eta_ms"] = json!(end.saturating_sub(Sample::now().ms));
                    }
                }
            }
            exchange(&mut stream, cmd).await?;
            command_at = Instant::now() + Duration::from_millis(250);
            if batch {
                next_batch = Instant::now() + Duration::from_secs(1)
            }
            if finished {
                jobs.hold = Some(Instant::now() + HOLD)
            }
            heartbeat = Instant::now() + HEARTBEAT;
        }
        let until = if current.active() {
            heartbeat
        } else if let Some(hold) = jobs.hold {
            hold
        } else {
            return Ok(());
        };
        tokio::select! {
            event=updates.changed()=>if event.is_err(){return Ok(())},
            _=stream.fill_buf()=>return Err(io::ErrorKind::ConnectionAborted.into()),
            _=sleep_until(until)=>{
                if !current.active(){return Ok(())}
                exchange(&mut stream,json!({"op":"heartbeat"})).await?;
                command_at=Instant::now()+Duration::from_millis(250);
                heartbeat=Instant::now()+HEARTBEAT;
            }
        }
    }
}

#[cfg(test)]
mod tests;
