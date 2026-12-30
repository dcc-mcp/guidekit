//! 1:1 Skydive algorithm verification: analytic 2D spring retargeting,
//! logarithmic pointer timing, critically-damped easing, cursor trail & smear,
//! half-cycle spring-pop, physical RasterInkPen + splitmix64 noise + lift-off,
//! PlatterPlacement obstacle avoidance, typography/color tables, glass marks,
//! stateful scene patching and physical-nib ink streaming.
use guidekit::physics::*;
use guidekit::presentation::{Bounds, Point, Theme};
use guidekit::{InkStream, INK_PROTOCOL};
use serde_json::{json, Value};

#[test]
fn analytic_spring_constants_and_c1_retargeting() {
    let p = SpringParams::default();
    assert!((p.alpha() - 13.675_168_021_508_51).abs() < 1e-11);
    assert!((p.omega_d() - 12.429_745_869_862_79).abs() < 1e-11);
    assert!((p.settle_s() - 0.505_131_291_517_863_7).abs() < 1e-9);

    // Numerical derivative matches exact analytical velocity.
    let eps = 1e-6;
    for t in [0.02, 0.08, 0.17, 0.31, 0.45] {
        let (x_m, _) = p.eval_1d(-240.0, 150.0, t - eps);
        let (x_p, _) = p.eval_1d(-240.0, 150.0, t + eps);
        let (_, v_exact) = p.eval_1d(-240.0, 150.0, t);
        let v_num = (x_p - x_m) / (2.0 * eps);
        assert!(
            (v_exact - v_num).abs() < 1e-4,
            "t={t}: exact={v_exact} num={v_num}"
        );
    }

    // Mid-flight retarget carries both position and velocity smoothly.
    let mut spring = Spring2D::settled(Point { x: 100.0, y: 200.0 }, p);
    spring.retarget(0.0, Point { x: 600.0, y: 400.0 });
    let (pos_before, vel_before) = spring.sample(0.12);
    assert!(vel_before.x.abs() > 100.0);
    spring.retarget(0.12, Point { x: 250.0, y: 120.0 });
    let (pos_after, vel_after) = spring.sample(0.12);
    assert!((pos_after.x - pos_before.x).abs() < 1e-4);
    assert!((pos_after.y - pos_before.y).abs() < 1e-4);
    assert!((vel_after.x - vel_before.x).abs() < 1e-4);
    assert!((vel_after.y - vel_before.y).abs() < 1e-4);

    // Settles exactly on target at t >= start + settle_s.
    assert!(spring.is_settled(0.12 + p.settle_s() + 0.001));
    let (end_pos, end_vel) = spring.sample(0.12 + p.settle_s() + 0.001);
    assert_eq!(end_pos, Point { x: 250.0, y: 120.0 });
    assert_eq!(end_vel, Vec2 { x: 0.0, y: 0.0 });
}

#[test]
fn logarithmic_pointer_timing_and_four_flight_modes() {
    // Calibrated so d = 600 pt yields d_eff = 600 pt exactly.
    let d600 = effective_pointer_distance(600.0, 1.0);
    assert!((d600 - 600.0).abs() < 1e-12);
    assert!(
        (pointer_move_duration_preset(600.0, 1.0, PointerSpeedPreset::Balanced) - 600.0 / 5200.0)
            .abs()
            < 1e-12
    );
    assert!(
        (pointer_move_duration_preset(600.0, 1.0, PointerSpeedPreset::Deliberate) - 600.0 / 2600.0)
            .abs()
            < 1e-12
    );
    assert_eq!(
        pointer_move_duration_preset(600.0, 1.0, PointerSpeedPreset::Fast),
        0.0
    );
    assert_eq!(pointer_move_duration_speed(600.0, 1.0, 5201.0), 0.0);
    assert!((pointer_move_duration_speed(600.0, 1.0, 1200.0) - 0.5).abs() < 1e-12);

    // Critically-damped omega=7 easing is exact at endpoints and strictly monotonic.
    assert_eq!(critically_damped_ease(0.0, 7.0), 0.0);
    assert_eq!(critically_damped_ease(1.0, 7.0), 1.0);
    let mut prev = 0.0;
    for i in 1..=100 {
        let e = critically_damped_ease(i as f64 / 100.0, 7.0);
        assert!(e > prev, "not monotonic at {i}: {prev} -> {e}");
        prev = e;
    }

    // All 4 flight modes reach target cleanly.
    let from = Point { x: 100.0, y: 100.0 };
    let to = Point { x: 900.0, y: 500.0 };
    for mode in [
        CursorFlightMode::TimedCritical { duration_s: 0.25 },
        CursorFlightMode::VelocitySpring {
            omega: 14.0,
            v0: Vec2 { x: 200.0, y: -50.0 },
        },
        CursorFlightMode::Smoothstep { duration_s: 0.25 },
        CursorFlightMode::FastSnap,
    ] {
        let seg = CursorSegment {
            start_time: 1.0,
            from,
            to,
            mode,
        };
        assert_eq!(seg.sample(1.0), from);
        assert_eq!(seg.sample(4.0), to);
    }
}

#[test]
fn cursor_motion_trail_smear_press_scale_and_tap_burst() {
    let seg = CursorSegment {
        start_time: 0.0,
        from: Point { x: 100.0, y: 100.0 },
        to: Point { x: 900.0, y: 300.0 },
        mode: CursorFlightMode::TimedCritical { duration_s: 0.16 },
    };
    let mid = evaluate_cursor_motion(&seg, 0.06, 1.0, None, None);
    assert!(!mid.trail.is_empty(), "expected tapered trail mid-flight");
    assert!(mid.trail_opacity > 0.5);
    assert!(mid.stretch > 0.0 && mid.stretch <= 0.13);
    assert!((mid.stretch_axis.x.hypot(mid.stretch_axis.y) - 1.0).abs() < 1e-6);
    assert_eq!(mid.scale, 1.0);
    // Trail radii monotonically decrease toward tail.
    assert!(mid.trail.first().unwrap().radius > mid.trail.last().unwrap().radius);

    // Full press hits exact Skydive scale `(1 - 0.125) * 1.04 = 0.91`.
    let pressed = evaluate_cursor_motion(&seg, 0.50, 1.0, Some(0.40), None);
    assert!((pressed.scale - 0.91).abs() < 1e-5);
    // Release fade completes after 105 ms.
    let released = evaluate_cursor_motion(&seg, 0.70, 1.0, Some(0.40), Some(0.55));
    assert_eq!(released.scale, 1.0);

    // TapBurst 400 ms lifetime.
    let mut burst = TapBurst::default();
    burst.trigger(Point { x: 400.0, y: 300.0 }, 2.0);
    let active = burst.sample(2.2);
    assert_eq!(active.len(), 1);
    assert!((active[0].progress - 0.5).abs() < 1e-5);
    assert!(burst.sample(2.41).is_empty());

    // Half-cycle spring-pop starts at 72%, overshoots > 100%, settles at 100%.
    assert!((spring_pop_scale(0.0) - 0.72).abs() < 1e-12);
    assert!((spring_pop_scale(1.0) - 1.0).abs() < 1e-12);
    let peak = (1..100)
        .map(|i| spring_pop(i as f64 / 100.0))
        .fold(0.0_f64, f64::max);
    assert!(peak > 0.99 && peak < 1.15);
}

#[test]
fn raster_ink_pen_noise_speed_thinning_and_liftoff_taper() {
    // splitmix64 value noise stays strictly in [-1, 1] and is deterministic.
    for i in 0..200 {
        let d = i as f64 * 1.37;
        let n1 = ink_noise(d, 8.0, 42, 0);
        let n2 = ink_noise(d, 8.0, 42, 0);
        assert_eq!(n1, n2);
        assert!((-1.0..=1.0).contains(&n1));
    }

    // Fast stroke produces narrower nib than slow stroke.
    let line = vec![
        Point { x: 100.0, y: 100.0 },
        Point { x: 250.0, y: 100.0 },
        Point { x: 400.0, y: 100.0 },
    ];
    let slow = RasterInkPen::trace_polyline(&line, 12.0, 1.0, 7, 200.0);
    let fast = RasterInkPen::trace_polyline(&line, 12.0, 1.0, 7, 4500.0);
    assert!(!slow.is_empty() && !fast.is_empty());
    let avg =
        |dabs: &[InkDab]| dabs.iter().map(|d| f64::from(d.radius)).sum::<f64>() / dabs.len() as f64;
    assert!(
        avg(&fast) < avg(&slow),
        "fast nib should thin: fast={} slow={}",
        avg(&fast),
        avg(&slow)
    );

    // Curved polyline is subdivided at <= 3 px while straight polyline stays lean.
    let curve = smooth_ink_polyline(
        &[
            Point { x: 0.0, y: 0.0 },
            Point { x: 40.0, y: 40.0 },
            Point { x: 80.0, y: 0.0 },
        ],
        0.75,
    );
    assert!(curve.len() > 20);
    let straight = smooth_ink_polyline(
        &[
            Point { x: 0.0, y: 0.0 },
            Point { x: 50.0, y: 0.0 },
            Point { x: 100.0, y: 0.0 },
        ],
        0.75,
    );
    assert_eq!(straight.len(), 3);

    // InkPacer smooths rate with tau = 35 ms.
    let mut pacer = InkPacer::default();
    assert_eq!(pacer.tick(1.0, 4.0), 0.0);
    let adv = pacer.tick(1.035, 4.0);
    assert!(adv > 0.05 && pacer.rate > 2.5 && pacer.rate < 3.5);
}

#[test]
fn platter_placement_pushes_up_and_falls_back_to_2d_search_with_clusters() {
    let viewport = Bounds {
        x: 0.0,
        y: 0.0,
        width: 1280.0,
        height: 720.0,
    };
    // Bottom composer bar obstacle (like Skydive's bottom composer).
    let composer = Bounds {
        x: 340.0,
        y: 630.0,
        width: 600.0,
        height: 76.0,
    };
    // Platter overlapping composer shifts cleanly above composer - gap (12).
    let p_overlap = Bounds {
        x: 500.0,
        y: 600.0,
        width: 240.0,
        height: 80.0,
    };
    let offsets = resolve_platter_offsets(&[p_overlap], &[composer], viewport, 12.0);
    let moved_y = p_overlap.y + offsets[0].y;
    assert_eq!(offsets[0].x, 0.0);
    assert!(
        moved_y + p_overlap.height <= composer.y - 12.0 + 1e-3,
        "expected above composer: moved_y={moved_y}"
    );

    // Top obstacle where pushing up leaves the viewport -> exact 2D search shifts below/side!
    let top_bar = Bounds {
        x: 0.0,
        y: 0.0,
        width: 1280.0,
        height: 60.0,
    };
    let top_platter = Bounds {
        x: 400.0,
        y: 10.0,
        width: 240.0,
        height: 70.0,
    };
    let offsets2 = resolve_platter_offsets(&[top_platter], &[top_bar], viewport, 12.0);
    let final_y = top_platter.y + offsets2[0].y;
    assert!(final_y >= top_bar.height + 12.0 - 1e-3);
    assert!(final_y + top_platter.height <= viewport.height);

    // Cluster of 2 adjacent platters within 2*gap moves together rigidly.
    let cluster_a = Bounds {
        x: 500.0,
        y: 600.0,
        width: 160.0,
        height: 60.0,
    };
    let cluster_b = Bounds {
        x: 670.0,
        y: 590.0,
        width: 160.0,
        height: 60.0,
    };
    let c_off = resolve_platter_offsets(&[cluster_a, cluster_b], &[composer], viewport, 12.0);
    assert_eq!(c_off[0], c_off[1]);
    assert!(c_off[0].y < -40.0);
}

#[test]
fn typography_and_skydive_semantic_colors_match_exact_tables() {
    let expected = [
        (TextStyle::LargeTitle, 26.0, 32.0),
        (TextStyle::Title1, 22.0, 26.0),
        (TextStyle::Title2, 17.0, 22.0),
        (TextStyle::Title3, 15.0, 20.0),
        (TextStyle::Headline, 13.0, 16.0),
        (TextStyle::Body, 13.0, 16.0),
        (TextStyle::Callout, 12.0, 15.0),
        (TextStyle::Subheadline, 11.0, 14.0),
        (TextStyle::Footnote, 10.0, 13.0),
        (TextStyle::Caption1, 10.0, 13.0),
        (TextStyle::Caption2, 10.0, 13.0),
    ];
    for (style, fs, lh) in expected {
        assert_eq!(style.metrics_1x(), (fs, lh));
        assert_eq!(style.scaled(2.0), (fs * 2.0, lh * 2.0));
    }

    assert_eq!(
        resolve_skydive_color("primary", Theme::Dark),
        Some("#FFFFFFE6")
    );
    assert_eq!(
        resolve_skydive_color("primary", Theme::Light),
        Some("#000000E4")
    );
    assert_eq!(
        resolve_skydive_color("link", Theme::Dark),
        Some("#60CDFFFF")
    );
    assert_eq!(
        resolve_skydive_color("link", Theme::Light),
        Some("#0067C0FF")
    );
    assert_eq!(
        resolve_skydive_color("window_background", Theme::Dark),
        Some("#242424FF")
    );
    assert_eq!(
        resolve_skydive_color("window_background", Theme::Light),
        Some("#FAFAFAFF")
    );
    assert_eq!(
        resolve_skydive_color("orange", Theme::Dark),
        Some("#FF9500FF")
    );
    assert_eq!(
        resolve_skydive_color("purple", Theme::Light),
        Some("#AF52DEFF")
    );
    assert_eq!(
        resolve_skydive_color("clear", Theme::Dark),
        Some("#00000000")
    );
}

#[test]
fn glass_marks_platter_obstacle_avoidance_physical_brush_and_scene_patch() {
    let surface = json!({
        "id": "display.primary",
        "clip": {"x": 0, "y": 0, "width": 1280, "height": 720},
        "scale": 1.0,
        "theme": "dark",
        "obstacles": [{"x": 340, "y": 630, "width": 600, "height": 76}]
    });
    let targets = json!({
        "btn": {"x": 540, "y": 600, "width": 140, "height": 44}
    });

    // 1. Show frame with rect, line, arc, physical_nib brush, and platter over obstacle.
    let show = json!({
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "context": {
            "guide_id": "skydive",
            "step_id": "step.1",
            "surface": surface,
            "generation": 1,
            "targets": targets,
            "frame_id": "f1",
            "capture": "exclude"
        },
        "arguments": {
            "frame_id": "f1",
            "marks": [
                {"kind": "rect", "id": "box1", "anchor": {"target_id": "btn"}, "fill": "primary_fill", "stroke": "link", "radius": 10},
                {"kind": "line", "id": "sep", "from": {"x": 40, "y": 80}, "to": {"x": 440, "y": 80}, "color": "separator", "dashed": true},
                {"kind": "arc", "id": "ring", "anchor": {"target_id": "btn"}, "radius": 36, "start_degrees": -90, "end_degrees": 180, "color": "green"},
                {"kind": "brush", "id": "nib1", "points": [{"x": 100, "y": 200}, {"x": 220, "y": 240}, {"x": 360, "y": 190}], "width": 10, "color": "orange", "width_model": "physical_nib", "seed": 99},
                {"kind": "platter", "id": "card1", "position": {"x": 500, "y": 610}, "width": 260, "height": 76, "heading": "Composer safe", "body": "Automatically springs clear of bottom bar.", "text_style": "callout"}
            ]
        }
    });
    let out: Value =
        serde_json::from_str(&guidekit::call_agent_tool_json(&show.to_string()).unwrap()).unwrap();
    assert_eq!(out["is_error"], false);
    assert_eq!(out["report"]["visible"], 5);
    assert_eq!(out["report"]["layout_metrics"]["obstacle_gap"], 12.0);
    let items = out["frame"]["items"].as_array().unwrap();
    assert_eq!(items[0]["fill"], "#FFFFFF33");
    assert_eq!(items[0]["stroke"], "#60CDFFFF");
    assert_eq!(items[1]["dashed"], true);
    assert_eq!(items[2]["color"], "#34C759FF");
    let nib = items[3]["ink"].as_array().unwrap();
    assert_eq!(nib.len(), 1, "one pen-down stroke");
    assert!(nib[0].as_array().unwrap().len() > 20);
    assert!(
        items[3].get("dabs").is_none(),
        "brush ink replaces dab piles"
    );
    // Platter shifted clear of composer obstacle (y + h <= 630 - 12 = 618).
    let platter = &items[4];
    assert!(platter["placement_offset"]["y"].as_f64().unwrap() < -50.0);
    let py = platter["bounds"]["y"].as_f64().unwrap();
    let ph = platter["bounds"]["height"].as_f64().unwrap();
    assert!(
        py + ph <= 618.5,
        "platter still overlaps composer: y={py} h={ph}"
    );

    // 2. Patch scene: upsert box1 + add pointer, remove sep.
    let current_marks = show["arguments"]["marks"].clone();
    let patch = json!({
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_patch",
        "context": {
            "guide_id": "skydive",
            "step_id": "step.1",
            "surface": surface,
            "generation": 2,
            "current_generation": 1,
            "current_marks": current_marks,
            "targets": targets,
            "frame_id": "f2"
        },
        "arguments": {
            "frame_id": "f2",
            "remove": ["sep"],
            "upsert": [
                {"kind": "rect", "id": "box1", "anchor": {"target_id": "btn"}, "stroke": "purple", "radius": 12},
                {"kind": "pointer", "id": "agent", "anchor": {"target_id": "btn"}, "treatment": "skydive", "speed_preset": "balanced", "trail": true, "smear": true}
            ]
        }
    });
    let patched: Value =
        serde_json::from_str(&guidekit::call_agent_tool_json(&patch.to_string()).unwrap()).unwrap();
    assert_eq!(patched["is_error"], false);
    assert_eq!(patched["tool"], "guidekit_mark_patch");
    let p_items = patched["frame"]["items"].as_array().unwrap();
    let ids: Vec<&str> = p_items.iter().map(|i| i["id"].as_str().unwrap()).collect();
    // box1 kept its Z-order at index 0, sep removed, agent appended.
    assert_eq!(ids, vec!["box1", "ring", "nib1", "card1", "agent"]);
    assert_eq!(p_items[0]["stroke"], "#AF52DEFF");
    assert_eq!(
        p_items[4]["motion"],
        json!({"kind": "logarithmic", "preset": "balanced"})
    );
}

#[test]
fn ink_stream_physical_nib_and_interrupt() {
    let mut s = InkStream::default();
    let open = json!({
        "op": "open", "protocol": INK_PROTOCOL, "seq": 1,
        "surface": {"id": "primary", "theme": "dark", "scale": 1.0, "clip": {"x": 0, "y": 0, "width": 1280, "height": 720}}
    });
    let r1: Value = serde_json::from_str(&s.process_json(&open.to_string())).unwrap();
    assert_eq!(r1["status"], "ok");

    let begin = json!({
        "op": "begin", "seq": 2, "id": "s1", "tool": "pen2", "color": "#FF9500", "width": 8.0,
        "width_model": "physical_nib", "seed": 123, "speed": 900.0, "dt_ms": 16.0,
        "points": [{"x": 100, "y": 100}, {"x": 140, "y": 110}]
    });
    let r2: Value = serde_json::from_str(&s.process_json(&begin.to_string())).unwrap();
    assert_eq!(r2["status"], "ok");
    assert!(!r2["dabs"].as_array().unwrap().is_empty());
    let ink2 = r2["ink"].as_array().unwrap();
    assert!(!ink2.is_empty());
    // Pen-down starts thin and the pen clock only moves forward.
    let w0 = ink2[0]["w"].as_f64().unwrap();
    let w_last = ink2.last().unwrap()["w"].as_f64().unwrap();
    assert!(w0 < w_last, "entry taper: {w0} !< {w_last}");

    let append = json!({
        "op": "append", "seq": 3, "id": "s1", "dt_ms": 16.0, "lift_off": true,
        "points": [{"x": 200, "y": 125}, {"x": 260, "y": 130}]
    });
    let r3: Value = serde_json::from_str(&s.process_json(&append.to_string())).unwrap();
    assert_eq!(r3["status"], "ok");
    assert!(!r3["dabs"].as_array().unwrap().is_empty());
    let ink3 = r3["ink"].as_array().unwrap();
    let t_end2 = ink2.last().unwrap()["t"].as_f64().unwrap();
    assert!(ink3.iter().all(|s| s["t"].as_f64().unwrap() >= t_end2));
    // The append follows the smoothed curve, so it is sampled densely.
    assert!(ink3.len() > 20, "only {} samples", ink3.len());

    let interrupt = json!({"op": "interrupt", "seq": 4, "id": "s1"});
    let r4: Value = serde_json::from_str(&s.process_json(&interrupt.to_string())).unwrap();
    assert_eq!(r4["status"], "ok");
    assert_eq!(r4["interrupted"], true);
}
