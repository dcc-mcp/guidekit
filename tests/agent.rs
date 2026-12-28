use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn request() -> Value {
    json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "guide_id": "agent.lesson",
        "step_id": "step.annotate",
        "surface": {
            "id": "display.primary",
            "clip": {"x": 0.0, "y": 0.0, "width": 200.0, "height": 120.0},
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "save": {"x": 140.0, "y": 20.0, "width": 40.0, "height": 20.0}
        },
        "marks": [
            {
                "kind": "brush",
                "id": "brush.1",
                "points": [{"x": -20.0, "y": 40.0}, {"x": 40.0, "y": 40.0}, {"x": 220.0, "y": 40.0}],
                "width": 6.0,
                "color": "accent",
                "opacity": 0.75,
                "cap": "round",
                "join": "round"
            },
            {
                "kind": "text",
                "id": "text.1",
                "position": {"x": 20.0, "y": 80.0},
                "text": "手写提示",
                "font": "handwriting",
                "font_size": 24.0,
                "color": "stroke",
                "max_width": 160.0
            },
            {
                "kind": "note",
                "id": "note.1",
                "anchor": {"target_id": "save"},
                "heading": "Save",
                "body": "Click this button when ready."
            }
        ],
        "generation": 2
    })
}

fn run_cli(mode: &str, request: Option<&Value>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_guidekit"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(request) = request {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(request.to_string().as_bytes())
            .unwrap();
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn agent_sdk_renders_brush_handwriting_and_target_note() {
    let req = request();
    let direct: Value =
        serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap()).unwrap();
    let cli = run_cli("mark", Some(&req));
    assert_eq!(direct, cli);
    assert_eq!(direct["protocol"], "guidekit.agent-mark.v1");
    assert_eq!(direct["operation"], "show");
    assert_eq!(direct["input_passthrough"], true);
    assert_eq!(direct["items"][0]["kind"], "brush");
    assert_eq!(direct["items"][0]["stroke_width"], 6.0);
    assert_eq!(direct["items"][0]["stroke_color"], "#1559BC");
    assert_eq!(
        direct["items"][0]["segments"][0][0],
        json!({"x": 0.0, "y": 40.0})
    );
    assert_eq!(direct["items"][1]["kind"], "text");
    assert_eq!(direct["items"][1]["font"], "handwriting");
    assert!(direct["items"][1]["font_family"]
        .as_str()
        .unwrap()
        .starts_with("\"Buddy Ink\""));
    assert_eq!(direct["items"][2]["kind"], "note");
}

#[test]
fn agent_sdk_clear_requires_reason_and_clears_marks() {
    let mut req = request();
    req["operation"] = json!("clear");
    req["reason"] = json!("takeover");
    req["generation"] = json!(3);
    let cleared: Value =
        serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap()).unwrap();
    assert_eq!(cleared["status"], "cleared");
    assert_eq!(cleared["operation"], "clear");
    assert_eq!(cleared["cancel_reason"], "takeover");
    assert_eq!(cleared["generation"], 4);
    assert_eq!(cleared["items"], json!([]));

    req.as_object_mut().unwrap().remove("reason");
    assert!(guidekit::render_agent_mark_json(&req.to_string()).is_err());
}

#[test]
fn agent_sdk_preserves_late_frame_protection() {
    let mut req = request();
    req["current_generation"] = json!(4);
    let stale: Value =
        serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap()).unwrap();
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["generation"], 4);
    assert_eq!(stale["items"], json!([]));
}

#[test]
fn agent_generation_boundary_after_cancellation() {
    let mut req = request();
    req["operation"] = json!("clear");
    req["generation"] = json!(5);
    req["current_generation"] = json!(5);
    req["reason"] = json!("takeover");
    let clear = run_cli("mark", Some(&req));
    assert_eq!(clear["status"], "cleared");
    assert_eq!(clear["generation"], 6);
    req["current_generation"] = clear["generation"].clone();
    req["operation"] = json!("show");
    req.as_object_mut().unwrap().remove("reason");
    // The generation returned by clear is reserved. A changed payload with
    // that exact generation must not restore any ink.
    for (generation, expected) in [(5, "stale"), (6, "stale"), (7, "rendered")] {
        req["generation"] = json!(generation);
        req["marks"][1]["text"] = json!(format!("generation {generation}"));
        let frame = run_cli("mark", Some(&req));
        let direct: Value =
            serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap())
                .unwrap();
        assert_eq!(frame, direct);
        assert_eq!(frame["status"], expected);
        if expected == "stale" {
            assert_eq!(frame["items"], json!([]));
        } else {
            assert_eq!(frame["items"][1]["text"], req["marks"][1]["text"]);
        }
    }
}

#[test]
fn agent_older_clear_is_authoritative_even_with_invalid_normalized_points() {
    let mut req = request();
    req["operation"] = json!("clear");
    req["coordinate_space"] = json!("normalized_1000");
    req["marks"][0]["points"][0]["x"] = json!(9999);
    for reason in ["stop", "takeover", "step_change"] {
        req["reason"] = json!(reason);
        for (requested, current, expected) in [
            (4, 5, 6),
            (5, 5, 6),
            (10, 5, 11),
            (0, 0, 1),
            (4, u64::MAX - 1, u64::MAX),
            (1, u64::MAX, u64::MAX),
            (u64::MAX, 3, u64::MAX),
        ] {
            req["generation"] = json!(requested);
            req["current_generation"] = json!(current);
            let result = run_cli("mark", Some(&req));
            assert_eq!(result["status"], "cleared");
            assert_eq!(result["generation"], expected);
            assert_eq!(result["cancel_reason"], reason);
            assert_eq!(result["items"], json!([]));
        }
    }
}

#[test]
fn equal_show_skips_geometry_but_never_allows_exhausted_generation() {
    let mut req = request();
    req["coordinate_space"] = json!("normalized_1000");
    req["marks"][0]["points"][0]["x"] = json!(9999);
    for n in [0, 5, u64::MAX - 1] {
        req["generation"] = json!(n);
        req["current_generation"] = json!(n);
        let result: Value =
            serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap())
                .unwrap();
        assert_eq!(result["status"], "stale");
        assert_eq!(result["generation"], n);
        assert_eq!(result["items"], json!([]));
    }
    let mut valid = request();
    valid["generation"] = json!(u64::MAX);
    valid["current_generation"] = json!(u64::MAX);
    assert!(guidekit::render_agent_mark_json(&valid.to_string()).is_err());
}

#[test]
fn surface_space_never_adds_nonzero_clip_origin_twice() {
    let mut req = request();
    req["surface"]["clip"] = json!({"x":100,"y":40,"width":100,"height":100});
    req["surface"]["device_pixel_ratio"] = json!(1.5);
    req["marks"] =
        json!([{"kind":"polyline","id":"outside","points":[{"x":0,"y":0},{"x":50,"y":50}]}]);
    assert_eq!(run_cli("mark", Some(&req))["items"], json!([]));
    req["coordinate_space"] = json!("surface");
    req["marks"] = json!([
        {"kind":"polyline","id":"line","points":[{"x":50,"y":80},{"x":140,"y":80}]},
        {"kind":"brush","id":"ink","points":[{"x":100,"y":40},{"x":150,"y":110}]},
        {"kind":"text","id":"caption","position":{"x":118,"y":49},"text":"Hi"}]);
    let result = run_cli("mark", Some(&req));
    assert_eq!(
        result["items"][0]["segments"][0],
        json!([{"x":100.0,"y":80.0},{"x":140.0,"y":80.0}])
    );
    assert_eq!(
        result["items"][1]["segments"][0][0],
        json!({"x":100.0,"y":40.0})
    );
    assert_eq!(result["items"][2]["position"], json!({"x":118.0,"y":49.0}));
    let legacy = json!({"contract":{"version":1,"guide_id":"legacy","step_id":"position","marks":req["marks"]},
        "surface":req["surface"],"targets":{},"generation":1});
    assert_eq!(run_cli("render", Some(&legacy))["items"], result["items"]);
}

#[test]
fn advertised_entrypoints_match_real_generation_boundaries() {
    let caps = run_cli("capabilities", None);
    assert_eq!(caps["generation"]["applies_to"], "guidekit.agent-mark.v1");
    assert_eq!(caps["entrypoints"]["stream"]["counter"], "seq");
    assert_eq!(caps["entrypoints"]["stream"]["duplicate"], "error");
    for (mode, equals, older) in [
        ("render", "rendered", "stale"),
        ("mark", "stale", "cleared"),
    ] {
        let meta = &caps["entrypoints"][mode];
        assert_eq!(meta["command"], format!("guidekit {mode}"));
        assert_eq!(meta["counter"], "generation");
        assert_eq!(meta["equal_show"], equals);
        assert_eq!(meta["older_cancel"], older);
        for (generation, clear, status, last) in [
            (4, false, "stale", 5),
            (5, false, equals, 5),
            (6, false, "rendered", 6),
            (4, true, older, if mode == "render" { 5 } else { 6 }),
            (5, true, "cleared", 6),
            (6, true, "cleared", 7),
        ] {
            let mut r = if mode == "render" {
                serde_json::from_str(include_str!("../fixtures/presentation-drag-preview.json"))
                    .unwrap()
            } else {
                request()
            };
            r["generation"] = json!(generation);
            r["current_generation"] = json!(5);
            if clear {
                if mode == "render" {
                    r["cancel_reason"] = json!("stop");
                } else {
                    r["operation"] = json!("clear");
                    r["reason"] = json!("stop");
                }
            }
            let result = run_cli(mode, Some(&r));
            assert_eq!(result["status"], status);
            assert_eq!(result["generation"], last);
            assert_eq!(
                result["items"].as_array().unwrap().is_empty(),
                status != "rendered"
            );
            assert_eq!(
                result["cancel_reason"],
                if status == "cleared" {
                    json!("stop")
                } else {
                    Value::Null
                }
            );
        }
    }
}

#[test]
fn capabilities_are_discoverable_from_cli_and_library() {
    let direct: Value = serde_json::from_str(&guidekit::agent_capabilities_json()).unwrap();
    let cli = run_cli("capabilities", None);
    assert_eq!(direct, cli);
    assert_eq!(direct["protocol"], "guidekit.agent-mark.v1");
    assert_eq!(direct["safety"]["input_execution"], false);
    assert_eq!(direct["generation"]["show_must_exceed_current"], true);
    assert_eq!(direct["stream"]["protocol"], guidekit::INK_PROTOCOL);
    assert_eq!(direct["stream"]["sequence"]["strict"], true);
    assert_eq!(direct["stream"]["write"]["font"], "handwriting");
    assert_eq!(direct["stream"]["panel"]["display"], "all lines together");
    assert_eq!(direct["stream"]["reply"]["font"], "system");
    assert_eq!(direct["stream"]["max_sweeps_per_event"], 128);
    assert!(direct["coordinates"]["surface"]
        .as_str()
        .unwrap()
        .contains("one logical origin"));
    let kinds: Vec<&str> = direct["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| mark["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"brush"));
    assert!(kinds.contains(&"text"));
    assert!(kinds.contains(&"note"));
}

#[test]
fn agent_sdk_rejects_invalid_style_without_touching_existing_renderer() {
    let mut req = request();
    req["marks"][0]["color"] = json!("url(javascript:bad)");
    assert!(guidekit::render_agent_mark_json(&req.to_string()).is_err());

    let old = json!({
        "contract": {
            "version": 1,
            "guide_id": "legacy",
            "step_id": "step.1",
            "marks": [{
                "kind": "polyline",
                "id": "line.1",
                "points": [{"x": 0.0, "y": 10.0}, {"x": 20.0, "y": 10.0}]
            }]
        },
        "surface": {
            "id": "display.primary",
            "clip": {"x": 0.0, "y": 0.0, "width": 40.0, "height": 40.0},
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {},
        "generation": 1
    });
    let old_out: Value =
        serde_json::from_str(&guidekit::render_presentation_json(&old.to_string()).unwrap())
            .unwrap();
    assert_eq!(old_out["items"][0]["kind"], "polyline");
    assert_eq!(old_out["items"][0]["stroke_width"], 2.0);
}

#[test]
fn agent_sdk_maps_normalized_points_and_preserves_device_pixel_ratio() {
    let req = json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "coordinate_space": "normalized_1000",
        "guide_id": "agent.normalized",
        "step_id": "step.1",
        "surface": {
            "id": "display.primary",
            "clip": {"x": 100.0, "y": 40.0, "width": 800.0, "height": 400.0},
            "scale": 1.0,
            "device_pixel_ratio": 1.5,
            "theme": "dark"
        },
        "marks": [{
            "kind": "brush",
            "id": "normalized.brush",
            "points": [{"x": 0.0, "y": 0.0}, {"x": 1000.0, "y": 1000.0}],
            "width": 4.0,
            "color": "accent"
        }, {
            "kind": "text",
            "id": "normalized.text",
            "position": {"x": 500.0, "y": 250.0},
            "text": "center",
            "font": "system"
        }],
        "generation": 1
    });
    let out: Value =
        serde_json::from_str(&guidekit::render_agent_mark_json(&req.to_string()).unwrap()).unwrap();
    assert_eq!(out["device_pixel_ratio"], 1.5);
    assert_eq!(
        out["items"][0]["segments"][0][0],
        json!({"x": 100.0, "y": 40.0})
    );
    assert_eq!(
        out["items"][0]["segments"][0][1],
        json!({"x": 900.0, "y": 440.0})
    );
    assert_eq!(out["items"][1]["position"], json!({"x": 500.0, "y": 140.0}));
}

#[test]
fn windows_sketch_roundtrips_as_ordered_brushes_through_the_cli() {
    let request: Value =
        serde_json::from_str(include_str!("../examples/windows-overlay/sketch.json")).unwrap();
    let frame = run_cli("mark", Some(&request));
    let brushes = frame["items"].as_array().unwrap();
    assert_eq!(brushes.len(), 28);
    assert_eq!(frame["input_passthrough"], true);
    let mut points = 0;
    for (index, brush) in brushes.iter().enumerate() {
        let source = &request["marks"][index];
        assert_eq!(brush["kind"], "brush");
        assert_eq!(brush["id"], source["id"]);
        assert_eq!(
            brush["stroke_color"],
            if index < 23 { "#000000" } else { "#007AFF" }
        );
        assert_eq!(brush["opacity"], 1.0);
        assert_eq!(brush["cap"], "round");
        assert_eq!(brush["join"], "round");
        assert_eq!(brush["segments"].as_array().unwrap().len(), 1);
        let segment = brush["segments"][0].as_array().unwrap();
        assert_eq!(segment.len(), source["points"].as_array().unwrap().len());
        points += segment.len();
    }
    assert_eq!(points, 192);
}

#[test]
fn windows_draw_keeps_fractional_origins_and_single_point_strokes() {
    let mut req: Value =
        serde_json::from_str(include_str!("../examples/windows-overlay/curve-test.json")).unwrap();
    req["surface"]["device_pixel_ratio"] = json!(1.5);
    let out = run_cli("mark", Some(&req));
    assert_eq!(out["items"].as_array().unwrap().len(), 3);
    assert_eq!(out["device_pixel_ratio"], 1.5);
    let first = &out["items"][0]["segments"][0][0];
    assert!((first["x"].as_f64().unwrap() - 222.68).abs() < 0.0001);
    assert_eq!(first["y"], 400.5);
    let dot = &out["items"][2]["segments"][0];
    assert_eq!(dot.as_array().unwrap().len(), 1);
    assert!((dot[0]["y"].as_f64().unwrap() - 339.3).abs() < 0.0001);
}

#[test]
fn obsolete_normalized_coordinates_cannot_block_cleanup() {
    let mut r = request();
    r["coordinate_space"] = json!("normalized_1000");
    r["marks"][0]["points"][0]["x"] = json!(1001);
    assert!(guidekit::render_agent_mark_json(&r.to_string()).is_err());
    r["operation"] = json!("clear");
    r["reason"] = json!("stop");
    let clear = run_cli("mark", Some(&r));
    assert_eq!(clear["status"], "cleared");
    r["current_generation"] = clear["generation"].clone();
    r["operation"] = json!("show");
    r.as_object_mut().unwrap().remove("reason");
    assert_eq!(run_cli("mark", Some(&r))["status"], "stale");
}
