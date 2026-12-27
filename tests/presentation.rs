use guidekit::presentation::{HANDWRITING_FONT_STACK, SYSTEM_FONT_STACK};
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const FIXTURE: &str = include_str!("../fixtures/presentation-drag-preview.json");

fn render_cli(req: &Value) -> Value {
    let input = req.to_string();
    let expected = guidekit::render_presentation_json(&input).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_guidekit"))
        .arg("render")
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

#[test]
fn shared_fixture_renders_circle_note_and_gesture_inertly() {
    let req: Value = serde_json::from_str(FIXTURE).unwrap();
    let out = render_cli(&req);
    assert_eq!(out["status"], "rendered");
    assert_eq!(out["input_passthrough"], true);
    assert_eq!(out["hidden_anchors"], json!([]));

    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["kind"], "circle");
    assert_eq!(items[1]["kind"], "note");
    assert_eq!(items[1]["heading_font"], HANDWRITING_FONT_STACK);
    assert_eq!(items[1]["body_font"], SYSTEM_FONT_STACK);
    assert_eq!(items[2]["kind"], "gesture");
    assert_eq!(items[2]["animated"], true);
    assert_eq!(items[2]["ghost_pointer"], json!({"x": 460.0, "y": 310.0}));
}

#[test]
fn moving_resizing_missing_anchor_and_clipping() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["targets"]["control.extrude"] = json!({"x": 1240.0, "y": 300.0, "width": 100.0, "height": 50.0});
    let out = render_cli(&req);
    let circle_bounds = &out["items"][0]["bounds"];
    // Clipped to surface width 1280.0
    assert_eq!(circle_bounds["x"], 1232.0);
    assert_eq!(circle_bounds["width"], 48.0);

    // Lost anchor hides dependent marks without failing
    req["targets"].as_object_mut().unwrap().remove("control.extrude");
    let hidden = render_cli(&req);
    assert_eq!(hidden["items"].as_array().unwrap().len(), 0);
    assert_eq!(hidden["hidden_anchors"].as_array().unwrap().len(), 3);
}

#[test]
fn cancellation_and_stale_frame_rejection() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    for reason in ["stop", "takeover", "step_change"] {
        req["cancel_reason"] = json!(reason);
        req["generation"] = json!(5);
        let cleared = render_cli(&req);
        assert_eq!(cleared["status"], "cleared");
        assert_eq!(cleared["cancel_reason"], reason);
        assert_eq!(cleared["generation"], 6);
        assert_eq!(cleared["items"], json!([]));
    }

    // Late frame with older generation cannot restore marks
    req["cancel_reason"] = Value::Null;
    req["generation"] = json!(4);
    req["current_generation"] = json!(6);
    let stale = render_cli(&req);
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["generation"], 6);
    assert_eq!(stale["items"], json!([]));
}

#[test]
fn themes_reduced_motion_and_scaling() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["reduced_motion"] = json!(true);
    for theme in ["light", "dark"] {
        for scale in [1.0, 1.5, 2.0] {
            req["surface"]["theme"] = json!(theme);
            req["surface"]["scale"] = json!(scale);
            let out = render_cli(&req);
            assert_eq!(out["tokens"]["theme"], theme);
            assert_eq!(out["scale"], scale);
            assert_eq!(out["items"][0]["stroke_width"], 2.0 * scale);
            assert_eq!(out["items"][2]["animated"], false);
            assert!(out["items"][2]["ghost_pointer"].is_null());
        }
    }

    req["surface"]["scale"] = json!(1.25);
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());
}

#[test]
fn rejects_unknown_fields_and_invalid_version() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["contract"]["version"] = json!(2);
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());

    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["contract"]["marks"][0]["exec"] = json!("forbidden");
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());
}
