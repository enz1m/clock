use super::*;
use crate::tests::{fixture, send};
use enzui_agent::center::{Invocation, InvocationEvent as Reply, test_invocation};
use serde_json::Value;

fn attach(c: &mut Clock) {
    let local = &mut c.local_services;
    local.enabled = true;
    local.generation += 1;
    local.host = Some(Box::new(CenterHost::offline(registry())));
    let gen_id = local.generation;
    c.center(
        gen_id,
        ConnectorEvent::Connected {
            display_name: "Clock".into(),
        },
    );
    c.center(gen_id, ConnectorEvent::Registered);
    assert!(c.local_services.host.as_ref().unwrap().is_available());
}
fn take(c: &mut Clock) -> Vec<Reply> {
    c.local_services.host.as_mut().unwrap().take_sent()
}
fn invoke(c: &mut Clock, i: Invocation, t: u64) -> Vec<Reply> {
    event(c, ConnectorEvent::Invoke(Box::new(i)), t)
}
fn event(c: &mut Clock, event: ConnectorEvent, t: u64) -> Vec<Reply> {
    let m = Msg::Center(c.local_services.generation, Box::new(event));
    send(c, m, t);
    take(c)
}
fn success(v: Vec<Reply>) -> Value {
    assert_eq!(v.iter().filter(|x| x.is_terminal()).count(), 1);
    match v.last().unwrap() {
        Reply::Completed { result, .. } => result.clone(),
        _ => panic!("not completed {v:?}"),
    }
}
fn rejected(v: Vec<Reply>) {
    assert!(matches!(v.last(), Some(Reply::Failed { .. })), "{v:?}");
}
fn start(c: &mut Clock, seconds: u64) -> Value {
    let v = success(invoke(
        c,
        test_invocation("start_timer", json!({"seconds":seconds})),
        0,
    ));
    assert_eq!(v["state"], "running");
    assert_eq!(v["remaining_ms"], seconds * 1000);
    assert_eq!(v["timer_id"].as_str().unwrap().len(), 36);
    v["timer_id"].clone()
}
fn status(id: &Value, wait: bool) -> Invocation {
    test_invocation("timer_status", json!({"timer_id":id,"wait":wait}))
}
#[test]
fn standalone_and_absent_modes_are_inert_even_during_local_timer() {
    for auto in [false, true] {
        let mut c = fixture(false);
        let _ = c.connect_local(auto);
        send(&mut c, Msg::LocalRefresh, 0);
        let i = test_invocation("start_timer", json!({"seconds":1}));
        send(
            &mut c,
            Msg::Center(0, Box::new(ConnectorEvent::Invoke(Box::new(i)))),
            0,
        );
        assert!(c.local_services.host.is_none());
        assert_eq!(c.local_services.subscriptions().units(), 0);
        assert_eq!(c.timer.phase, Phase::Ready);
        send(&mut c, Msg::Tab(2), 0);
        send(&mut c, Msg::Preset(1000), 0);
        send(&mut c, Msg::TimerToggle, 0);
        send(&mut c, Msg::Help, 0);
        assert_eq!(c.cadence(), None);
        assert!(send(&mut c, Msg::Tick, 1001));
        assert!(!send(&mut c, Msg::Tick, 1002));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("center.sock");
    assert!(!private_socket(&path));
    std::fs::write(&path, []).unwrap();
    assert!(!private_socket(&path));
    let symlink = dir.path().join("link");
    std::os::unix::fs::symlink(path, &symlink).unwrap();
    assert!(!private_socket(&symlink));
    assert!(!private_socket(Path::new("relative/path")));
}
#[test]
fn refuses_bad_calls_past_deadlines_and_edited_drafts() {
    let mut c = fixture(false);
    attach(&mut c);
    for args in [
        json!({}),
        json!({"seconds":0}),
        json!({"seconds":359_999+1}),
        json!({"seconds":1.5}),
        json!({"seconds":"12"}),
        json!({"seconds":-1}),
        json!({"seconds":2,"action":"extra"}),
    ] {
        rejected(invoke(&mut c, test_invocation("start_timer", args), 0));
    }
    rejected(invoke(&mut c, test_invocation("other", json!({})), 0));
    let mut late = test_invocation("start_timer", json!({"seconds":1}));
    late.deadline_unix_ms = 1;
    rejected(invoke(&mut c, late, 0));
    send(&mut c, Msg::Field(0, "10".into()), 0);
    rejected(invoke(
        &mut c,
        test_invocation("start_timer", json!({"seconds":3})),
        0,
    ));
    assert_eq!(c.timer.phase, Phase::Ready);
    assert_eq!(c.draft[0], "10");
}
#[test]
fn a_finished_timer_gives_way_to_a_new_one() {
    let mut c = fixture(true);
    attach(&mut c);
    start(&mut c, 5);
    let again = || test_invocation("start_timer", json!({"seconds":600}));
    rejected(invoke(&mut c, again(), 1000));
    assert!(send(&mut c, Msg::Tick, 5001));
    let second = success(invoke(&mut c, again(), 6000));
    assert_eq!(second["remaining_ms"], 600_000);
    assert_eq!(
        success(invoke(&mut c, status(&second["timer_id"], false), 7000))["state"],
        "running"
    );
}
#[test]
fn revoke_disconnect_restart_and_stale_event() {
    let mut c = fixture(true);
    attach(&mut c);
    let id = start(&mut c, 12);
    let request = status(&id, true);
    let invocation_id = request.invocation_id.clone();
    invoke(&mut c, request, 1);
    let epoch = c.local_services.generation;
    c.center(
        epoch,
        ConnectorEvent::Cancel {
            invocation_id,
            reason: "permission revoked".into(),
        },
    );
    assert!(matches!(take(&mut c).last(), Some(Reply::Cancelled { .. })));
    assert!(c.local_services.waiting.is_none());
    invoke(&mut c, status(&id, true), 2);
    c.center(
        epoch,
        ConnectorEvent::Disconnected {
            reason: "test".into(),
        },
    );
    assert!(c.local_services.waiting.is_none() && c.local_services.host.is_none());
    assert_eq!(c.timer.phase, Phase::Running);
    attach(&mut c);
    c.center(
        epoch,
        ConnectorEvent::Stopped {
            reason: "stale".into(),
        },
    );
    assert_eq!(
        success(invoke(&mut c, status(&id, false), 4000))["remaining_ms"],
        8000
    );
    assert!(send(&mut c, Msg::Tick, 12001));
    assert!(take(&mut c).is_empty());
}
#[test]
fn replay_is_idempotent_and_insufficient_budget_never_holds() {
    let mut c = fixture(true);
    attach(&mut c);
    let mut i = test_invocation("start_timer", json!({"seconds":11}));
    i.idempotency_key = Some("single".into());
    let first = success(invoke(&mut c, i.clone(), 0));
    i.invocation_id = Uuid::new_v4().unwrap();
    assert_eq!(first, success(invoke(&mut c, i, 100)));
    let mut request = status(&first["timer_id"], true);
    request.deadline_unix_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
        + 1000;
    assert_eq!(
        success(invoke(&mut c, request, 1000))["remaining_ms"],
        10_000
    );
    assert!(c.local_services.waiting.is_none());
}

#[test]
fn a_background_cancel_also_stops_the_timer_the_desktop_holds() {
    use crate::alarms::{AlarmMsg, Command, Event, Held};
    let mut app = fixture(false);
    app.timer = Timer::new(600_000);
    app.timer.toggle(Sample::now().ms);
    app.draft = fields(app.timer.duration);
    app.local_services.enabled = true;
    app.local_services.host = Some(Box::new(CenterHost::offline(registry())));
    let mut worker = Background {
        app,
        present: false,
        tasks: Arc::new(TaskHost::spawn().unwrap()),
        waiting: Vec::new(),
        desktop_silent: false,
    };
    let ask = |worker: &mut Background, event| {
        let msg = Msg::Center(worker.app.local_services.generation, Box::new(event));
        let _ = worker.update(BgMsg::App(msg));
    };
    let desktop = |worker: &mut Background, event| {
        let _ = worker.update(BgMsg::App(Msg::Alarm(AlarmMsg::Desktop(event))));
    };
    let display_name = "Clock".into();
    ask(&mut worker, ConnectorEvent::Connected { display_name });
    ask(&mut worker, ConnectorEvent::Registered);
    let list = test_invocation("list_timers", json!({}));
    ask(&mut worker, ConnectorEvent::Invoke(Box::new(list)));
    assert!(take(&mut worker.app).is_empty());

    let (commands, mut sent) = tokio::sync::mpsc::unbounded_channel();
    desktop(&mut worker, Event::Connected(commands));
    let left = 500_000;
    let held = Some(Held { left, after: 0 });
    desktop(&mut worker, Event::List(Vec::new(), false, held));
    let listed = success(take(&mut worker.app));
    let timer = &listed["timers"][0];
    assert!(timer["remaining_ms"].as_u64().unwrap() <= left);

    let cancel = test_invocation("cancel_timer", json!({"timer_id": timer["timer_id"]}));
    ask(&mut worker, ConnectorEvent::Invoke(Box::new(cancel)));
    assert_eq!(success(take(&mut worker.app))["cancelled"], true);
    assert!(matches!(sent.try_recv(), Ok(Command::Timer(0))));
}

#[test]
fn a_cancel_names_the_timer_and_is_refused_once_its_state_changed() {
    let mut c = fixture(false);
    attach(&mut c);
    let id = start(&mut c, 600);
    let arguments = json!({"timer_id": id});
    let ask = test_invocation("cancel_timer", arguments.clone());
    let asked = success(event(
        &mut c,
        ConnectorEvent::Describe(Box::new(ask)),
        1_000,
    ));
    assert_eq!(asked["rows"][0]["value"], fmt(600_000, false));
    assert_eq!(asked["rows"][1]["value"], "Running");

    let mut cancel = test_invocation("cancel_timer", arguments);
    cancel.approved_subject = Some(asked["version"].as_str().unwrap().to_owned());
    c.timer.toggle(2_000);
    rejected(invoke(&mut c, cancel, 2_000));
    assert_eq!(c.timer.phase, Phase::Paused);

    // Without consent to check, the old id still never reaches the person's own timer.
    c.tab = 2;
    send(&mut c, Msg::Reset, 3_000);
    send(&mut c, Msg::TimerToggle, 4_000);
    let old = test_invocation("cancel_timer", json!({"timer_id": id}));
    rejected(invoke(&mut c, old, 5_000));
    assert_eq!(c.timer.phase, Phase::Running);
}
