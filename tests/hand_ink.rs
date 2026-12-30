//! Hand-drawn pressure ink: contract, shape gestures and pen dynamics.
use guidekit::ink::{hand_ellipse, InkPen, InkScribe};
use guidekit::presentation::{Bounds, Point};
use serde_json::{json, Value};

fn show(surface_extra: Value, marks: Value) -> Value {
    let mut surface = json!({
        "id": "s",
        "clip": {"x": 0, "y": 0, "width": 1280, "height": 720},
        "scale": 1.0,
        "theme": "dark"
    });
    for (k, v) in surface_extra.as_object().unwrap() {
        surface[k] = v.clone();
    }
    let call = json!({
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "context": {
            "guide_id": "g", "step_id": "s1", "surface": surface, "generation": 1,
            "targets": {
                "btn": {"x": 500, "y": 300, "width": 160, "height": 48},
                "menu": {"x": 80, "y": 60, "width": 120, "height": 30}
            }
        },
        "arguments": {"marks": marks}
    });
    let out: Value =
        serde_json::from_str(&guidekit::call_agent_tool_json(&call.to_string()).unwrap()).unwrap();
    assert_eq!(out["is_error"], false, "{out}");
    out["frame"].clone()
}

fn strokes(item: &Value) -> Vec<Vec<(f64, f64, f64, f64)>> {
    item["ink"]
        .as_array()
        .map(|s| {
            s.iter()
                .map(|stroke| {
                    stroke
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|p| {
                            (
                                p["x"].as_f64().unwrap(),
                                p["y"].as_f64().unwrap(),
                                p["w"].as_f64().unwrap(),
                                p["t"].as_f64().unwrap(),
                            )
                        })
                        .collect()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn clean_remains_the_default_and_emits_no_ink() {
    let frame = show(
        json!({}),
        json!([{"kind": "circle", "id": "c", "anchor": {"target_id": "btn"}, "padding": 6}]),
    );
    assert!(frame["items"][0].get("ink").is_none());
}

#[test]
fn per_mark_style_overrides_the_surface_default() {
    let hand = show(
        json!({"ink_style": "hand"}),
        json!([
            {"kind": "circle", "id": "a", "anchor": {"target_id": "btn"}},
            {"kind": "circle", "id": "b", "anchor": {"target_id": "btn"}, "style": "clean"}
        ]),
    );
    assert!(hand["items"][0]["ink"].is_array());
    assert!(hand["items"][1].get("ink").is_none());
    let clean = show(
        json!({}),
        json!([{"kind": "underline", "id": "u", "anchor": {"target_id": "menu"}, "style": "hand"}]),
    );
    assert!(clean["items"][0]["ink"].is_array());
}

#[test]
fn hand_circle_is_one_overshooting_loop_with_pressure_and_tapers() {
    let frame = show(
        json!({"ink_style": "hand"}),
        json!([{"kind": "circle", "id": "ring", "anchor": {"target_id": "btn"}, "padding": 8}]),
    );
    let s = strokes(&frame["items"][0]);
    assert_eq!(s.len(), 1, "a person circles in one stroke");
    let stroke = &s[0];
    assert!(stroke.len() > 100);

    // Monotonic pen time within a natural duration.
    assert!(stroke.windows(2).all(|w| w[1].3 >= w[0].3));
    let duration = stroke.last().unwrap().3;
    assert!((0.12..=2.6).contains(&duration), "duration {duration}");

    // Visible thick/thin variation and tapered ends.
    let wmax = stroke.iter().map(|p| p.2).fold(0.0, f64::max);
    let wmid_min = stroke[stroke.len() / 5..stroke.len() * 4 / 5]
        .iter()
        .map(|p| p.2)
        .fold(f64::MAX, f64::min);
    assert!(wmax / wmid_min > 1.5, "flat stroke: {wmax} / {wmid_min}");
    assert!(stroke[0].2 < 0.6 * wmax, "no pen-down taper");
    assert!(stroke.last().unwrap().2 < 0.3 * wmax, "no lift-off taper");

    // Winds more than a full turn around the target centre (overshoot).
    let (cx, cy) = (580.0, 324.0);
    let mut total = 0.0;
    for w in stroke.windows(2) {
        let a0 = (w[0].1 - cy).atan2(w[0].0 - cx);
        let a1 = (w[1].1 - cy).atan2(w[1].0 - cx);
        let mut d = a1 - a0;
        if d > std::f64::consts::PI {
            d -= std::f64::consts::TAU;
        }
        if d < -std::f64::consts::PI {
            d += std::f64::consts::TAU;
        }
        total += d;
    }
    assert!(total.abs() > std::f64::consts::TAU * 1.03, "sweep {total}");
}

#[test]
fn hand_shapes_use_human_stroke_structure() {
    let frame = show(
        json!({"ink_style": "hand"}),
        json!([
            {"kind": "rect", "id": "box", "anchor": {"target_id": "btn"}, "fill": "#FFFFFF22", "stroke": "yellow"},
            {"kind": "arrow", "id": "arr", "from": {"target_id": "menu"}, "to": {"target_id": "btn"}},
            {"kind": "line", "id": "dash", "from": {"x": 10, "y": 10}, "to": {"x": 300, "y": 10}, "dashed": true},
            {"kind": "arc", "id": "arc", "position": {"x": 900, "y": 400}, "radius": 40, "start_degrees": -90, "end_degrees": 180}
        ]),
    );
    let items = frame["items"].as_array().unwrap();
    assert_eq!(strokes(&items[0]).len(), 2, "box: two L strokes");
    assert_eq!(items[0]["fill"], "#FFFFFF22", "fill stays clean under ink");
    assert_eq!(strokes(&items[1]).len(), 3, "arrow: shaft + two barbs");
    assert!(items[2].get("ink").is_none(), "dashed guides stay clean");
    assert_eq!(strokes(&items[3]).len(), 1);
    // Later strokes of one mark start after earlier ones end (pen lifts).
    let arrow = strokes(&items[1]);
    assert!(arrow[1][0].3 > arrow[0].last().unwrap().3);
}

#[test]
fn ink_is_deterministic_per_id_and_varies_between_ids() {
    let marks = json!([
        {"kind": "circle", "id": "one", "anchor": {"target_id": "btn"}},
        {"kind": "circle", "id": "two", "anchor": {"target_id": "btn"}}
    ]);
    let a = show(json!({"ink_style": "hand"}), marks.clone());
    let b = show(json!({"ink_style": "hand"}), marks);
    assert_eq!(a["items"][0]["ink"], b["items"][0]["ink"]);
    assert_ne!(a["items"][0]["ink"], a["items"][1]["ink"]);
}

#[test]
fn pen_slows_down_through_a_sharp_corner() {
    let pen = InkPen::new(6.0, 1.0, 7, 900.0);
    // A dense L, like real pointer samples (sparse points would be smoothed into a wide curve).
    let mut path: Vec<Point> = (0..=60)
        .map(|i| Point {
            x: i as f32 * 5.0,
            y: 0.0,
        })
        .collect();
    path.extend((1..=60).map(|i| Point {
        x: 300.0,
        y: i as f32 * 5.0,
    }));
    let (s, _) = pen.stroke(&path, 0.0, 1);
    let speed_near = |x: f32, y: f32| {
        let i = s
            .iter()
            .enumerate()
            .min_by(|a, b| {
                let da = (a.1.x - x).hypot(a.1.y - y);
                let db = (b.1.x - x).hypot(b.1.y - y);
                da.partial_cmp(&db).unwrap()
            })
            .unwrap()
            .0;
        let (a, b) = (s[i - 3], s[i + 3]);
        f64::from((b.x - a.x).hypot(b.y - a.y)) / f64::from(b.t - a.t)
    };
    let straight = speed_near(150.0, 0.0);
    let corner = speed_near(300.0, 0.0);
    assert!(
        corner < 0.8 * straight,
        "corner {corner} vs straight {straight}"
    );
}

#[test]
fn scribe_and_shapes_are_pure_functions() {
    let b = Bounds {
        x: 10.0,
        y: 10.0,
        width: 100.0,
        height: 40.0,
    };
    assert_eq!(hand_ellipse(b, 3, 1.0), hand_ellipse(b, 3, 1.0));
    let mut s = InkScribe::new(InkPen::new(4.0, 1.0, 3, 900.0));
    s.draw(&hand_ellipse(b, 3, 1.0));
    s.draw(&[Point { x: 0.0, y: 0.0 }]);
    let out = s.finish();
    assert_eq!(out.len(), 2);
    assert_eq!(out[1].len(), 1, "a single point is a dot");
}
