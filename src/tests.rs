use super::*;
use crate::app::{Clock, Msg, Sheet};
use crate::model::*;
use crate::storage::Store;
use iced::advanced::widget::Id;
use jiff::{Timestamp, tz::TimeZone};

fn sample(ms: u64) -> Sample {
    let start: Timestamp = "2026-12-13T15:08:37Z".parse().unwrap();
    Sample {
        ms,
        utc: Timestamp::from_millisecond(start.as_millisecond() + ms as i64).unwrap(),
    }
}
pub(crate) fn fixture(dark: bool) -> Clock {
    let mut c = Clock::from_path(
        enzui_widgets::single_instance::SingleInstance::standalone(),
        Some(dark),
        false,
        sample(0),
        TimeZone::get("Europe/Paris").unwrap(),
        None,
    )
    .0;
    c.store_warning = false;
    c.twelve = false;
    c.freeze_zone();
    c
}
pub(crate) fn send(c: &mut Clock, m: Msg, t: u64) -> bool {
    c.dispatch(m, sample(t)).1
}
pub(crate) fn click(c: &mut Clock, id: &str, t: u64) {
    let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(c));
    ui.draw(&c.theme());
    ui.click(Id::from(id.to_owned()))
        .unwrap_or_else(|err| panic!("{id}: {err:?}"));
    let msgs: Vec<_> = ui.into_messages().collect();
    assert!(!msgs.is_empty(), "no event: {id}");
    for msg in msgs {
        send(c, msg, t);
    }
}

#[test]
fn new_york_spring_gap_and_autumn_fold() {
    for (utc, expected, offset) in [
        ("2026-03-08T06:59:59Z", "01:59", "UTC−05:00"),
        ("2026-03-08T07:00:00Z", "03:00", "UTC−04:00"),
        ("2026-11-01T05:59:59Z", "01:59", "UTC−04:00"),
        ("2026-11-01T06:00:00Z", "01:00", "UTC−05:00"),
    ] {
        let z = zones::at(utc.parse().unwrap(), "America/New_York").unwrap();
        assert_eq!(zones::clock(&z, false), expected);
        assert_eq!(zones::offset(&z), offset);
    }
}

#[test]
fn wall_clock_jump_does_not_change_running_durations() {
    let mut c = fixture(false);
    send(&mut c, Msg::Tab(1), 0);
    send(&mut c, Msg::WatchToggle, 0);
    send(&mut c, Msg::Tab(2), 10);
    send(&mut c, Msg::TimerToggle, 10);
    let later = Sample {
        ms: 2000,
        utc: sample(86_400_000).utc,
    };
    assert!(!c.dispatch(Msg::Tick, later).1);
    assert_eq!(c.watch.counter.read(later.ms), 2000);
    assert_eq!(c.timer.remaining(later.ms), 298010);
    let earlier = Sample {
        ms: 3000,
        utc: sample(0).utc,
    };
    assert!(!c.dispatch(Msg::Tick, earlier).1);
    assert_eq!(c.watch.counter.read(earlier.ms), 3000);
    assert_eq!(c.timer.remaining(earlier.ms), 297010);
}
#[test]
fn alert_once_on_another_tab_and_open_the_finished_timer() {
    let mut c = fixture(true);
    send(&mut c, Msg::Tab(2), 0);
    send(&mut c, Msg::Preset(1000), 0);
    send(&mut c, Msg::TimerToggle, 0);
    send(&mut c, Msg::Tab(0), 1);
    assert!(!send(&mut c, Msg::Tick, 999));
    assert!(send(&mut c, Msg::Tick, 9000));
    assert!(!send(&mut c, Msg::Tick, 10000));
    assert_eq!(c.timer.phase, Phase::Done);
    assert_eq!(c.tab, 0);
    click(&mut c, "finished-banner", 10100);
    assert_eq!(c.tab, 2);
    click(&mut c, "timer-reset", 10200);
    assert_eq!(c.timer.phase, Phase::Ready);
}
#[test]
fn deadline_does_not_restart_and_extension_cannot_overflow() {
    let mut c = fixture(false);
    send(&mut c, Msg::Tab(2), 0);
    send(&mut c, Msg::Preset(MAX_MS), 0);
    send(&mut c, Msg::TimerToggle, 0);
    send(&mut c, Msg::Minute, 1000);
    assert_eq!(c.timer.duration, MAX_MS);
    use iced::keyboard::{Key, key::Named};
    for (i, action) in [
        Msg::TimerToggle,
        Msg::Key(Key::Named(Named::Space), false),
        Msg::Key(Key::Character("r".into()), false),
        Msg::Reset,
        Msg::Minute,
    ]
    .into_iter()
    .enumerate()
    {
        let start = i as u64 * (MAX_MS + 20);
        if i != 0 {
            send(&mut c, Msg::TimerToggle, start);
        }
        assert!(send(&mut c, action, start + MAX_MS));
        assert_eq!(c.timer.phase, Phase::Done);
        assert!(!send(&mut c, Msg::Tick, start + MAX_MS + 10));
    }
}
#[test]
fn persistence_restores_active_elapsed_and_expires_while_closed() {
    let mut c = fixture(false);
    send(&mut c, Msg::Tab(1), 0);
    send(&mut c, Msg::WatchToggle, 0);
    send(&mut c, Msg::Lap, 400);
    send(&mut c, Msg::Tab(2), 500);
    send(&mut c, Msg::Preset(1000), 500);
    send(&mut c, Msg::TimerToggle, 500);
    send(&mut c, Msg::Tick, 600);
    let saved = c.snapshot();
    assert!(saved.check());
    let (w, t) = saved.restore(Sample {
        ms: 10,
        utc: sample(900).utc,
    });
    assert_eq!(w.laps, [400]);
    assert_eq!(w.counter.read(10), 900);
    assert_eq!(t.remaining(10), 600);
    let (w, t) = saved.restore(Sample {
        ms: 0,
        utc: sample(2500).utc,
    });
    assert_eq!(t.phase, Phase::Done);
    assert_eq!(w.counter.read(100), 2600);
    let (w, t) = saved.restore(Sample {
        ms: 0,
        utc: sample(0).utc,
    });
    assert_eq!(t.remaining(0), 900);
    assert_eq!(w.counter.read(0), 600);
}
#[test]
fn state_is_exclusive_atomic_and_roundtrips_order_and_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("clock/state.json");
    let mut c = fixture(false);
    send(&mut c, Msg::Twelve, 0);
    send(&mut c, Msg::Reduce, 0);
    c.zones.reverse();
    let (store, saved) = Store::open(p.clone()).unwrap();
    assert!(saved.is_none());
    assert!(Store::open(p.clone()).is_err());
    store.write(&c.snapshot()).unwrap();
    let mut bad = c.snapshot();
    bad.zones.push(c.zones[0].clone());
    assert!(store.write(&bad).is_err());
    drop(store);
    let (_, reopened) = Store::open(p).unwrap();
    let state = reopened.unwrap();
    assert_eq!(state.zones, c.zones);
    assert!(state.twelve && state.reduce);
}
#[test]
fn store_refuses_invalid_oversize_and_symlink_without_overwriting() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("state.json");
    for bytes in [b"{incomplete".to_vec(), vec![b'x'; 65537]] {
        fs::write(&p, &bytes).unwrap();
        assert!(Store::open(p.clone()).is_err());
        assert_eq!(fs::read(&p).unwrap(), bytes);
    }
    let link = dir.path().join("indirect.json");
    std::os::unix::fs::symlink(&p, &link).unwrap();
    assert!(Store::open(link).is_err());
}
#[test]
fn invalid_state_never_reaches_a_dial() {
    let c = fixture(true);
    let valid = c.snapshot();
    assert!(valid.check());
    let mut s = valid.clone();
    s.version = 2;
    assert!(!s.check());
    s = valid.clone();
    s.laps = vec![21, 20];
    s.watch_ms = 30;
    assert!(!s.check());
    s = valid.clone();
    s.laps = vec![1];
    assert!(!s.check());
    s = valid.clone();
    s.timer_ms = s.duration;
    s.phase = Phase::Running;
    assert!(!s.check());
    s = valid.clone();
    s.duration = 1;
    assert!(!s.check());
    s = valid;
    s.zones.push("../not-a-zone".into());
    assert!(!s.check());
}

#[test]
fn alarms_are_edited_and_the_timer_is_handed_to_the_desktop() {
    use crate::alarms::{Alarm, AlarmMsg, Command, Event, Held, TAB};
    let mut c = fixture(true);
    assert!(!c.tabs().contains(&TAB));
    let (commands, mut sent) = tokio::sync::mpsc::unbounded_channel();
    let desktop = |event| Msg::Alarm(AlarmMsg::Desktop(event));
    send(&mut c, desktop(Event::Connected(commands)), 0);
    send(&mut c, desktop(Event::List(Vec::new(), false, None)), 0);
    click(&mut c, "clock-sections-alarms", 0);
    click(&mut c, "add-alarm", 0);
    for day in 0..5 {
        click(&mut c, &format!("alarm-day-{day}"), 0);
    }
    send(&mut c, Msg::Alarm(AlarmMsg::Label("Work".into())), 0);
    click(&mut c, "save-alarm", 0);
    let mut alarm = Alarm {
        id: 0,
        hour: 7,
        minute: 0,
        days: 0b001_1111,
        label: "Work".into(),
        sound: "alarm".into(),
        enabled: true,
    };
    assert!(matches!(sent.try_recv(), Ok(Command::Set(set)) if set == alarm));
    assert!(matches!(sent.try_recv(), Ok(Command::Preview(""))));
    assert_eq!(c.sheet, Sheet::Main);

    alarm.id = 1;
    let list = Event::List(
        vec![(alarm.clone(), sample(60000).utc.as_millisecond(), false)],
        true,
        None,
    );
    send(&mut c, desktop(list), 0);
    click(&mut c, "alarm-on-1", 0);
    alarm.enabled = false;
    assert!(matches!(sent.try_recv(), Ok(Command::Set(set)) if set == alarm));

    send(&mut c, Msg::Tab(2), 0);
    click(&mut c, "preset-10", 0);
    click(&mut c, "primary", 0);
    c.hand_over_timer(sample(0));
    assert!(matches!(sent.try_recv(), Ok(Command::Timer(600_000))));
    c.hand_over_timer(sample(5000));
    assert!(c.alarms.rings_timer() && sent.try_recv().is_err());

    let held = |left, after| desktop(Event::List(Vec::new(), false, Some(Held { left, after })));
    // The answer to an earlier question, then one more minute from the desktop.
    send(&mut c, held(0, 0), 5000);
    send(&mut c, held(654_996, 1), 5000);
    c.hand_over_timer(sample(5000));
    assert_eq!(c.timer.duration, 660_000);
    assert_eq!(c.timer.remaining(5000), 654_996);
    assert!(sent.try_recv().is_err());
    click(&mut c, "primary", 6000);
    c.hand_over_timer(sample(6000));
    assert!(matches!(sent.try_recv(), Ok(Command::Timer(0))));
    click(&mut c, "primary", 7000);
    c.hand_over_timer(sample(7000));
    send(&mut c, held(0, 3), 8000);
    c.hand_over_timer(sample(8000));
    assert_eq!(c.timer.phase, Phase::Ready);
    assert!(matches!(sent.try_recv(), Ok(Command::Timer(_))) && sent.try_recv().is_err());
}
