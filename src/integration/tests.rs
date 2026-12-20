use super::*;
use crate::tests::{click, fixture, send};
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
fn registry_matches_center_app_and_scoped_authority() {
    let spec = registry().registration(metadata()).unwrap();
    assert_eq!(spec.app.id, APP_ID);
    assert_eq!(spec.functions.len(), 4);
    for f in &spec.functions {
        assert_eq!(f.input_schema["additionalProperties"], false);
        assert_eq!(f.output_schema["additionalProperties"], false);
        assert!(f.max_result_bytes <= 1024);
        match f.id.as_str() {
            "start_timer" => {
                assert_eq!(f.title, "Start a timer");
                assert!(f.description.starts_with("Start a countdown in Clock"));
                assert_eq!(f.risk, FunctionRisk::Mutating);
                assert_eq!(f.allowed_consent, vec![ConsentScope::Once]);
            }
            "timer_status" => {
                assert_eq!(f.title, "Check a timer");
                assert_eq!(f.risk, FunctionRisk::SensitiveRead);
                assert!(f.supports_cancellation);
            }
            "list_timers" => {
                assert_eq!(f.risk, FunctionRisk::SensitiveRead);
            }
            "cancel_timer" => {
                assert_eq!(f.risk, FunctionRisk::Destructive);
                assert_eq!(f.allowed_consent, vec![ConsentScope::Once]);
            }
            _ => panic!("no extra action"),
        }
    }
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
fn short_wait_finishes_once_off_tab_and_leaks_no_other_timers() {
    let mut c = fixture(false);
    attach(&mut c);
    let id = start(&mut c, 3);
    assert!(matches!(
        invoke(&mut c, status(&id, true), 100).last(),
        Some(Reply::Accepted { .. })
    ));
    let mut other = status(&id, false);
    other.caller.credential_id = "agent.other".into();
    rejected(invoke(&mut c, other, 150));
    rejected(invoke(&mut c, status(&json!("unknown"), false), 150));
    assert_eq!(
        success(invoke(&mut c, status(&id, true), 200))["remaining_ms"],
        2800
    );
    send(&mut c, Msg::Help, 300);
    assert_eq!(c.cadence(), None);
    assert!(!send(&mut c, Msg::Tick, 2999));
    assert!(take(&mut c).is_empty());
    assert!(send(&mut c, Msg::Tick, 3000));
    assert_eq!(success(take(&mut c))["state"], "finished");
    assert!(!send(&mut c, Msg::Tick, 3200));
    assert!(take(&mut c).is_empty());
    send(&mut c, Msg::Back, 3300);
    send(&mut c, Msg::TimerToggle, 3400);
    assert_eq!(c.timer.phase, Phase::Running);
    let done = success(invoke(&mut c, status(&id, false), 3600));
    assert_eq!(done["state"], "finished");
    assert_eq!(done["remaining_ms"], 0);
    assert!(
        !serde_json::to_string(&c.snapshot())
            .unwrap()
            .contains(id.as_str().unwrap())
    );
}
#[test]
fn busy_pause_extend_reset_and_long_timer_no_wait() {
    let mut c = fixture(true);
    attach(&mut c);
    let id = start(&mut c, 10);
    rejected(invoke(
        &mut c,
        test_invocation("start_timer", json!({"seconds":1})),
        100,
    ));
    invoke(&mut c, status(&id, true), 200);
    click(&mut c, "primary", 400);
    assert_eq!(success(take(&mut c))["state"], "paused");
    rejected(invoke(
        &mut c,
        test_invocation("start_timer", json!({"seconds":1})),
        500,
    ));
    click(&mut c, "primary", 600);
    invoke(&mut c, status(&id, true), 700);
    click(&mut c, "add-minute", 1200);
    assert_eq!(success(take(&mut c))["remaining_ms"], 69_000);
    assert_eq!(
        success(invoke(&mut c, status(&id, true), 1400))["state"],
        "running"
    );
    click(&mut c, "timer-reset", 2000);
    assert_eq!(
        success(invoke(&mut c, status(&id, false), 2400))["state"],
        "cancelled"
    );
    let mut c = fixture(false);
    attach(&mut c);
    let id = start(&mut c, MAX_MS / 1000);
    assert_eq!(
        success(invoke(&mut c, status(&id, true), 5))["remaining_ms"],
        MAX_MS - 5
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
fn no_registration_means_no_center_action_and_no_cross_generation_replies() {
    let mut c = fixture(false);
    c.local_services.enabled = true;
    c.local_services.host = Some(Box::new(CenterHost::offline(registry())));
    let request = test_invocation("start_timer", json!({"seconds":5}));
    assert!(invoke(&mut c, request, 0).is_empty());
    assert_eq!(c.timer.phase, Phase::Ready);
    attach(&mut c);
    let id = start(&mut c, 8);
    invoke(&mut c, status(&id, true), 2);
    send(&mut c, Msg::Reset, 100);
    assert_eq!(success(take(&mut c))["state"], "cancelled");
    send(&mut c, Msg::TimerToggle, 200);
    assert!(send(&mut c, Msg::Tick, 8200));
    assert!(take(&mut c).is_empty());
}
