use super::*;
use crate::app::{Clock, Msg, Sheet};
use crate::model::*;
use crate::storage::Store;
use iced::{Size, advanced::widget::Id};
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
fn native_switcher_watch_lap_pause_resume_reset() {
    let mut c = fixture(false);
    click(&mut c, "clock-sections-stopwatch", 0);
    assert_eq!(c.tab, 1);
    click(&mut c, "primary", 10);
    click(&mut c, "watch-side", 8010);
    click(&mut c, "primary", 8250);
    assert_eq!(c.watch.laps, [8000]);
    assert_eq!(c.watch.counter.read(30000), 8240);
    click(&mut c, "primary", 32000);
    click(&mut c, "primary", 32200);
    assert_eq!(c.watch.counter.read(33000), 8440);
    click(&mut c, "watch-side", 33000);
    assert!(c.watch.laps.is_empty());
    assert_eq!(c.watch.counter.read(35000), 0);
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
fn native_picker_typed_search_add_edit_and_remove() {
    let mut c = fixture(false);
    let initial = c.zones.clone();
    click(&mut c, "add-city", 0);
    assert_eq!(c.sheet, Sheet::Search);
    let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
    ui.draw(&c.theme());
    ui.click(Id::new("query")).unwrap();
    ui.typewrite("kath");
    for msg in ui.into_messages() {
        send(&mut c, msg, 0);
    }
    assert_eq!(c.query, "kath");
    click(&mut c, "pick-Asia/Kathmandu", 0);
    assert_eq!(c.zones[0], "Asia/Kathmandu");
    click(&mut c, "edit", 0);
    assert_eq!(c.sheet, Sheet::Edit);
    click(&mut c, "down-0", 0);
    assert_eq!(c.zones[1], "Asia/Kathmandu");
    click(&mut c, "up-1", 0);
    assert_eq!(c.zones[0], "Asia/Kathmandu");
    click(&mut c, "remove-0", 0);
    click(&mut c, "done", 0);
    assert_eq!(c.zones, initial);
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
fn visible(c: &Clock, ids: &[&str]) {
    let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(c));
    ui.draw(&c.theme());
    for id in ids {
        let target = ui
            .find(Id::from(id.to_string()))
            .unwrap_or_else(|e| panic!("{id}: {e:?}"));
        let visible = target
            .visible_bounds()
            .unwrap_or_else(|| panic!("{} {:?}: {:?}", id, c.window, target));
        let r = target.bounds();
        assert!(
            visible.height >= r.height - 1.1
                && visible.width >= r.width - 1.1
                && visible.height > 2.
                && visible.width > 2.
                && visible.x + visible.width <= c.window.width + 1.
                && visible.y + visible.height <= c.window.height + 1.,
            "Clipped {id}: {target:?} at {:?} {:?}",
            c.window,
            c.sheet
        );
    }
}
#[test]
fn native_bounds_for_compact_standard_and_split_layouts() {
    for dark in [false, true] {
        let mut a = fixture(dark);
        for (w, h) in [
            (320., 408.),
            (331., 441.),
            (386., 490.),
            (418., 552.),
            (700., 408.),
            (710., 408.),
            (742., 408.),
            (960., 605.),
            (1280., 850.),
        ] {
            a.window = Size::new(w, h);
            send(&mut a, Msg::Tab(0), 0);
            visible(&a, &["edit", "add-city", "clock-overflow", "city-0"]);
            send(&mut a, Msg::Edit, 0);
            visible(&a, &["done", "remove-0"]);
            send(&mut a, Msg::Search, 0);
            send(&mut a, Msg::Query("amster".into()), 0);
            visible(&a, &["query", "add-match", "pick-Europe/Amsterdam", "done"]);
            send(&mut a, Msg::Tab(1), 0);
            visible(&a, &["primary", "watch-side"]);
            send(&mut a, Msg::Tab(2), 0);
            visible(&a, &["primary", "field-0", "field-2", "preset-25"]);
            send(&mut a, Msg::Field(2, "67".into()), 0);
            visible(&a, &["primary", "field-2", "preset-10"]);
            send(&mut a, Msg::Preset(60000), 0);
            send(&mut a, Msg::TimerToggle, 0);
            visible(&a, &["primary", "timer-reset", "add-minute"]);
            send(&mut a, Msg::Reset, 0);
        }
    }
}
#[test]
fn search_aliases_distinct_localities_and_offsets() {
    assert!(
        zones::catalog().len() >= 400,
        "{} searchable zones",
        zones::catalog().len()
    );
    for (search, id) in [
        ("us/eastern", "America/New_York"),
        (" new_York ", "America/New_York"),
        ("san francisco", "America/Los_Angeles"),
        ("calcutta", "Asia/Kolkata"),
        ("katmandu", "Asia/Kathmandu"),
        ("amsterdam", "Europe/Amsterdam"),
        ("UTC", "Etc/UTC"),
    ] {
        assert_eq!(zones::results(search).first().unwrap().id, id, "{search}");
    }
    let there = zones::at(sample(0).utc, "Asia/Kathmandu").unwrap();
    assert_eq!(zones::offset(&there), "UTC+05:45");
    assert_eq!(zones::clock(&there, false), "20:53");
    assert!(zones::results("nonexistent place 888").is_empty());
}
#[test]
fn day_rollover_and_twelve_hour_clock() {
    let t: Timestamp = "2026-12-31T15:00Z".parse().unwrap();
    let here = zones::at(t, "Europe/London").unwrap();
    let there = zones::at(t, "Asia/Tokyo").unwrap();
    assert_eq!(zones::relation(&here, &there), "Tomorrow");
    assert_eq!(zones::relation(&there, &here), "Yesterday");
    assert_eq!(zones::clock(&there, true), "12:00 AM");
    assert_eq!(zones::clock(&here, true), "3:00 PM");
    let crossing: Timestamp = "2026-12-13T10:30Z".parse().unwrap();
    let west = zones::at(crossing, "Pacific/Pago_Pago").unwrap();
    let east = zones::at(crossing, "Pacific/Kiritimati").unwrap();
    assert_eq!(zones::relation(&west, &east), "Mon 14 Dec");
    assert_eq!(zones::relation(&east, &west), "Sat 12 Dec");
    assert_eq!(zones::offset(&here), "UTC");
    let noon: Timestamp = "2026-12-31T12:00Z".parse().unwrap();
    assert_eq!(
        zones::clock(&zones::at(noon, "Europe/London").unwrap(), true),
        "12:00 PM"
    );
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
fn reject_duplicate_local_unknown_and_stale_edits() {
    let mut c = fixture(false);
    let initial = c.zones.clone();
    send(&mut c, Msg::Search, 0);
    for id in ["America/New_York", "Europe/Paris", "fake/city"] {
        send(&mut c, Msg::Add(id.into()), 0);
        assert_eq!(c.zones, initial);
    }
    send(&mut c, Msg::Query("kathmandu".into()), 0);
    send(&mut c, Msg::CommitCity, 0);
    assert_eq!(c.zones[0], "Asia/Kathmandu");
    send(&mut c, Msg::Remove("Asia/Kathmandu".into()), 0);
    send(&mut c, Msg::Edit, 0);
    send(&mut c, Msg::Shift("Asia/Kathmandu".into(), -1), 0);
    assert_eq!(c.zones[0], "Asia/Kathmandu");
    for id in c.zones.clone() {
        send(&mut c, Msg::Remove(id), 0);
    }
    assert!(c.zones.is_empty());
    assert_eq!(c.sheet, Sheet::Main);
}
#[test]
fn max_zones_and_query_limits() {
    let mut c = fixture(false);
    c.zones = zones::catalog()
        .iter()
        .take(MAX_ZONES)
        .map(|p| p.id.clone())
        .collect();
    send(&mut c, Msg::Search, 0);
    send(&mut c, Msg::Query("ü".repeat(100)), 0);
    assert_eq!(c.query.chars().count(), 64);
    send(&mut c, Msg::Add("Asia/Tokyo".into()), 0);
    assert!(c.warn.is_some());
    assert_eq!(c.zones.len(), MAX_ZONES);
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
fn paused_work_does_not_tick_and_motion_policy_is_obeyed() {
    let mut c = fixture(true);
    assert_eq!(c.cadence(), Some(1000));
    send(&mut c, Msg::Search, 0);
    assert_eq!(c.cadence(), None);
    send(&mut c, Msg::Tab(1), 0);
    assert_eq!(c.cadence(), None);
    send(&mut c, Msg::WatchToggle, 0);
    assert_eq!(c.cadence(), Some(33));
    send(&mut c, Msg::Reduce, 0);
    assert_eq!(c.cadence(), Some(100));
    send(&mut c, Msg::Tab(2), 0);
    assert_eq!(c.cadence(), None);
    send(&mut c, Msg::TimerToggle, 0);
    assert_eq!(c.cadence(), Some(1000));
    send(&mut c, Msg::Search, 1);
    assert_eq!(c.cadence(), None); // deadline only; no repaint polling
    send(&mut c, Msg::Tab(2), 1000);
    send(&mut c, Msg::TimerToggle, 1000);
    assert_eq!(c.cadence(), None);
    assert_eq!(c.watch.counter.read(1300), 1300);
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
fn sweep_is_bounded_and_disabled_on_jump_or_reduced_motion() {
    use std::time::Duration;
    let mut s = dial::Sweep::default();
    let at = iced::time::Instant::now();
    assert!(!s.step(59, 0.12, at));
    assert!(s.step(0, 0.12, at + Duration::from_secs(1)));
    assert!(s.step(0, 0.12, at + Duration::from_millis(1060)));
    assert!(!s.step(0, 0.12, at + Duration::from_millis(1122)));
    assert!(!s.step(17, 0.12, at + Duration::from_secs(21)));
    assert!(!s.step(18, 0., at + Duration::from_secs(22)));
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
fn alias_city_and_local_id_match_canonical_only() {
    for (zone, canonical) in [
        ("Asia/Calcutta", "Asia/Kolkata"),
        ("Europe/Amsterdam", "Europe/Amsterdam"),
        ("US/Eastern", "America/New_York"),
    ] {
        let z = zones::zone(zone).unwrap();
        assert_eq!(zones::local_id(&z), Some(canonical));
    }
}

fn probe(
    ui: &mut iced_test::Simulator<'_, Msg>,
    id: &'static str,
) -> enzui_widgets::scroll_view::ScrollGeometry {
    let mut op = enzui_widgets::scroll_view::QueryScrollGeometry::new(Id::new(id));
    ui.operate(&mut op);
    op.result().unwrap_or_else(|| panic!("missing region {id}"))
}

fn many_cities(dark: bool) -> Clock {
    let mut c = fixture(dark);
    for id in [
        "America/Chicago",
        "Asia/Seoul",
        "Asia/Kathmandu",
        "Asia/Singapore",
        "Europe/Istanbul",
        "Pacific/Auckland",
        "Etc/UTC",
        "Africa/Cairo",
    ] {
        c.zones.push(id.to_string());
    }
    c
}

#[test]
fn city_action_stays_in_frame_and_works_by_mouse_and_keyboard() {
    use iced::keyboard::key::Named;
    for dark in [true, false] {
        for size in [app::MIN_SIZE, app::DEFAULT_SIZE, Size::new(960., 620.)] {
            for activation in 0..5 {
                let mut c = fixture(dark);
                c.window = size;
                send(&mut c, Msg::Search, 0);
                send(&mut c, Msg::Query("Kath".into()), 0);
                let mut ui =
                    iced_test::Simulator::with_size(Default::default(), size, view::root(&c));
                ui.draw(&c.theme());
                let frame = ui.find(Id::new("search-frame")).unwrap().bounds();
                // Measure the editor rather than its enclosing semantic frame.
                use iced::advanced::widget::{Operation, operation::TextInput};
                #[derive(Default)]
                struct Editor(Option<iced::Rectangle>);
                impl Operation for Editor {
                    fn text_input(
                        &mut self,
                        _: Option<&Id>,
                        rect: iced::Rectangle,
                        _: &mut dyn TextInput,
                    ) {
                        self.0 = Some(rect);
                    }
                    fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
                        f(self);
                    }
                }
                let mut inspect = Editor::default();
                ui.operate(&mut inspect);
                let edit = inspect.0.unwrap();
                let add = ui.find(Id::new("add-match")).unwrap().bounds();
                assert!(
                    add.x >= edit.x + edit.width
                        && add.x + add.width <= frame.x + frame.width
                        && add.x > frame.x + frame.width * 0.65,
                    "frame {frame:?}, edit {edit:?}, add {add:?}"
                );
                assert!(
                    add.y >= frame.y
                        && add.y + add.height <= frame.y + frame.height
                        && add.height >= 24.
                );
                match activation {
                    0 => {
                        ui.click(Id::new("add-match")).unwrap();
                    }
                    1 => {
                        ui.click(Id::new("query")).unwrap();
                        ui.tap_key(Named::Enter);
                    }
                    _ => {
                        if activation != 2 {
                            ui.click(Id::new("query")).unwrap();
                        }
                        let steps = if activation == 3 { 2 } else { 1 };
                        for _ in 0..steps {
                            let mut op: Box<dyn Operation> = if activation == 2 {
                                enzui_core::focus::focus_and_reveal_id::<()>(Id::new("add-match"))
                            } else {
                                Box::new(enzui_core::focus::focus_next_wrapping::<()>())
                            };
                            // Follow the runtime's chained focus operations.
                            loop {
                                ui.operate(&mut *op);
                                match op.finish() {
                                    iced::advanced::widget::operation::Outcome::Chain(next) => {
                                        op = next
                                    }
                                    _ => break,
                                }
                            }
                        }
                        ui.tap_key(Named::Space);
                    }
                }
                let messages: Vec<_> = ui.into_messages().collect();
                if activation == 4 {
                    assert!(matches!(messages.as_slice(), [Msg::Query(q)] if q.is_empty()));
                    continue;
                }
                assert_eq!(
                    messages
                        .iter()
                        .filter(|m| matches!(m, Msg::CommitCity))
                        .count(),
                    1,
                    "activation {activation}, {messages:?}"
                );
                for m in messages {
                    send(&mut c, m, 10);
                }
                assert_eq!(c.zones[0], "Asia/Kathmandu");
                assert_eq!(c.sheet, Sheet::Main);
            }
        }
    }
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
fn native_scroll_keys_wheel_and_hit_band_preserve_other_actions() {
    use iced::keyboard::key::Named;
    for dark in [true, false] {
        let mut c = many_cities(dark);
        c.window = app::MIN_SIZE;
        send(&mut c, Msg::Edit, 0);
        let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
        ui.draw(&c.theme());
        let done = ui.find(Id::new("done")).unwrap().bounds();
        let start = probe(&mut ui, "cities");
        assert!(start.is_overflowing_y());
        let r = ui.find(Id::new("remove-0")).unwrap().bounds();
        assert!(
            r.x + r.width
                <= start.bounds.x + start.bounds.width
                    - enzui_theme::text_defaults::scrollbar().hit_width
        );
        ui.point_at(start.bounds.center());
        ui.tap_key(Named::PageDown);
        ui.draw(&c.theme());
        assert_eq!(ui.find(Id::new("done")).unwrap().bounds(), done);
        assert!(done.y > start.bounds.y + start.bounds.height);
        let down = probe(&mut ui, "cities");
        assert!(down.translation.y > start.translation.y);
        ui.tap_key(Named::Home);
        ui.draw(&c.theme());
        assert_eq!(probe(&mut ui, "cities").translation.y, 0.);
        ui.scroll(iced::mouse::ScrollDelta::Pixels { x: 0., y: -47. });
        ui.draw(&c.theme());
        assert!(probe(&mut ui, "cities").translation.y > 0.);
        assert_eq!(ui.into_messages().count(), 0);
        click(&mut c, "remove-0", 1);
        assert!(!c.zones.contains(&"America/New_York".to_owned()));
        click(&mut c, "done", 2);
        assert_eq!(c.sheet, Sheet::Main);
        send(&mut c, Msg::Search, 2);
        send(&mut c, Msg::Query("america".into()), 3);
        let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
        ui.draw(&c.theme());
        let g = probe(&mut ui, "places");
        assert!(g.is_overflowing_y());
        ui.point_at(g.bounds.center());
        ui.tap_key(Named::End);
        ui.draw(&c.theme());
        assert!(probe(&mut ui, "places").translation.y > 0.);
    }
}

#[test]
fn compact_scroll_regions_have_room_for_content() {
    for dark in [false, true] {
        let mut a = many_cities(dark);
        a.window = app::MIN_SIZE;
        for (id, msg) in [
            ("cities", Msg::Tab(0)),
            ("cities", Msg::Edit),
            ("places", Msg::Search),
            ("laps", Msg::Tab(1)),
            ("timer-body", Msg::Tab(2)),
        ] {
            send(&mut a, msg, 0);
            if id == "laps" {
                for i in 1..=18 {
                    a.watch.laps.push(i * 1000);
                }
            }
            let mut ui =
                iced_test::Simulator::with_size(Default::default(), a.window, view::root(&a));
            ui.draw(&a.theme());
            let region = probe(&mut ui, id);
            assert!(
                region.bounds.height > 10. && region.bounds.width >= 260.,
                "{id} {region:?}"
            );
            if id != "timer-body" {
                assert!(region.is_overflowing_y(), "{id} {region:?}");
            }
        }
    }
}

#[test]
fn scrollbar_hides_reveals_and_respects_desktop_preference() {
    use enzui_core::desktop_settings::{DesktopSettings, with_settings};
    for dark in [false, true] {
        let c = many_cities(dark);
        let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
        ui.draw(&c.theme());
        let g = probe(&mut ui, "cities");
        assert!(g.is_overflowing_y());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rest");
        let mut compare = |overlay: bool, x: f32| {
            let settings = DesktopSettings {
                overlay_scrolling: Some(overlay),
                ..Default::default()
            };
            with_settings(settings, || {
                let point = iced::Point::new(g.bounds.x + g.bounds.width - x, g.bounds.y + 12.);
                ui.point_at(point);
                ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                    position: point,
                })]);
                let image = ui.snapshot(&c.theme()).unwrap();
                image.matches_image(&path).unwrap()
            })
        };
        assert!(compare(true, 60.));
        assert!(!compare(true, 6.));
        assert!(compare(true, 60.));
        assert!(!compare(false, 60.));
    }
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
fn stopwatch_and_world_are_not_frozen_on_timer_completion() {
    let mut c = fixture(false);
    send(&mut c, Msg::Tab(2), 0);
    send(&mut c, Msg::Preset(1_000), 0);
    send(&mut c, Msg::TimerToggle, 0);
    send(&mut c, Msg::Tab(1), 1);
    send(&mut c, Msg::WatchToggle, 2);
    assert_eq!(c.cadence(), Some(33));
    let lap = Msg::Key(iced::keyboard::Key::Character("l".into()), false);
    assert!(send(&mut c, lap, 1000));
    assert_eq!(c.watch.laps, vec![998]);
    assert_eq!(c.watch.counter.read(1000), 998);
    send(&mut c, Msg::Tab(0), 1000);
    assert_eq!(c.cadence(), Some(1000));
    send(&mut c, Msg::Tab(1), 1200);
    assert_eq!(c.cadence(), Some(33));
    send(&mut c, Msg::Reduce, 1200);
    assert_eq!(c.cadence(), Some(100));
    send(&mut c, Msg::Tab(2), 1300);
    send(&mut c, Msg::TimerToggle, 1301);
    assert_eq!(c.cadence(), Some(1000));
    assert!(send(&mut c, Msg::Tick, 8501));
    assert_eq!(c.cadence(), None);
}
#[test]
fn fast_catalogue_preserves_aliases_eligibility_and_ranking() {
    for id in include_str!("../assets/zone-cities.txt").lines() {
        assert!(zones::catalog().iter().any(|p| p.id == id), "{id}");
        let t = zones::zone(id).unwrap();
        if t.iana_name() == Some(id) {
            assert_eq!(zones::local_id(&t), Some(id))
        }
    }
    assert!(zones::known("Etc/UTC"));
    for id in ["US/Eastern", "None", "../Asia/Tokyo", ""] {
        assert!(!zones::known(id), "{id}")
    }
    assert!(
        zones::results("new")[0]
            .city
            .to_lowercase()
            .starts_with("new")
    );
    assert_eq!(zones::results("America/new_york")[0].id, "America/New_York");
}

#[test]
fn closing_during_countdown_preserves_the_deadline() {
    let mut c = fixture(false);
    send(&mut c, Msg::Tab(2), 0);
    send(&mut c, Msg::Preset(1000), 0);
    send(&mut c, Msg::TimerToggle, 0);
    send(&mut c, Msg::Close, 400);
    assert_eq!(c.timer.phase, Phase::Running);
    assert!(!send(&mut c, Msg::Tick, 999));
    assert!(send(&mut c, Msg::Tick, 1000));
    assert!(!send(&mut c, Msg::Tick, 1001));
}

#[test]
fn shortcuts_keep_done_visible_while_the_compact_list_scrolls() {
    use iced::{
        advanced::widget::{Operation, operation::Outcome},
        keyboard::{Key, key::Named},
    };
    for dark in [false, true] {
        let _scope = enzui_core::widget_runtime::WidgetRuntimeScope::new();
        let mut c = fixture(dark);
        c.window = app::MIN_SIZE;
        send(&mut c, Msg::Key(Key::Character("/".into()), true), 0);
        assert_eq!(c.sheet, Sheet::Help);
        let mut ui = iced_test::Simulator::with_size(Default::default(), c.window, view::root(&c));
        let theme = c.theme();
        ui.draw(&theme);
        let target = Id::new(view::HELP_DONE);
        let card = ui.find(Id::new("shortcuts-card")).unwrap().bounds();
        let b = ui.find(target.clone()).unwrap().bounds();
        assert!(
            (card.x + card.width - b.x - b.width - 12.).abs() < 1.,
            "{b:?} vs {card:?}"
        );
        assert!(
            (card.y + card.height - b.y - b.height - 12.).abs() < 1.,
            "{b:?} vs {card:?}"
        );
        assert!(b.y + b.height <= c.window.height - 8.);
        let mut op: Box<dyn Operation> =
            enzui_core::focus::focus_and_reveal_id::<()>(target.clone());
        loop {
            ui.operate(&mut *op);
            match op.finish() {
                Outcome::Chain(next) => op = next,
                _ => break,
            }
        }
        let path = tempfile::tempdir().unwrap();
        let frame = path.path().join("focused-top");
        assert!(ui.snapshot(&theme).unwrap().matches_image(&frame).unwrap());
        ui.tap_key(Named::End);
        assert!(!ui.snapshot(&theme).unwrap().matches_image(&frame).unwrap());
        assert_eq!(ui.find(target).unwrap().bounds(), b);
        ui.tap_key(Named::Home);
        assert!(ui.snapshot(&theme).unwrap().matches_image(&frame).unwrap());
        ui.tap_key(Named::Enter);
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(
            messages.iter().filter(|m| matches!(m, Msg::Back)).count(),
            1
        );
        for m in messages {
            send(&mut c, m, 1);
        }
        assert_eq!(c.sheet, Sheet::Main);
        send(&mut c, Msg::Help, 2);
        send(&mut c, Msg::Key(Key::Named(Named::Escape), false), 3);
        assert_eq!(c.sheet, Sheet::Main);
    }
}

#[test]
fn city_picker_field_and_rows_share_equal_insets() {
    for size in [app::MIN_SIZE, app::DEFAULT_SIZE, Size::new(920., 530.)] {
        for dark in [false, true] {
            let mut c = fixture(dark);
            c.window = size;
            click(&mut c, "add-city", 0);
            send(&mut c, Msg::Query("Kath".into()), 1);
            let mut ui = iced_test::Simulator::with_size(Default::default(), size, view::root(&c));
            ui.draw(&c.theme());
            let region = probe(&mut ui, "places").bounds;
            let frame = ui.find(Id::new("search-frame")).unwrap().bounds();
            let pick = ui.find(Id::new("pick-Asia/Kathmandu")).unwrap().bounds();
            let left = pick.x - region.x;
            let right = region.x + region.width - pick.x - pick.width;
            assert!(
                left > 0. && right > 0. && (left - right).abs() < 0.2,
                "{region:?}, {pick:?}"
            );
            assert_eq!((pick.x, pick.width), (frame.x, frame.width));
            ui.click(Id::new("pick-Asia/Kathmandu")).unwrap();
            for m in ui.into_messages() {
                send(&mut c, m, 2);
            }
            assert_eq!(c.sheet, Sheet::Main);
            assert_eq!(c.zones[0], "Asia/Kathmandu");
            c = fixture(dark);
            c.window = size;
            send(&mut c, Msg::Search, 0);
            send(&mut c, Msg::Query("No Such Place".into()), 0);
            let mut ui = iced_test::Simulator::with_size(Default::default(), size, view::root(&c));
            ui.draw(&c.theme());
            assert_eq!(ui.find(Id::new("search-frame")).unwrap().bounds(), frame);
        }
    }
}
