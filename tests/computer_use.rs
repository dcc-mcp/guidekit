//! Computer-use marks: presented pointer, click ripple, spotlight, motion
//! curves, screenshot-pixel coordinates, capture hints and freshness gating.
use guidekit::presentation::Motion;
use serde_json::{json, Value};

fn surface() -> Value {
    json!({"id":"display.primary","clip":{"x":0,"y":0,"width":1920,"height":1080},"scale":1.0,"theme":"dark"})
}

fn mark(marks: Value, extra: Value) -> Result<Value, String> {
    let mut req = json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "guide_id": "cua",
        "step_id": "step",
        "surface": surface(),
        "targets": {"save": {"x": 1480, "y": 80, "width": 96, "height": 40}},
        "marks": marks,
        "generation": 3,
        "current_generation": 2
    });
    for (k, v) in extra.as_object().unwrap() {
        req[k] = v.clone();
    }
    guidekit::render_agent_mark_json(&req.to_string()).map(|s| serde_json::from_str(&s).unwrap())
}

#[test]
fn spring_defaults_match_the_documented_settle_time() {
    // response 0.34 s and damping 0.74 give alpha = 13.675/s: ln(1000)/alpha = 505 ms.
    assert_eq!(Motion::DEFAULT.settle_ms(), Some(505));
    assert_eq!(Motion::Critical { omega: 7.0 }.settle_ms(), Some(1319));
    assert_eq!(Motion::Linear { speed: 900.0 }.settle_ms(), None);
    assert_eq!(Motion::Instant.settle_ms(), Some(0));
}

#[test]
fn pointer_resolves_anchor_or_position_and_declares_motion() {
    let out = mark(
        json!([
            {"kind": "pointer", "id": "agent", "anchor": {"target_id": "save"}, "state": "press", "button": "left", "label": "Saving"},
            {"kind": "pointer", "id": "free", "position": {"x": 500, "y": 500}, "angle": -15, "motion": {"kind": "critical", "omega": 10}}
        ]),
        json!({"coordinate_space": "normalized_1000"}),
    )
    .unwrap();
    let anchored = &out["items"][0];
    assert_eq!(anchored["kind"], "pointer");
    assert_eq!(anchored["position"], json!({"x": 1528.0, "y": 100.0}));
    assert_eq!(anchored["state"], "press");
    assert_eq!(anchored["button"], "left");
    assert_eq!(
        anchored["motion"],
        json!({"kind": "spring", "response": 0.34, "damping": 0.74})
    );
    assert_eq!(anchored["settle_ms"], 505);
    assert_eq!(out["items"][1]["position"], json!({"x": 960.0, "y": 540.0}));
    assert_eq!(out["items"][1]["angle"], -15.0);
    assert_eq!(out["items"][1]["settle_ms"], 923);

    let calm = mark(
        json!([{"kind": "pointer", "id": "agent", "anchor": {"target_id": "save"}}]),
        json!({"reduced_motion": true}),
    )
    .unwrap();
    assert_eq!(calm["items"][0]["motion"], json!({"kind": "instant"}));
    assert_eq!(calm["items"][0]["settle_ms"], 0);

    let lost = mark(
        json!([{"kind": "pointer", "id": "agent", "anchor": {"target_id": "gone"}}]),
        json!({}),
    )
    .unwrap();
    assert_eq!(lost["items"], json!([]));
    assert_eq!(lost["hidden_anchors"], json!(["gone"]));
}

#[test]
fn ripple_and_spotlight_follow_scale_motion_and_layering() {
    let out = mark(
        json!([
            {"kind": "ripple", "id": "tap", "anchor": {"target_id": "save"}},
            {"kind": "spotlight", "id": "focus", "anchor": {"target_id": "save"}, "dim": 0.4}
        ]),
        json!({"surface": {"id":"display.primary","clip":{"x":0,"y":0,"width":1920,"height":1080},"scale":2.0,"theme":"light"}}),
    )
    .unwrap();
    // The scrim is always drawn first, under every other mark.
    assert_eq!(out["items"][0]["kind"], "spotlight");
    assert_eq!(
        out["items"][0]["hole"],
        json!({"x": 1472.0, "y": 72.0, "width": 112.0, "height": 56.0})
    );
    assert_eq!(out["items"][0]["dim"].as_f64().unwrap() as f32, 0.4);
    let ripple = &out["items"][1];
    assert_eq!(ripple["center"], json!({"x": 1528.0, "y": 100.0}));
    assert_eq!(ripple["radius"], 48.0);
    assert_eq!(ripple["duration_ms"], 450);
    assert_eq!(ripple["animated"], true);
    assert_eq!(ripple["color"], "#2563EB");

    let still = mark(
        json!([{"kind": "ripple", "id": "tap", "position": {"x": 10, "y": 10}}]),
        json!({"reduced_motion": true}),
    )
    .unwrap();
    assert_eq!(still["items"][0]["animated"], false);

    let two = json!([
        {"kind": "spotlight", "id": "a", "anchor": {"target_id": "save"}},
        {"kind": "spotlight", "id": "b", "anchor": {"target_id": "save"}}
    ]);
    assert!(mark(two, json!({}))
        .unwrap_err()
        .contains("at most one spotlight"));

    let off = mark(
        json!([{"kind": "spotlight", "id": "a", "anchor": {"target_id": "far"}}]),
        json!({"targets": {"far": {"x": 5000, "y": 5000, "width": 10, "height": 10}}}),
    )
    .unwrap();
    assert_eq!(off["items"], json!([]));
}

#[test]
fn picture_pixels_map_through_the_observation_size() {
    let out = mark(
        json!([
            {"kind": "brush", "id": "ink", "points": [{"x": 0, "y": 0}, {"x": 640, "y": 360}]},
            {"kind": "ripple", "id": "tap", "position": {"x": 1280, "y": 720}}
        ]),
        json!({"coordinate_space": "picture_px", "picture": {"width": 1280, "height": 720}}),
    )
    .unwrap();
    assert_eq!(
        out["items"][0]["segments"][0],
        json!([{"x": 0.0, "y": 0.0}, {"x": 960.0, "y": 540.0}])
    );
    assert_eq!(out["items"][1]["center"], json!({"x": 1920.0, "y": 1080.0}));

    let missing = mark(
        json!([{"kind": "ripple", "id": "tap", "position": {"x": 1, "y": 1}}]),
        json!({"coordinate_space": "picture_px"}),
    );
    assert!(missing.unwrap_err().contains("picture"));
    let outside = mark(
        json!([{"kind": "ripple", "id": "tap", "position": {"x": 1281, "y": 1}}]),
        json!({"coordinate_space": "picture_px", "picture": {"width": 1280, "height": 720}}),
    );
    assert!(outside.is_err());

    let mut stream = guidekit::InkStream::default();
    let open = json!({"seq":1,"op":"open","protocol":"guidekit.ink.v1","surface":surface(),"coordinate_space":"picture_px"});
    let reply: Value = serde_json::from_str(&stream.process_json(&open.to_string())).unwrap();
    assert_eq!(reply["status"], "error");
}

#[test]
fn capture_hint_is_echoed_only_when_requested() {
    let marks = json!([{"kind": "ripple", "id": "tap", "position": {"x": 10, "y": 10}}]);
    assert!(mark(marks.clone(), json!({}))
        .unwrap()
        .get("capture")
        .is_none());
    let out = mark(marks, json!({"capture": "exclude"})).unwrap();
    assert_eq!(out["capture"], "exclude");
}

fn call(arguments: Value, context_extra: Value) -> Value {
    let mut context = json!({
        "guide_id": "cua",
        "step_id": "step",
        "surface": surface(),
        "generation": 5,
        "targets": {"save": {"x": 1480, "y": 80, "width": 96, "height": 40}}
    });
    for (k, v) in context_extra.as_object().unwrap() {
        context[k] = v.clone();
    }
    let input = json!({"protocol": "guidekit.tool-call.v1", "tool": "guidekit_mark_show", "arguments": arguments, "context": context});
    serde_json::from_str(&guidekit::call_agent_tool_json(&input.to_string()).unwrap()).unwrap()
}

#[test]
fn tool_calls_refuse_stale_observations_and_unsupported_kinds() {
    let pointer = json!([{"kind": "pointer", "id": "agent", "anchor": {"target_id": "save"}}]);
    let stale = call(
        json!({"marks": pointer, "frame_id": "f41"}),
        json!({"frame_id": "f42"}),
    );
    assert_eq!(stale["is_error"], true);
    assert!(stale["error"]
        .as_str()
        .unwrap()
        .contains("stale observation"));

    let fresh = call(
        json!({"marks": pointer, "frame_id": "f42"}),
        json!({"frame_id": "f42", "capture": "exclude"}),
    );
    assert_eq!(fresh["is_error"], false);
    assert_eq!(fresh["report"]["frame_id"], "f42");
    assert_eq!(fresh["frame"]["capture"], "exclude");

    let limited = call(
        json!({"marks": pointer}),
        json!({"supported_kinds": ["circle", "note"]}),
    );
    assert_eq!(limited["is_error"], true);
    assert!(limited["error"]
        .as_str()
        .unwrap()
        .contains("cannot draw pointer"));

    let picture = call(
        json!({"coordinate_space": "picture_px", "marks": [{"kind": "ripple", "id": "tap", "position": {"x": 640, "y": 360}}]}),
        json!({"picture": {"width": 1280, "height": 720}}),
    );
    assert_eq!(
        picture["frame"]["items"][0]["center"],
        json!({"x": 960.0, "y": 540.0})
    );
}
