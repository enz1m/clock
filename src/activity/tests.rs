use super::*;
use tokio::io::{DuplexStream, duplex};

#[test]
fn no_tick_work_and_no_personal_fields_in_two_jobs() {
    let mut t = Timer::new(60000);
    let mut watch = Watch::default();
    let mut jobs = Jobs::default();
    t.toggle(200);
    watch.counter.toggle(200);
    let state = State::of(&t, &watch, 200);
    let commands = jobs.changes(state, 600);
    assert_eq!(commands.len(), 1);
    assert_eq!(
        commands[0],
        json!({"op":"batch","works":[
        {"job":"clock-0-1","state":"running","label":"Timer","visibility":"always","eta_ms":59600},
        {"job":"clock-1-1","state":"running","label":"Stopwatch","visibility":"always"}]})
    );
    for t_ms in 201..60_200 {
        assert_eq!(State::of(&t, &watch, t_ms), state)
    }
    t.toggle(2500);
    watch.counter.toggle(2500);
    let paused = jobs.changes(State::of(&t, &watch, 2500), 2500);
    for job in paused[0]["works"].as_array().unwrap() {
        assert_eq!(job["state"], "paused");
        assert!(job.get("eta_ms").is_none());
    }
    t.toggle(6500);
    watch.reset();
    let resumed = jobs.changes(State::of(&t, &watch, 6500), 6500);
    assert_eq!(resumed[0]["op"], "remove");
    assert_eq!(resumed[1]["works"][0]["eta_ms"], 57_700);
    assert!(t.advance(65_000));
    let done = jobs.changes(State::of(&t, &watch, 65_000), 65_000);
    assert_eq!(done[0]["outcome"], "succeeded");
    assert!(
        jobs.changes(State::of(&t, &watch, 65_001), 65_001)
            .is_empty()
    );
    t.toggle(65_100);
    assert_eq!(
        jobs.changes(State::of(&t, &watch, 65_100), 65_100)[0]["works"][0]["job"],
        "clock-0-2"
    );
    t.reset();
    assert_eq!(
        jobs.changes(State::of(&t, &watch, 65_101), 65_101)[0]["op"],
        "remove"
    );
}

async fn frame(server: &mut BufReader<DuplexStream>) -> Value {
    let mut buf = String::new();
    timeout(Duration::from_secs(2), server.read_line(&mut buf))
        .await
        .unwrap()
        .unwrap();
    serde_json::from_str(&buf).unwrap()
}
async fn reply(server: &mut BufReader<DuplexStream>, line: &str) {
    server
        .get_mut()
        .write_all(format!("{line}\n").as_bytes())
        .await
        .unwrap()
}
#[tokio::test]
async fn invalid_or_oversized_handshake_cannot_receive_job_details() {
    for bad in [r#"{"op":"ready","version":2}"#.to_owned(), "x".repeat(513)] {
        let (_tx, rx) = watch::channel(State([PhaseView::Paused, PhaseView::Off]));
        let (client, s) = duplex(2048);
        let mut server = BufReader::new(s);
        let worker = tokio::spawn(session(client, rx));
        assert_eq!(frame(&mut server).await["op"], "publish");
        reply(&mut server, &bad).await;
        assert!(timeout(IO, worker).await.unwrap().unwrap().is_err());
        let mut tail = String::new();
        assert_eq!(server.read_line(&mut tail).await.unwrap(), 0);
    }
}
