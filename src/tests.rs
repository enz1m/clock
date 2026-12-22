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
fn native_timer_presets_pause_add_reset_finish_repeat() {
    let mut c = fixture(true);
    click(&mut c, "clock-sections-timer", 0);
    assert_eq!(c.tab, 2);
    click(&mut c, "preset-10", 0);
    assert_eq!(c.timer.duration, 600000);
    click(&mut c, "primary", 100);
    click(&mut c, "primary", 3100);
    click(&mut c, "add-minute", 4000);
    assert_eq!(c.timer.remaining(10000), 657000);
    assert_eq!(c.timer.phase, Phase::Paused);
    click(&mut c, "timer-reset", 11000);
    assert_eq!(c.timer.phase, Phase::Ready);
    click(&mut c, "preset-1", 11500);
    click(&mut c, "primary", 12000);
    assert!(send(&mut c, Msg::Tick, 72000));
    assert_eq!(c.timer.phase, Phase::Done);
    click(&mut c, "primary", 72100);
    assert_eq!(c.timer.phase, Phase::Running);
    click(&mut c, "timer-reset", 72200);
    assert_eq!(c.cadence(), None);
    assert!(!send(&mut c, Msg::Tick, 140000));
    assert_eq!(c.timer.phase, Phase::Ready);
}
#[test]
fn native_timer_keyboard_field_validation() {
    let mut c = fixture(true);
    send(&mut c, Msg::Tab(2), 0);
    let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
    ui.draw(&c.theme());
    ui.click(Id::new("field-1")).unwrap();
    ui.typewrite("67");
    ui.tap_key(iced::keyboard::key::Named::Enter);
    for msg in ui.into_messages() {
        send(&mut c, msg, 0);
    }
    assert_eq!(c.draft[1], "67");
    assert!(c.warn.is_some());
    assert_eq!(c.timer.phase, Phase::Ready);
    click(&mut c, "preset-25", 10);
    assert!(c.warn.is_none());
    assert_eq!(c.timer.duration, 1500000);
}
#[test]
fn menu_and_keyboard_routes_do_not_steal_text() {
    use iced::keyboard::{Key, key::Named};
    let mut c = fixture(true);
    click(&mut c, "clock-overflow", 0);
    assert!(c.menu);
    send(&mut c, Msg::Key(Key::Named(Named::Escape), false), 0);
    assert!(!c.menu);
    send(&mut c, Msg::Key(Key::Character("2".into()), true), 0);
    send(&mut c, Msg::Key(Key::Named(Named::Space), false), 10);
    send(&mut c, Msg::Key(Key::Character("l".into()), false), 720);
    assert_eq!(c.watch.laps, [710]);
    send(&mut c, Msg::Key(Key::Character("n".into()), true), 730);
    assert_eq!(c.sheet, Sheet::Search);
    assert!(c.dispatch_key(Key::Character("l".into()), false).is_none());
    assert!(c.dispatch_key(Key::Named(Named::Space), false).is_none());
    send(&mut c, Msg::Key(Key::Named(Named::Escape), false), 740);
    assert_eq!(c.sheet, Sheet::Main);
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
fn field_limits_and_time_formatting() {
    for d in [
        ["", "", ""],
        ["00", "00", "00"],
        [" 3", "", ""],
        ["-1", "1", "1"],
        ["0", "60", "0"],
        ["0", "0", "60"],
        ["000", "", "1"],
        ["01", "a", ""],
    ] {
        assert!(duration(&d.map(str::to_string)).is_err(), "{d:?}")
    }
    assert_eq!(duration(&["", "", "9"].map(str::to_string)), Ok(9000));
    assert_eq!(duration(&fields(MAX_MS)), Ok(MAX_MS));
    assert_eq!(fmt(1, false), "00:01");
    assert_eq!(fmt(60001, false), "01:01");
    assert_eq!(fmt(3599999, true), "59:59.99");
    assert_eq!(fmt(3600000, true), "01:00:00.00");
    assert_eq!(fmt(MAX_MS, false), "99:59:59");
}
#[test]
fn counter_split_cap_and_guarded_reset() {
    let mut w = Watch::default();
    assert!(!w.lap(1));
    w.counter.toggle(10);
    assert!(w.lap(20));
    assert!(w.lap(40));
    assert!(!w.lap(40));
    assert_eq!(w.split(0), 10);
    assert_eq!(w.split(1), 20);
    w.reset();
    assert!(w.counter.running());
    for i in 2..MAX_LAPS {
        assert!(w.lap(50 + i as u64))
    }
    assert!(!w.lap(1000));
    w.counter.toggle(1100);
    assert!(!w.lap(1300));
    assert_eq!(w.counter.read(1500), 1090);
    w.reset();
    assert_eq!(w.counter.read(1600), 0);
    assert!(w.laps.is_empty());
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
fn persistence_paused_values_stay_paused() {
    let mut c = fixture(true);
    send(&mut c, Msg::Tab(1), 0);
    send(&mut c, Msg::WatchToggle, 0);
    send(&mut c, Msg::WatchToggle, 1220);
    send(&mut c, Msg::Tab(2), 1300);
    send(&mut c, Msg::TimerToggle, 1300);
    send(&mut c, Msg::TimerToggle, 2390);
    let (w, t) = c.snapshot().restore(sample(12_345_678));
    assert_eq!(w.counter.read(12_999_999), 1220);
    assert_eq!(t.remaining(12_999_999), 298910);
    assert_eq!(t.phase, Phase::Paused);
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
fn unsupported_state_directory_redirect_does_not_write_through() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let symlink = dir.path().join("clock");
    std::os::unix::fs::symlink(outside.path(), &symlink).unwrap();
    assert!(Store::open(symlink.join("state.json")).is_err());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn stale_ambiguous_and_unavailable_targets_cannot_add() {
    for word in ["", "   ", "/", "a", "Not A Place", "Paris", "London"] {
        let mut c = fixture(true);
        let original = c.zones.clone();
        send(&mut c, Msg::Search, 0);
        send(&mut c, Msg::Query(word.into()), 0);
        let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
        ui.draw(&c.theme());
        ui.click(Id::new("query")).unwrap();
        ui.tap_key(iced::keyboard::key::Named::Enter);
        ui.click(Id::new("add-match")).unwrap();
        assert!(
            !ui.into_messages().any(|m| matches!(m, Msg::CommitCity)),
            "{word}"
        );
        send(&mut c, Msg::CommitCity, 1);
        assert_eq!(c.sheet, Sheet::Search, "{word}");
        assert_eq!(c.zones, original);
    }
    let mut c = fixture(false);
    send(&mut c, Msg::Search, 0);
    send(&mut c, Msg::Query("Kath".into()), 0);
    send(&mut c, Msg::Query("Amsterdam".into()), 1);
    send(&mut c, Msg::Add("Asia/Kathmandu".into()), 2);
    assert_eq!(c.sheet, Sheet::Search);
    send(&mut c, Msg::CommitCity, 3);
    assert_eq!(c.zones[0], "Europe/Amsterdam");
    assert_eq!(
        zones::commit_target("a", &zones::results("a")).map(|p| p.id.as_str()),
        None
    );
}

#[test]
fn timer_deadline_independent_of_views_and_clock_jumps() {
    let mut c = fixture(true);
    let recipe = |c: &Clock| {
        use iced::advanced::subscription::{Hasher, into_recipes};
        use std::hash::Hasher as _;
        let mut h = Hasher::default();
        into_recipes(c.subscription()).pop().unwrap().hash(&mut h);
        h.finish()
    };
    send(&mut c, Msg::Tab(2), 0);
    send(&mut c, Msg::TimerToggle, 0);
    assert_eq!(c.cadence(), Some(125));
    let original = recipe(&c);
    send(&mut c, Msg::Resize(iced::Size::new(761., 421.)), 10_001);
    assert_eq!(original, recipe(&c));
    send(&mut c, Msg::Minute, 10_002);
    assert_ne!(original, recipe(&c));
    send(&mut c, Msg::TimerToggle, 20_000);
    assert_eq!(c.cadence(), None);
    send(&mut c, Msg::TimerToggle, 25_000);
    send(&mut c, Msg::Tab(1), 27_000);
    assert_eq!(c.cadence(), None);
    let bg = recipe(&c);
    send(&mut c, Msg::Search, 36_400);
    assert_eq!(recipe(&c), bg);
    send(&mut c, Msg::Query("Paris".into()), 50_000);
    assert_eq!(recipe(&c), bg);
    send(&mut c, Msg::Help, 74_300);
    assert_eq!(recipe(&c), bg);
    send(&mut c, Msg::Tab(0), 120_000);
    assert_eq!(c.cadence(), Some(1000));
    send(&mut c, Msg::Resize(iced::Size::ZERO), 200_000);
    assert_eq!(recipe(&c), bg);
    let mut jump = sample(364_999);
    jump.utc = sample(2000).utc;
    assert!(!c.dispatch(Msg::Tick, jump).1);
    assert!(send(&mut c, Msg::Tick, 365_000));
    assert_eq!(c.timer.phase, Phase::Done);
    assert_eq!(c.flash, None);
    assert!(!send(&mut c, Msg::Tick, 366_000));
    send(&mut c, Msg::Resize(app::DEFAULT_SIZE), 367_000);
    assert_eq!(c.cadence(), Some(1000));
    let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
    ui.draw(&c.theme());
    assert!(ui.find(Id::new("finished-banner")).is_ok());
}

#[test]
fn alarms_are_edited_and_the_timer_is_handed_to_the_desktop() {
    use crate::alarms::{Alarm, AlarmMsg, Command, Event, TAB};
    let mut c = fixture(true);
    assert!(!c.tabs().contains(&TAB));
    let (commands, mut sent) = tokio::sync::mpsc::unbounded_channel();
    let desktop = |event| Msg::Alarm(AlarmMsg::Desktop(event));
    send(&mut c, desktop(Event::Connected(commands)), 0);
    send(&mut c, desktop(Event::List(Vec::new(), false)), 0);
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
    click(&mut c, "primary", 6000);
    c.hand_over_timer(sample(6000));
    assert!(matches!(sent.try_recv(), Ok(Command::Timer(0))));
}
