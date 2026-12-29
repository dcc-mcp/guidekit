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
    req["targets"]["control.extrude"] =
        json!({"x": 1240.0, "y": 300.0, "width": 100.0, "height": 50.0});
    let out = render_cli(&req);
    let circle_bounds = &out["items"][0]["bounds"];
    // Unclipped circle bounds are preserved so hosts clip the full ellipse to frame.clip
    assert_eq!(circle_bounds["x"], 1232.0);
    assert_eq!(circle_bounds["width"], 116.0);

    // Lost anchor hides dependent marks without failing and deduplicates target ids
    req["targets"]
        .as_object_mut()
        .unwrap()
        .remove("control.extrude");
    let hidden = render_cli(&req);
    assert_eq!(hidden["items"].as_array().unwrap().len(), 0);
    assert_eq!(hidden["hidden_anchors"], json!(["control.extrude"]));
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

    // Late frame with older generation cannot restore marks and drops stale cancel_reason
    req["cancel_reason"] = json!("stop");
    req["generation"] = json!(4);
    req["current_generation"] = json!(6);
    let stale = render_cli(&req);
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["generation"], 6);
    assert!(stale["cancel_reason"].is_null());
    assert_eq!(stale["items"], json!([]));
}

#[test]
fn legacy_render_generation_is_an_inclusive_floor() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["current_generation"] = json!(6);
    for (generation, expected) in [(5, "stale"), (6, "rendered"), (7, "rendered")] {
        req["generation"] = json!(generation);
        let frame = render_cli(&req);
        assert_eq!(frame["status"], expected);
        assert_eq!(
            frame["items"].as_array().unwrap().is_empty(),
            generation < 6
        );
    }
    req["generation"] = json!(6);
    req["cancel_reason"] = json!("stop");
    let cancel = render_cli(&req);
    assert_eq!(cancel["status"], "cleared");
    assert_eq!(cancel["generation"], 7);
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
fn default_theme_tokens_are_product_neutral() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();
    req["surface"]["theme"] = json!("light");
    let light = render_cli(&req);
    assert_eq!(light["tokens"]["stroke"], "#1F2937");
    assert_eq!(light["tokens"]["accent"], "#2563EB");
    assert_eq!(light["tokens"]["note_bg"], "#FFFFFF");
    assert_eq!(light["tokens"]["note_fg"], "#1F2937");
    assert_eq!(light["tokens"]["ghost_pointer"], "#0284C7");
    assert!(!light["tokens"]["heading_font"]
        .as_str()
        .unwrap()
        .contains("Buddy Ink"));
    assert_eq!(light["tokens"]["heading_font"], HANDWRITING_FONT_STACK);
    assert_eq!(light["tokens"]["body_font"], SYSTEM_FONT_STACK);

    req["surface"]["theme"] = json!("dark");
    let dark = render_cli(&req);
    assert_eq!(dark["tokens"]["stroke"], "#F3F4F6");
    assert_eq!(dark["tokens"]["accent"], "#60A5FA");
    assert_eq!(dark["tokens"]["note_bg"], "#111827");
    assert_eq!(dark["tokens"]["note_fg"], "#F3F4F6");
    assert_eq!(dark["tokens"]["ghost_pointer"], "#38BDF8");
    assert!(!dark["tokens"]["heading_font"]
        .as_str()
        .unwrap()
        .contains("Buddy Ink"));
}

#[test]
fn consumer_boundary_dcc_buddy_profile_matches_artwork_lock() {
    let profiles: Value =
        serde_json::from_str(include_str!("../examples/dcc-buddy/profile.json")).unwrap();
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();

    req["surface"]["theme"] = json!("light");
    req["surface"]["profile"] = profiles["light"].clone();
    let light = render_cli(&req);
    assert_eq!(light["tokens"]["stroke"], "#102544");
    assert_eq!(light["tokens"]["accent"], "#1559BC");
    assert_eq!(light["tokens"]["note_bg"], "#FFFEF8");
    assert_eq!(light["tokens"]["note_fg"], "#102544");
    assert_eq!(light["tokens"]["ghost_pointer"], "#00658D");
    assert!(light["tokens"]["heading_font"]
        .as_str()
        .unwrap()
        .starts_with("\"Buddy Ink\""));

    req["surface"]["theme"] = json!("dark");
    req["surface"]["profile"] = profiles["dark"].clone();
    let dark = render_cli(&req);
    assert_eq!(dark["tokens"]["stroke"], "#F1F7FC");
    assert_eq!(dark["tokens"]["accent"], "#57D4F3");
    assert_eq!(dark["tokens"]["note_bg"], "#142338");
    assert_eq!(dark["tokens"]["note_fg"], "#F1F7FC");
    assert_eq!(dark["tokens"]["ghost_pointer"], "#78E2FE");
}

#[test]
fn profile_switching_changes_only_styles_and_tokens() {
    fn strip_styles(frame: &Value) -> Value {
        let mut copy = frame.clone();
        if let Some(obj) = copy.as_object_mut() {
            obj.remove("tokens");
        }
        if let Some(items) = copy["items"].as_array_mut() {
            for item in items {
                if let Some(obj) = item.as_object_mut() {
                    obj.remove("heading_font");
                    obj.remove("body_font");
                    obj.remove("font_family");
                    obj.remove("stroke_color");
                    obj.remove("color");
                }
            }
        }
        copy
    }

    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut with_a = base.clone();
    with_a["surface"]["profile"] = json!({
        "version": 1,
        "stroke": "#223344",
        "accent": "#AA5500",
        "note_bg": "#FFFDF0",
        "note_fg": "#223344",
        "ghost_pointer": "#0088AA",
        "heading_font": "\"Alpha Sketch\", cursive, sans-serif",
        "body_font": "\"Alpha Sans\", system-ui, sans-serif"
    });
    let mut with_b = base.clone();
    with_b["surface"]["profile"] = json!({
        "version": 1,
        "stroke": "#111111FF",
        "accent": "#CC0066CC",
        "heading_font": "\"Beta Marker\", serif",
        "body_font": "Inter, sans-serif"
    });

    let frame_none = render_cli(&base);
    let frame_a = render_cli(&with_a);
    let frame_b = render_cli(&with_b);

    assert_ne!(frame_none["tokens"], frame_a["tokens"]);
    assert_ne!(frame_a["tokens"], frame_b["tokens"]);
    assert_eq!(
        frame_a["items"][1]["heading_font"],
        "\"Alpha Sketch\", cursive, sans-serif"
    );
    assert_eq!(
        frame_b["items"][1]["heading_font"],
        "\"Beta Marker\", serif"
    );
    // Unspecified overrides in Profile B keep neutral defaults
    assert_eq!(
        frame_b["tokens"]["note_bg"],
        frame_none["tokens"]["note_bg"]
    );

    // Version, generation, scale, dpr, clip, hidden_anchors, IDs and geometry stay identical
    assert_eq!(strip_styles(&frame_none), strip_styles(&frame_a));
    assert_eq!(strip_styles(&frame_none), strip_styles(&frame_b));
}

#[test]
fn profile_validation_rejects_bad_version_colors_and_css_injection() {
    let base: Value = serde_json::from_str(FIXTURE).unwrap();
    let bad_profiles = vec![
        json!({ "version": 2, "stroke": "#112233" }),
        json!({ "version": 1, "stroke": "accent" }),
        json!({ "version": 1, "accent": "red" }),
        json!({ "version": 1, "note_bg": "#12345" }),
        json!({ "version": 1, "heading_font": "Arial; background: red" }),
        json!({ "version": 1, "body_font": "url(https://example.invalid/x.woff2)" }),
        json!({ "version": 1, "heading_font": "\"Unclosed" }),
        json!({ "version": 1, "heading_font": "   " }),
        json!({ "version": 1, "heading_font": "A".repeat(257) }),
        json!({ "version": 1, "unknown_field": "#112233" }),
    ];

    for profile in bad_profiles {
        let mut req = base.clone();
        req["surface"]["profile"] = profile;
        assert!(
            guidekit::render_presentation_json(&req.to_string()).is_err(),
            "expected profile rejection for {}",
            req["surface"]["profile"]
        );
    }
}

#[test]
fn clips_segments_drops_out_of_bounds_and_preserves_note_offsets() {
    let req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.clip",
            "step_id": "step.1",
            "marks": [
                {
                    "kind": "arrow",
                    "id": "arrow.outside",
                    "from": { "target_id": "t.out_a" },
                    "to": { "target_id": "t.out_b" }
                },
                {
                    "kind": "arrow",
                    "id": "arrow.partial",
                    "from": { "target_id": "t.in" },
                    "to": { "target_id": "t.right" }
                },
                {
                    "kind": "underline",
                    "id": "underline.outside",
                    "anchor": { "target_id": "t.out_a" }
                },
                {
                    "kind": "freehand",
                    "id": "freehand.outside",
                    "anchor": { "target_id": "t.out_a" },
                    "points": [{ "x": 0.0, "y": 0.0 }, { "x": 10.0, "y": 10.0 }]
                },
                {
                    "kind": "gesture",
                    "id": "gesture.outside",
                    "from": { "target_id": "t.out_a" },
                    "to": { "target_id": "t.out_b" },
                    "duration_ms": 300,
                    "progress": 0.5
                },
                {
                    "kind": "gesture",
                    "id": "gesture.partial_out_ghost",
                    "from": { "target_id": "t.in" },
                    "to": { "target_id": "t.right" },
                    "duration_ms": 300,
                    "progress": 0.8
                },
                {
                    "kind": "note",
                    "id": "note.offset",
                    "anchor": { "target_id": "t.in", "offset_x": 12.0, "offset_y": -8.0 },
                    "body": "Offset preserved"
                },
                {
                    "kind": "arrow",
                    "id": "arrow.missing",
                    "from": { "target_id": "missing.from" },
                    "to": { "target_id": "missing.to" }
                }
            ]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.in": { "x": 40.0, "y": 40.0, "width": 20.0, "height": 20.0 },
            "t.right": { "x": 140.0, "y": 40.0, "width": 20.0, "height": 20.0 },
            "t.out_a": { "x": 200.0, "y": 200.0, "width": 10.0, "height": 10.0 },
            "t.out_b": { "x": 260.0, "y": 200.0, "width": 10.0, "height": 10.0 }
        },
        "generation": 1
    });

    let out = render_cli(&req);
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);

    // Partial arrow clipped at x=100
    assert_eq!(items[0]["id"], "arrow.partial");
    assert_eq!(items[0]["from"], json!({"x": 50.0, "y": 50.0}));
    assert_eq!(items[0]["to"], json!({"x": 100.0, "y": 50.0}));

    // Partial gesture computes ghost at progress=0.8 -> x=130 (outside clip), so ghost_pointer is null
    assert_eq!(items[1]["id"], "gesture.partial_out_ghost");
    assert_eq!(items[1]["from"], json!({"x": 50.0, "y": 50.0}));
    assert_eq!(items[1]["to"], json!({"x": 100.0, "y": 50.0}));
    assert!(items[1]["ghost_pointer"].is_null());

    // Note keeps offset_x/offset_y at default (0.5, 0.5) anchor
    assert_eq!(items[2]["id"], "note.offset");
    assert_eq!(items[2]["anchor"], json!({"x": 62.0, "y": 42.0}));

    // Both missing anchors reported
    assert_eq!(out["hidden_anchors"], json!(["missing.from", "missing.to"]));
}

#[test]
fn cancel_clears_even_with_invalid_targets_and_freehand_splits_segments() {
    // Cancel must return a cleared frame even when target bounds are invalid
    let mut cancel_req: Value = serde_json::from_str(FIXTURE).unwrap();
    cancel_req["cancel_reason"] = json!("stop");
    cancel_req["generation"] = json!(5);
    cancel_req["targets"]["control.extrude"] =
        json!({"x": 0.0, "y": 0.0, "width": -10.0, "height": 50.0});
    let cleared = render_cli(&cancel_req);
    assert_eq!(cleared["status"], "cleared");
    assert_eq!(cleared["cancel_reason"], "stop");
    assert_eq!(cleared["generation"], 6);
    assert_eq!(cleared["items"], json!([]));

    // Freehand exiting and re-entering clip produces separate visible segments
    let freehand_req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.freehand",
            "step_id": "step.1",
            "marks": [{
                "kind": "freehand",
                "id": "fh.reenter",
                "anchor": { "target_id": "t.origin" },
                "points": [
                    { "x": 10.0, "y": 50.0 },
                    { "x": 120.0, "y": 50.0 },
                    { "x": 120.0, "y": 80.0 },
                    { "x": 10.0, "y": 80.0 }
                ]
            }]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.origin": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 }
        },
        "generation": 1
    });
    let fh_out = render_cli(&freehand_req);
    let segments = fh_out["items"][0]["segments"].as_array().unwrap();
    assert_eq!(segments.len(), 2);
    assert_eq!(
        segments[0],
        json!([{"x": 10.0, "y": 50.0}, {"x": 100.0, "y": 50.0}])
    );
    assert_eq!(
        segments[1],
        json!([{"x": 100.0, "y": 80.0}, {"x": 10.0, "y": 80.0}])
    );
}

#[test]
fn screen_polyline_renders_without_targets_and_clips_to_surface() {
    let req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.screen_drawing",
            "step_id": "step.1",
            "marks": [{
                "kind": "polyline",
                "id": "stroke.1",
                "points": [
                    {"x": -20.0, "y": 50.0},
                    {"x": 40.0, "y": 50.0},
                    {"x": 120.0, "y": 50.0}
                ]
            }]
        },
        "surface": {
            "id": "surface.main",
            "clip": {"x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0},
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {},
        "generation": 1
    });

    let out = render_cli(&req);
    assert_eq!(out["input_passthrough"], true);
    assert_eq!(out["hidden_anchors"], json!([]));
    assert_eq!(
        out["items"][0],
        json!({
            "kind": "polyline",
            "id": "stroke.1",
            "segments": [[
                {"x": 0.0, "y": 50.0},
                {"x": 40.0, "y": 50.0},
                {"x": 100.0, "y": 50.0}
            ]],
            "stroke_width": 2.0
        })
    );
}

#[test]
fn screen_polyline_rejects_empty_and_overlong_strokes() {
    let mut req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.screen_drawing",
            "step_id": "step.1",
            "marks": [{"kind": "polyline", "id": "stroke.1", "points": []}]
        },
        "surface": {
            "id": "surface.main",
            "clip": {"x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0},
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {},
        "generation": 1
    });
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());

    req["contract"]["marks"][0]["points"] = json!((0..257)
        .map(|x| json!({"x": x as f32, "y": 0.0}))
        .collect::<Vec<_>>());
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

#[test]
fn rejects_overflowing_bounds_and_non_finite_rendered_coordinates() {
    let overflow_surface = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.overflow",
            "step_id": "step.1",
            "marks": [{
                "kind": "note",
                "id": "note.1",
                "anchor": { "target_id": "t.1" },
                "body": "hi"
            }]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 3e38, "y": 0.0, "width": 3e38, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.1": { "x": 3e38, "y": 0.0, "width": 3e38, "height": 100.0 }
        },
        "generation": 1
    });
    assert!(guidekit::render_presentation_json(&overflow_surface.to_string()).is_err());

    // Valid target bounds whose expanded circle width overflows f32 must be rejected
    let overflow_circle = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.overflow",
            "step_id": "step.2",
            "marks": [{
                "kind": "circle",
                "id": "circle.1",
                "anchor": { "target_id": "t.wide" },
                "padding": 2e38
            }]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.wide": { "x": -1e38, "y": 0.0, "width": 2e38, "height": 10.0 }
        },
        "generation": 1
    });
    assert!(guidekit::render_presentation_json(&overflow_circle.to_string()).is_err());

    // Valid target bounds whose note anchor offset overflows f32 must be rejected
    let overflow_note_offset = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.overflow",
            "step_id": "step.3",
            "marks": [{
                "kind": "note",
                "id": "note.1",
                "anchor": { "target_id": "t.1", "offset_x": 3e38 },
                "body": "hi"
            }]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.1": { "x": 3e38, "y": 0.0, "width": 10.0, "height": 10.0 }
        },
        "generation": 1
    });
    assert!(guidekit::render_presentation_json(&overflow_note_offset.to_string()).is_err());
}

#[test]
fn reserves_u64_max_generation_from_ordinary_rendering() {
    let mut req: Value = serde_json::from_str(FIXTURE).unwrap();

    // Cancellation at u64::MAX must still succeed and return a cleared frame
    req["generation"] = json!(u64::MAX);
    req["cancel_reason"] = json!("stop");
    let cleared = render_cli(&req);
    assert_eq!(cleared["status"], "cleared");
    assert_eq!(cleared["cancel_reason"], "stop");
    assert_eq!(cleared["generation"], u64::MAX);
    assert_eq!(cleared["items"], json!([]));

    // Subsequent ordinary render at u64::MAX cannot restore cleared marks
    req["cancel_reason"] = Value::Null;
    req["current_generation"] = json!(u64::MAX);
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());

    // Ordinary render without current_generation at u64::MAX is also rejected
    req["current_generation"] = Value::Null;
    assert!(guidekit::render_presentation_json(&req.to_string()).is_err());

    // Late frame strictly below u64::MAX is still classified as stale
    req["generation"] = json!(u64::MAX - 1);
    req["current_generation"] = json!(u64::MAX);
    let stale = render_cli(&req);
    assert_eq!(stale["status"], "stale");
    assert_eq!(stale["generation"], u64::MAX);
    assert_eq!(stale["items"], json!([]));
}

#[test]
fn clips_large_finite_segments_without_rounding_overshoot() {
    let req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.clip_precision",
            "step_id": "step.1",
            "marks": [
                {
                    "kind": "arrow",
                    "id": "arrow.wide",
                    "from": { "target_id": "t.left" },
                    "to": { "target_id": "t.right" }
                },
                {
                    "kind": "underline",
                    "id": "underline.wide",
                    "anchor": { "target_id": "t.span" }
                },
                {
                    "kind": "freehand",
                    "id": "freehand.wide",
                    "anchor": { "target_id": "t.origin" },
                    "points": [
                        { "x": -1e9, "y": 50.0 },
                        { "x": 1e9, "y": 50.0 }
                    ]
                },
                {
                    "kind": "gesture",
                    "id": "gesture.wide",
                    "from": { "target_id": "t.left" },
                    "to": { "target_id": "t.right" },
                    "duration_ms": 300,
                    "progress": 0.5
                }
            ]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.origin": { "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0 },
            "t.left": { "x": -1e9, "y": 50.0, "width": 0.0, "height": 0.0 },
            "t.right": { "x": 1e9, "y": 50.0, "width": 0.0, "height": 0.0 },
            "t.span": { "x": -1e9, "y": 0.0, "width": 2e9, "height": 50.0 }
        },
        "generation": 1
    });

    let out = render_cli(&req);
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);

    assert_eq!(items[0]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[0]["to"], json!({"x": 100.0, "y": 50.0}));
    assert_eq!(items[1]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[1]["to"], json!({"x": 100.0, "y": 50.0}));
    assert_eq!(
        items[2]["segments"],
        json!([[{"x": 0.0, "y": 50.0}, {"x": 100.0, "y": 50.0}]])
    );
    assert_eq!(items[3]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[3]["to"], json!({"x": 100.0, "y": 50.0}));
}

#[test]
fn clips_extreme_finite_coordinates_and_interpolates_ghost_in_f64() {
    let req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.extreme_finite",
            "step_id": "step.1",
            "marks": [
                {
                    "kind": "arrow",
                    "id": "arrow.extreme",
                    "from": { "target_id": "t.left" },
                    "to": { "target_id": "t.right" }
                },
                {
                    "kind": "gesture",
                    "id": "gesture.extreme_ghost",
                    "from": { "target_id": "t.g_left" },
                    "to": { "target_id": "t.g_right" },
                    "duration_ms": 300,
                    "progress": 0.5
                }
            ]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "t.left": { "x": -1e20, "y": 50.0, "width": 0.0, "height": 0.0 },
            "t.right": { "x": 1e20, "y": 50.0, "width": 0.0, "height": 0.0 },
            "t.g_left": { "x": -3e38, "y": 50.0, "width": 0.0, "height": 0.0 },
            "t.g_right": { "x": 3e38, "y": 50.0, "width": 0.0, "height": 0.0 }
        },
        "generation": 1
    });

    let out = render_cli(&req);
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);

    assert_eq!(items[0]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[0]["to"], json!({"x": 100.0, "y": 50.0}));

    assert_eq!(items[1]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[1]["to"], json!({"x": 100.0, "y": 50.0}));
    assert_eq!(items[1]["ghost_pointer"], json!({"x": 0.0, "y": 50.0}));
}

#[test]
fn clips_extreme_diagonal_inside_outside_and_reverse_segments_exactly() {
    let req = json!({
        "contract": {
            "version": 1,
            "guide_id": "guide.extreme_finite",
            "step_id": "step.1",
            "marks": [
                {
                    "kind": "arrow",
                    "id": "arrow.diagonal",
                    "from": { "target_id": "diagonal.start" },
                    "to": { "target_id": "diagonal.end" }
                },
                {
                    "kind": "gesture",
                    "id": "gesture.diagonal",
                    "from": { "target_id": "diagonal.start" },
                    "to": { "target_id": "diagonal.end" },
                    "duration_ms": 300,
                    "progress": 0.5
                },
                {
                    "kind": "arrow",
                    "id": "arrow.inside",
                    "from": { "target_id": "inside.start" },
                    "to": { "target_id": "inside.end" }
                },
                {
                    "kind": "gesture",
                    "id": "gesture.inside",
                    "from": { "target_id": "inside.start" },
                    "to": { "target_id": "inside.end" },
                    "duration_ms": 300,
                    "progress": 1.0
                },
                {
                    "kind": "arrow",
                    "id": "arrow.outside",
                    "from": { "target_id": "outside.start" },
                    "to": { "target_id": "outside.end" }
                },
                {
                    "kind": "gesture",
                    "id": "gesture.outside",
                    "from": { "target_id": "outside.start" },
                    "to": { "target_id": "outside.end" },
                    "duration_ms": 300,
                    "progress": 1.0
                },
                {
                    "kind": "arrow",
                    "id": "arrow.reverse",
                    "from": { "target_id": "reverse.start" },
                    "to": { "target_id": "reverse.end" }
                },
                {
                    "kind": "gesture",
                    "id": "gesture.reverse",
                    "from": { "target_id": "reverse.start" },
                    "to": { "target_id": "reverse.end" },
                    "duration_ms": 300,
                    "progress": 0.0
                },
                {
                    "kind": "arrow",
                    "id": "arrow.f32_max_diagonal",
                    "from": { "target_id": "max_diag.start" },
                    "to": { "target_id": "max_diag.end" }
                }
            ]
        },
        "surface": {
            "id": "surface.main",
            "clip": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 },
            "scale": 1.0,
            "theme": "light"
        },
        "targets": {
            "diagonal.start": { "x": -1e20, "y": -1e20, "width": 0.0, "height": 0.0 },
            "diagonal.end": { "x": 1e20, "y": 1e20, "width": 0.0, "height": 0.0 },
            "inside.start": { "x": -1e20, "y": 50.0, "width": 0.0, "height": 0.0 },
            "inside.end": { "x": 50.0, "y": 50.0, "width": 0.0, "height": 0.0 },
            "outside.start": { "x": -1e20, "y": 50.0, "width": 0.0, "height": 0.0 },
            "outside.end": { "x": -50.0, "y": 50.0, "width": 0.0, "height": 0.0 },
            "reverse.start": { "x": 50.0, "y": 50.0, "width": 0.0, "height": 0.0 },
            "reverse.end": { "x": -1e20, "y": 50.0, "width": 0.0, "height": 0.0 },
            "max_diag.start": { "x": -1e38, "y": -1e38, "width": 0.0, "height": 0.0 },
            "max_diag.end": { "x": 1e38, "y": 1e38, "width": 0.0, "height": 0.0 }
        },
        "generation": 1
    });

    let out = render_cli(&req);
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 7);

    assert_eq!(items[0]["id"], "arrow.diagonal");
    assert_eq!(items[0]["from"], json!({"x": 0.0, "y": 0.0}));
    assert_eq!(items[0]["to"], json!({"x": 100.0, "y": 100.0}));

    assert_eq!(items[1]["id"], "gesture.diagonal");
    assert_eq!(items[1]["from"], json!({"x": 0.0, "y": 0.0}));
    assert_eq!(items[1]["to"], json!({"x": 100.0, "y": 100.0}));
    assert_eq!(items[1]["ghost_pointer"], json!({"x": 0.0, "y": 0.0}));

    assert_eq!(items[2]["id"], "arrow.inside");
    assert_eq!(items[2]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[2]["to"], json!({"x": 50.0, "y": 50.0}));

    assert_eq!(items[3]["id"], "gesture.inside");
    assert_eq!(items[3]["from"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[3]["to"], json!({"x": 50.0, "y": 50.0}));
    assert_eq!(items[3]["ghost_pointer"], json!({"x": 50.0, "y": 50.0}));

    assert_eq!(items[4]["id"], "arrow.reverse");
    assert_eq!(items[4]["from"], json!({"x": 50.0, "y": 50.0}));
    assert_eq!(items[4]["to"], json!({"x": 0.0, "y": 50.0}));

    assert_eq!(items[5]["id"], "gesture.reverse");
    assert_eq!(items[5]["from"], json!({"x": 50.0, "y": 50.0}));
    assert_eq!(items[5]["to"], json!({"x": 0.0, "y": 50.0}));
    assert_eq!(items[5]["ghost_pointer"], json!({"x": 50.0, "y": 50.0}));

    assert_eq!(items[6]["id"], "arrow.f32_max_diagonal");
    assert_eq!(items[6]["from"], json!({"x": 0.0, "y": 0.0}));
    assert_eq!(items[6]["to"], json!({"x": 100.0, "y": 100.0}));
}
