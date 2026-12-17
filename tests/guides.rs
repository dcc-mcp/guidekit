use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const BLENDER: &str = include_str!("../examples/blender/guide.json");
const BUDDY: &str = include_str!("../examples/dcc-buddy/guide.json");

fn evaluate(req: &Value) -> Value {
    let input = req.to_string();
    let expected = guidekit::evaluate_json(&input).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_guidekit"))
        .arg("evaluate")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response, serde_json::from_str::<Value>(&expected).unwrap());
    response
}

fn check_course(source: &str, id: &str, order: [&str; 4]) {
    let guide: Value = serde_json::from_str(source).unwrap();
    assert_eq!(guide["id"], id);
    let steps = guide["steps"].as_array().unwrap();
    assert_eq!(steps.len(), order.len());
    let mut req = json!({"guide":guide,"facts":{}});
    for (i, step) in steps.iter().enumerate() {
        let result = evaluate(&req);
        assert_eq!(result["status"], "active");
        assert_eq!(result["step_id"], order[i]);
        assert_eq!(result["instruction"], step["instruction"]);
        if i > 0 {
            assert_eq!(result["event"], "advanced");
        }
        req["facts"][step["condition"].as_str().unwrap()] = json!(true);
        req["previous_step"] = step["id"].clone();
    }
    assert_eq!(
        evaluate(&req),
        json!({"status":"completed","step_id":null,"event":"completed"})
    );
    req["facts"] = json!({});
    let recovered = evaluate(&req);
    assert_eq!(recovered["event"], "recovery");
    assert_eq!(recovered["step_id"], order[0]);
}

#[test]
fn blender_column() {
    check_course(
        BLENDER,
        "blender.column",
        ["plane", "edit", "extrude", "finish"],
    );
}

#[test]
fn buddy_first_connection() {
    check_course(
        BUDDY,
        "dcc-buddy-first-connection",
        ["detect", "select", "connect", "verify"],
    );
}

#[test]
fn published_buddy_request_matches_guide() {
    let mut req: Value =
        serde_json::from_str(include_str!("../examples/dcc-buddy/request.json")).unwrap();
    assert_eq!(req["guide"], serde_json::from_str::<Value>(BUDDY).unwrap());
    let result = evaluate(&req);
    assert_eq!(result["step_id"], "verify");
    assert_eq!(result["event"], "advanced");
    req["facts"]["dcc.verified"] = json!(true);
    assert_eq!(evaluate(&req)["status"], "completed");
    req["facts"]["dcc.selected"] = json!(false);
    let result = evaluate(&req);
    assert_eq!(result["step_id"], "select");
    assert_eq!(result["event"], "recovery");
}
