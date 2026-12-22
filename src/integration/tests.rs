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
    let m = Msg::Center(
        c.local_services.generation,
        Box::new(ConnectorEvent::Invoke(Box::new(i))),
    );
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
