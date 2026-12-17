use guidekit::runtime::{Runtime, Session};
use serde_json::{json, Value};
const COURSE: &str = include_str!("../examples/static-client/course.json");

fn start() -> Runtime {
    Runtime::start(serde_json::from_str(COURSE).unwrap(), "local".into(), 1000).unwrap()
}
fn send(rt: &mut Runtime, now: u64, input: Value) -> bool {
    let event = json!({"binding":rt.binding(),"input":input});
    rt.apply(now, serde_json::from_value(event).unwrap())
        .is_ok()
}
fn handoff() -> Runtime {
    let mut r = start();
    assert!(send(
        &mut r,
        1000,
        json!({"kind":"fact","name":"desk","value":true})
    ));
    assert!(!send(
        &mut r,
        1000,
        json!({"kind":"handoff.start","target":"unregistered"})
    ));
    assert!(send(
        &mut r,
        1000,
        json!({"kind":"handoff.start","target":"settings"})
    ));
    r
}
#[test]
fn rejects_wrong_bindings_and_private_payloads() {
    let r = handoff();
    let mut s = Session::default();
    let request = json!({"op":"restore","journal":r.save(),"now":1001});
    assert_eq!(s.handle(&request.to_string())["ok"], true);
    assert_eq!(s.handle(&request.to_string())["ok"], false);
    let mut req = json!({"op":"event","now":1001,"event":{"binding":r.binding(),"input":{"kind":"surface.enter"}}});
    for (k, v) in [
        ("v", json!(2)),
        ("surface", json!("client")),
        ("step_id", json!("other")),
        ("session_id", json!("other")),
        ("guide_id", json!("other")),
        ("checkpoint", json!(0)),
        ("seq", json!(99)),
        ("correlation_id", json!(1)),
        ("expires_at", Value::Null),
    ] {
        let mut bad = req.clone();
        bad["event"]["binding"][k] = v;
        assert_eq!(s.handle(&bad.to_string())["ok"], false, "{k}");
    }
    for input in [
        json!({"kind":"surface.enter","extra":"discard-me"}),
        json!({"kind":"fact","name":"desk","value":"discard-me"}),
        json!({"kind":"unknown"}),
    ] {
        let mut bad = req.clone();
        bad["event"]["input"] = input;
        let reply = s.handle(&bad.to_string());
        assert_eq!(reply["ok"], false);
        assert!(!reply.to_string().contains("discard-me"));
    }
    assert_eq!(s.handle(&req.to_string())["ok"], true);
    assert_eq!(s.handle(&req.to_string())["ok"], false);
    req["event"]["input"] = json!({"kind":"checkpoint"});
    assert_eq!(s.handle(&req.to_string())["ok"], false);
    assert!(!s
        .handle(r#"{"op":"save"}"#)
        .to_string()
        .contains("discard-me"));
}
#[test]
fn pause_restore_expire_and_retry() {
    let mut r = handoff();
    let transfer = r.binding();
    assert!(send(&mut r, 1010, json!({"kind":"session.pause"})));
    assert!(!send(&mut r, 1020, json!({"kind":"surface.enter"})));
    let mut restored =
        Runtime::restore(serde_json::from_value(json!(r.save())).unwrap(), 1020).unwrap();
    assert_eq!(r.state(), restored.state());
    assert!(send(&mut restored, 2000, json!({"kind":"session.resume"})));
    assert_eq!(transfer.expires_at, restored.binding().expires_at);
    assert!(!send(
        &mut restored,
        301000,
        json!({"kind":"surface.enter"})
    ));
    assert_eq!(restored.state()["status"], "expired");
    assert_eq!(restored.binding().surface, "client");
    assert!(restored.tick(2000).is_err());
    assert!(send(&mut restored, 301001, json!({"kind":"session.retry"})));
    assert!(send(
        &mut restored,
        301002,
        json!({"kind":"handoff.start","target":"settings"})
    ));
    assert_ne!(restored.binding().correlation_id, transfer.correlation_id);
    assert_eq!(
        restored.state(),
        Runtime::restore(
            serde_json::from_value(json!(restored.save())).unwrap(),
            301002
        )
        .unwrap()
        .state()
    );
}
#[test]
fn verification_is_separate_and_consumed_once() {
    let mut r = handoff();
    let correlation = r.binding().correlation_id;
    assert!(send(&mut r, 1001, json!({"kind":"surface.enter"})));
    assert!(!send(
        &mut r,
        1002,
        json!({"kind":"fact","name":"enabled","value":false})
    ));
    assert!(send(
        &mut r,
        1002,
        json!({"kind":"fact","name":"enabled","value":true})
    ));
    assert!(send(
        &mut r,
        1003,
        json!({"kind":"handoff.return","target":"client"})
    ));
    assert_eq!(r.binding().correlation_id, correlation);
    assert!(send(&mut r, 1004, json!({"kind":"surface.enter"})));
    assert!(!send(&mut r, 1005, json!({"kind":"verification.success"})));
    assert!(send(&mut r, 1006, json!({"kind":"verification.request"})));
    let old = r.binding();
    assert!(send(&mut r, 1007, json!({"kind":"verification.failure"})));
    assert!(send(&mut r, 1008, json!({"kind":"session.retry"})));
    assert!(send(&mut r, 1009, json!({"kind":"verification.request"})));
    assert_ne!(r.binding().correlation_id, old.correlation_id);
    assert!(send(&mut r, 1010, json!({"kind":"verification.success"})));
    assert_eq!(r.state()["status"], "completed");
    assert!(!send(&mut r, 1011, json!({"kind":"verification.success"})));
    assert!(send(&mut r, 1012, json!({"kind":"session.replay"})));
    assert_eq!(r.state()["facts"], json!([]));
    assert_ne!(start().binding(), r.binding());
}
#[test]
fn rejects_bad_routes_and_untrusted_scripts() {
    let original: Value = serde_json::from_str(COURSE).unwrap();
    for (ptr, value) in [
        ("/steps/2/surface", json!("wrong")),
        ("/steps/3/target", json!("settings")),
        ("/steps/4/kind", json!("fact")),
        ("/steps/0/id", json!("back")),
    ] {
        let mut guide = original.clone();
        *guide.pointer_mut(ptr).unwrap() = value;
        assert!(Runtime::start(
            serde_json::from_value(guide).unwrap(),
            "session".into(),
            1000
        )
        .is_err());
    }
    let mut injection = original;
    injection["steps"][0]["exec"] = json!("forbidden");
    let request = json!({"op":"start","guide":injection,"now":0,"session_id":"test"});
    assert_eq!(Session::default().handle(&request.to_string())["ok"], false);
}
