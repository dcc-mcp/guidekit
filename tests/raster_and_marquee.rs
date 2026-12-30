use guidekit::ink::{
    hit_test_selection_handle, selection_handle_rects, InkPen, MarqueeHandle, ALL_MARQUEE_HANDLES,
};
use guidekit::presentation::{Bounds, BrushNib, Placement, Point, RenderFrame};
use guidekit::raster::{
    callout_pill_layout, draw_marquee, frame_ink_duration, rasterize_ink_stroke, render_frame_at,
    stamp_beer_lambert_dab, stamp_chisel_marker_dab, ChiselHighlighterLayer, DirtyRect,
    IncrementalInkLayer, IncrementalSceneInk, PixelFormat, RasterBuffer, Rgba,
};
use serde_json::{json, Value};

fn sample_surface(ink_style: &str) -> Value {
    json!({
        "id": "main",
        "clip": {"x": 0, "y": 0, "width": 640, "height": 360},
        "scale": 1.0,
        "theme": "dark",
        "ink_style": ink_style
    })
}

fn show_req(marks: Value, coordinate_space: &str, ink_style: &str) -> Value {
    json!({
        "protocol": guidekit::AGENT_MARK_PROTOCOL,
        "operation": "show",
        "guide_id": "g1",
        "step_id": "s1",
        "surface": sample_surface(ink_style),
        "coordinate_space": coordinate_space,
        "targets": {
            "save_button": {"x": 120, "y": 80, "width": 160, "height": 48}
        },
        "marks": marks,
        "generation": 1
    })
}

#[test]
fn beer_lambert_wet_ink_is_deterministic_and_monotonic() {
    let mut a = RasterBuffer::new(128, 128, PixelFormat::Rgba8Premul);
    let mut b = RasterBuffer::new(128, 128, PixelFormat::Rgba8Premul);
    let ink = Rgba::from_hex("#FF7A1A", 1.0);

    let d1 = stamp_beer_lambert_dab(&mut a, 64.0, 64.0, 8.0, 0.0, 0.35, 1.2, ink, 42);
    let d2 = stamp_beer_lambert_dab(&mut b, 64.0, 64.0, 8.0, 0.0, 0.35, 1.2, ink, 42);
    assert_eq!(d1, d2);
    assert!(!d1.is_empty());
    assert_eq!(a.data(), b.data());

    let center_idx = ((64 * 128 + 64) * 4) + 3;
    let alpha_once = a.data()[center_idx];
    assert!(
        alpha_once > 80,
        "expected wet ink center alpha > 80, got {alpha_once}"
    );

    // Stamping again at the same point increases pigment absorption monotonically.
    stamp_beer_lambert_dab(&mut a, 64.0, 64.0, 8.0, 2.0, 0.55, 1.2, ink, 42);
    let alpha_twice = a.data()[center_idx];
    assert!(
        alpha_twice >= alpha_once,
        "Beer-Lambert overlap must never reduce pigment: {alpha_once} -> {alpha_twice}"
    );
}

#[test]
fn incremental_ink_layer_matches_full_rasterization_and_reports_tight_dirty_rects() {
    let pen = InkPen::new(8.0, 1.0, 777, 850.0);
    let (stroke, total_t) = pen.stroke(
        &[
            Point { x: 40.0, y: 120.0 },
            Point { x: 140.0, y: 90.0 },
            Point { x: 260.0, y: 150.0 },
            Point { x: 380.0, y: 110.0 },
        ],
        0.0,
        1,
    );
    let ink_color = Rgba::from_hex("#60CDFF", 1.0);
    let strokes = vec![stroke.clone()];

    let mut inc = IncrementalInkLayer::new(440, 220, PixelFormat::Bgra8Premul);
    let mut dirty_union = DirtyRect::EMPTY;
    let steps = 12;
    let mut non_empty_ticks = 0usize;
    for k in 1..=steps {
        let t = total_t * (k as f64 / steps as f64);
        let d = inc.advance(&strokes, t, 1.0, ink_color, 99, 1.15);
        if !d.is_empty() {
            non_empty_ticks += 1;
            dirty_union = dirty_union.union(d);
            // Individual tick dirty rect must be strictly narrower than the full canvas.
            assert!(
                d.width < 440,
                "incremental tick should only dirty the new tip: {d:?}"
            );
        }
    }
    assert!(non_empty_ticks >= 4);
    assert!(!dirty_union.is_empty());

    let mut full = RasterBuffer::new(440, 220, PixelFormat::Bgra8Premul);
    rasterize_ink_stroke(&mut full, &stroke, total_t + 0.01, 1.0, ink_color, 99, 1.15);

    // Count non-zero pixels in both buffers; incremental and one-shot must match closely.
    let inc_cov = inc
        .buffer
        .data()
        .iter()
        .skip(3)
        .step_by(4)
        .filter(|&&a| a > 20)
        .count();
    let full_cov = full
        .data()
        .iter()
        .skip(3)
        .step_by(4)
        .filter(|&&a| a > 20)
        .count();
    let ratio = inc_cov as f64 / full_cov.max(1) as f64;
    assert!(
        (0.92..=1.08).contains(&ratio),
        "incremental coverage {inc_cov} diverged from full {full_cov} (ratio={ratio:.3})"
    );
}

#[test]
fn chisel_highlighter_4x4_msaa_never_double_darkens_overlapping_passes() {
    let color = Rgba::from_hex("#FFD84D", 0.42);
    let mut hi_once = ChiselHighlighterLayer::new(260, 120);
    let mut buf_once = RasterBuffer::new(260, 120, PixelFormat::Rgba8Premul);
    let d1 = hi_once.sweep_segment(&mut buf_once, (30.0, 60.0), (220.0, 60.0), 22.0, color);
    assert!(!d1.is_empty());

    // Sweep the exact same path THREE times on the same ChiselHighlighterLayer.
    let mut hi_multi = ChiselHighlighterLayer::new(260, 120);
    let mut buf_multi = RasterBuffer::new(260, 120, PixelFormat::Rgba8Premul);
    hi_multi.sweep_segment(&mut buf_multi, (30.0, 60.0), (220.0, 60.0), 22.0, color);
    hi_multi.sweep_segment(&mut buf_multi, (220.0, 60.0), (30.0, 60.0), 22.0, color);
    hi_multi.sweep_segment(&mut buf_multi, (30.0, 60.0), (220.0, 60.0), 22.0, color);

    assert_eq!(
        buf_once.data(),
        buf_multi.data(),
        "4x4 MSAA chisel coverage mask must produce identical pixels on overlapping passes"
    );

    // Verify center pixel alpha matches ~42% (not ~80% from triple blending).
    let a = buf_multi.data()[((60 * 260 + 125) * 4) + 3];
    let expected = (0.42_f32 * 255.0).round() as i32;
    assert!(
        (i32::from(a) - expected).abs() <= 2,
        "expected non-darkening alpha ~{expected}, got {a}"
    );
}

#[test]
fn selection_handles_cover_all_8_points_and_adaptive_edge_hit_test() {
    let b = Bounds {
        x: 100.0,
        y: 80.0,
        width: 240.0,
        height: 120.0,
    };
    let rects = selection_handle_rects(b, 1.0);
    assert_eq!(rects.len(), ALL_MARQUEE_HANDLES.len());
    assert_eq!(rects.len(), 8);

    // Every corner and midpoint handle center must hit-test back to itself.
    for (handle, r) in rects {
        let center = Point {
            x: r.x + r.width * 0.5,
            y: r.y + r.height * 0.5,
        };
        assert_eq!(
            hit_test_selection_handle(center, b, 1.0),
            Some(handle),
            "handle {handle:?} missed at {center:?}"
        );
    }

    // Edge hit along the top bar away from corners/midpoint hits Top.
    assert_eq!(
        hit_test_selection_handle(Point { x: 150.0, y: 81.0 }, b, 1.0),
        Some(MarqueeHandle::Top)
    );
    // Point deep inside the box misses all handles (caller treats as move-interior).
    assert_eq!(
        hit_test_selection_handle(Point { x: 220.0, y: 140.0 }, b, 1.0),
        None
    );
}

#[test]
fn marquee_mark_validates_normalizes_and_animates_marching_ants() {
    // 1. Anchored marquee
    let req = show_req(
        json!([
            {
                "kind": "marquee",
                "id": "sel-btn",
                "anchor": {"target_id": "save_button"},
                "padding": 10,
                "dim_outside": 0.28,
                "label": "EXPORT",
                "action": "copy"
            }
        ]),
        "surface",
        "hand",
    );
    let out = guidekit::render_agent_mark_json(&req.to_string()).unwrap();
    let frame: RenderFrame = serde_json::from_str(&out).unwrap();
    assert_eq!(frame.items.len(), 1);

    // 2. Normalized-1000 screen bounds + lasso polygon
    let norm_req = show_req(
        json!([
            {
                "kind": "marquee",
                "id": "sel-box",
                "bounds": {"x": 250, "y": 250, "width": 500, "height": 500},
                "color": "cyan"
            },
            {
                "kind": "marquee",
                "id": "sel-lasso",
                "points": [
                    {"x": 100, "y": 100},
                    {"x": 300, "y": 120},
                    {"x": 280, "y": 320},
                    {"x": 90, "y": 280}
                ],
                "handles": false,
                "size_badge": false
            }
        ]),
        "normalized_1000",
        "clean",
    );
    let norm_frame: RenderFrame =
        serde_json::from_str(&guidekit::render_agent_mark_json(&norm_req.to_string()).unwrap())
            .unwrap();
    assert_eq!(norm_frame.items.len(), 2);
    match &norm_frame.items[0] {
        guidekit::RenderedMark::Marquee { bounds, .. } => {
            assert!((bounds.x - 160.0).abs() < 0.01);
            assert!((bounds.y - 90.0).abs() < 0.01);
            assert!((bounds.width - 320.0).abs() < 0.01);
            assert!((bounds.height - 180.0).abs() < 0.01);
        }
        other => panic!("expected marquee, got {other:?}"),
    }

    // 3. Reject ambiguous marquee with both anchor and bounds.
    let bad = show_req(
        json!([{
            "kind": "marquee",
            "id": "bad-sel",
            "anchor": {"target_id": "save_button"},
            "bounds": {"x": 10, "y": 10, "width": 100, "height": 50}
        }]),
        "surface",
        "clean",
    );
    assert!(guidekit::render_agent_mark_json(&bad.to_string()).is_err());

    // 4. Marching ants animate between t = 0.6s and t = 0.8s (after drag-sweep completes).
    let mut f0 = RasterBuffer::new(320, 200, PixelFormat::Rgba8Premul);
    let mut f1 = RasterBuffer::new(320, 200, PixelFormat::Rgba8Premul);
    let rect = Bounds {
        x: 40.0,
        y: 50.0,
        width: 220.0,
        height: 110.0,
    };
    draw_marquee(
        &mut f0,
        rect,
        &[],
        6.0,
        true,
        true,
        0.2,
        true,
        true,
        Some("REGION"),
        Rgba::from_hex("#60CDFF", 1.0),
        0.60,
        1.0,
        1.0,
    );
    draw_marquee(
        &mut f1,
        rect,
        &[],
        6.0,
        true,
        true,
        0.2,
        true,
        true,
        Some("REGION"),
        Rgba::from_hex("#60CDFF", 1.0),
        0.80,
        1.0,
        1.0,
    );
    assert_ne!(
        f0.data(),
        f1.data(),
        "marching ants phase must advance over time"
    );
}

#[test]
fn render_frame_at_and_png_encoding_cover_felt_pen_chisel_and_marquee() {
    let req = show_req(
        json!([
            {
                "kind": "brush",
                "id": "hi-bar",
                "points": [{"x": 80, "y": 95}, {"x": 340, "y": 95}, {"x": 120, "y": 95}],
                "width": 20,
                "color": "yellow",
                "opacity": 0.45,
                "nib": "chisel_highlighter"
            },
            {
                "kind": "brush",
                "id": "wet-curve",
                "points": [
                    {"x": 90, "y": 200},
                    {"x": 180, "y": 150},
                    {"x": 280, "y": 210},
                    {"x": 360, "y": 170}
                ],
                "width": 8,
                "color": "orange",
                "width_model": "physical_nib",
                "nib": "felt_pen"
            },
            {
                "kind": "marquee",
                "id": "crop",
                "bounds": {"x": 380, "y": 60, "width": 200, "height": 180},
                "dim_outside": 0.18,
                "label": "CROP"
            }
        ]),
        "surface",
        "hand",
    );
    let raw = guidekit::render_agent_mark_json(&req.to_string()).unwrap();
    let frame: RenderFrame = serde_json::from_str(&raw).unwrap();
    assert_eq!(frame.items.len(), 3);
    match &frame.items[0] {
        guidekit::RenderedMark::Brush { nib, ink, .. } => {
            assert_eq!(*nib, BrushNib::ChiselHighlighter);
            assert!(!ink.is_empty());
        }
        other => panic!("expected brush, got {other:?}"),
    }

    let dur = frame_ink_duration(&frame);
    assert!(dur > 0.2);

    let mut buf = RasterBuffer::new(640, 360, PixelFormat::Rgba8Premul);
    let dirty = render_frame_at(&frame, dur + 0.5, 1.0, &mut buf);
    assert!(!dirty.is_empty());

    let png = buf.encode_png();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png.len() > 2048);
}

#[test]
fn whiteboard_eraser_reply_callout_and_note_render_cleanly() {
    let mut req = show_req(
        json!([
            {
                "kind": "whiteboard",
                "id": "wb1",
                "bounds": {"x": 40, "y": 30, "width": 320, "height": 220},
                "title": "Sketch Pad",
                "paper": "dot_grid",
                "pull_out": true
            },
            {
                "kind": "brush",
                "id": "wb-stroke",
                "points": [{"x": 80, "y": 130}, {"x": 280, "y": 130}],
                "width": 12,
                "color": "orange",
                "width_model": "physical_nib",
                "nib": "felt_pen"
            },
            {
                "kind": "brush",
                "id": "wb-erase",
                "points": [{"x": 180, "y": 115}, {"x": 180, "y": 145}],
                "width": 22,
                "nib": "eraser"
            },
            {
                "kind": "reply",
                "id": "r1",
                "position": {"x": 380, "y": 240},
                "width": 240,
                "title": "Skydive Reply",
                "lines": ["Step 1 done.", "Ready for export."],
                "interval_ms": 150
            },
            {
                "kind": "callout",
                "id": "c1",
                "anchor": {"target_id": "save_button"},
                "step": 1,
                "label": "Click Save",
                "placement": "top",
                "style": "hand"
            },
            {
                "kind": "note",
                "id": "n1",
                "anchor": {"target_id": "save_button"},
                "heading": "Handwritten Note",
                "body": "Pinned cleanly to target.",
                "placement": "right"
            }
        ]),
        "surface",
        "hand",
    );
    // Register a bottom obstacle so Reply automatically shifts clear via PlatterPlacement!
    req["surface"]["obstacles"] = json!([{"x": 360, "y": 260, "width": 280, "height": 90}]);

    let raw = guidekit::render_agent_mark_json(&req.to_string()).unwrap();
    let frame: RenderFrame = serde_json::from_str(&raw).unwrap();
    assert_eq!(frame.items.len(), 6);

    // Reply shifted upward clear of the obstacle at y=260.
    match &frame.items[3] {
        guidekit::RenderedMark::Reply {
            bounds,
            placement_offset,
            ..
        } => {
            assert!(
                placement_offset.is_some(),
                "reply must avoid surface obstacle"
            );
            assert!(
                bounds.y + bounds.height <= 250.0,
                "reply should shift above obstacle: {bounds:?}"
            );
        }
        other => panic!("expected reply, got {other:?}"),
    }

    let dur = frame_ink_duration(&frame);
    let mut buf = RasterBuffer::new(640, 360, PixelFormat::Rgba8Premul);
    render_frame_at(&frame, dur + 0.6, 1.0, &mut buf);

    // Check pixel at (180, 130) where the eraser crossed the orange stroke on the whiteboard:
    // the whiteboard paper underneath must remain bright & opaque (alpha >= 230, not punched transparent!),
    // while (110, 130) still has the orange wet ink!
    let erased_off = (130 * 640 + 180) * 4;
    let erased_rgba = &buf.data()[erased_off..erased_off + 4];
    assert!(
        erased_rgba[3] >= 220 && erased_rgba[2] > 200,
        "erased pixel should reveal intact bright whiteboard paper, got {erased_rgba:?}"
    );
    let inked_off = (130 * 640 + 110) * 4;
    let inked_rgba = &buf.data()[inked_off..inked_off + 4];
    assert!(
        inked_rgba[0] > inked_rgba[2] + 40,
        "unerased whiteboard stroke should still show orange pigment, got {inked_rgba:?}"
    );
}

#[test]
fn incremental_scene_ink_handles_pre_board_chisel_wet_ink_and_eraser_with_tiny_dirty_rects() {
    let req = show_req(
        json!([
            {
                "kind": "brush",
                "id": "pre-hi",
                "points": [{"x": 40, "y": 40}, {"x": 280, "y": 40}],
                "width": 18,
                "color": "yellow",
                "opacity": 0.45,
                "nib": "chisel_highlighter"
            },
            {
                "kind": "whiteboard",
                "id": "wb-inc",
                "bounds": {"x": 40, "y": 80, "width": 360, "height": 220},
                "paper": "dot_grid",
                "pull_out": true
            },
            {
                "kind": "brush",
                "id": "wb-orange",
                "points": [{"x": 80, "y": 180}, {"x": 320, "y": 180}],
                "width": 12,
                "color": "orange",
                "width_model": "physical_nib",
                "nib": "felt_pen"
            },
            {
                "kind": "brush",
                "id": "wb-erase",
                "points": [{"x": 200, "y": 160}, {"x": 200, "y": 205}],
                "width": 22,
                "nib": "eraser"
            }
        ]),
        "surface",
        "hand",
    );
    let raw = guidekit::render_agent_mark_json(&req.to_string()).unwrap();
    let frame: RenderFrame = serde_json::from_str(&raw).unwrap();
    let dur = frame_ink_duration(&frame);

    let mut scene = IncrementalSceneInk::new(640, 360, PixelFormat::Rgba8Premul);
    scene.load_frame(&frame, 1.0);

    let mut dirty_area_sum = 0_u64;
    let steps = 40;
    for k in 1..=steps {
        let t = (dur + 0.3) * (k as f64 / steps as f64);
        let (pre_d, board_d) = scene.advance(t);
        dirty_area_sum += u64::from(pre_d.width) * u64::from(pre_d.height)
            + u64::from(board_d.width) * u64::from(board_d.height);
    }
    let avg_dirty_ratio = dirty_area_sum as f64 / (steps as f64 * (640.0 * 360.0));
    assert!(
        avg_dirty_ratio < 0.08,
        "incremental dirty rect ratio should be tiny (<8%), got {avg_dirty_ratio:.4}"
    );

    // Pre-board buffer has the yellow chisel highlighter at (160, 40)
    let hi_off = (40 * 640 + 160) * 4;
    assert!(
        scene.pre_board.data()[hi_off + 3] > 60,
        "pre_board should hold yellow chisel ink"
    );

    // On-board buffer has orange ink at (120, 180) and is cleanly erased at (200, 180)
    let ink_off = (180 * 640 + 120) * 4;
    let erased_off = (180 * 640 + 200) * 4;
    assert!(
        scene.on_board.data()[ink_off + 3] > 180,
        "on_board should hold unerased wet ink"
    );
    assert_eq!(
        scene.on_board.data()[erased_off + 3],
        0,
        "on_board eraser must clear ink cleanly to alpha 0"
    );
}

#[test]
fn slanted_chisel_has_fiber_texture_diagonal_cuts_and_callout_left_clears_target() {
    let color = Rgba::from_hex("#FFD84D", 0.46);
    let mut hi = ChiselHighlighterLayer::new(320, 120);
    let mut buf = RasterBuffer::new(320, 120, PixelFormat::Rgba8Premul);
    hi.sweep_segment_textured(
        &mut buf,
        (40.0, 60.0),
        (260.0, 60.0),
        28.0,
        color,
        4242,
        true,
        true,
    );

    // 1. Fiber striations + capillary edge pooling produce measurable tonal variation across blade width!
    let mut alphas = Vec::new();
    for y in 49..=71 {
        alphas.push(buf.data()[(y * 320 + 150) * 4 + 3]);
    }
    let min_a = *alphas.iter().min().unwrap();
    let max_a = *alphas.iter().max().unwrap();
    assert!(
        max_a - min_a >= 12,
        "chisel highlighter should show visible felt-fiber & capillary edge texture, got min={min_a} max={max_a}"
    );

    // 2. Broad Copic marker dab has anisotropic slanted footprint (> 1.5x wider along nib than thin axis).
    let mut mbuf = RasterBuffer::new(120, 120, PixelFormat::Rgba8Premul);
    let md = stamp_chisel_marker_dab(
        &mut mbuf,
        60.0,
        60.0,
        12.0,
        0.0,
        1.1,
        1.35,
        Rgba::from_hex("#FF2D78", 0.92),
        77,
    );
    assert!(!md.is_empty());
    assert!(mbuf.data()[(60 * 120 + 60) * 4 + 3] > 120);

    // 3. Callout with Placement::Left places the ENTIRE unified pill to the LEFT of the anchor (zero UI overlap).
    let layout = callout_pill_layout(
        Point {
            x: 1315.0,
            y: 200.0,
        },
        Point {
            x: 1273.0,
            y: 200.0,
        },
        Placement::Left,
        "Verify Outliner".len(),
        1.0,
        1.0,
        1578.0,
        844.0,
    );
    assert!(
        layout.pill.x + layout.pill.width <= 1275.0,
        "Left-placed callout pill must stay strictly left of target anchor: {layout:?}"
    );
}

#[test]
fn marker_fibers_never_flatten_and_spatial_3d_status_pill_and_margin_notes_render() {
    // 1. Multi-dab horizontal Copic marker stroke preserves clear bristle striation variance!
    let marker_req = show_req(
        json!([
            {
                "kind": "brush",
                "id": "copic-wave",
                "points": [{"x": 60, "y": 140}, {"x": 280, "y": 140}],
                "width": 20,
                "color": "purple",
                "opacity": 0.92,
                "width_model": "physical_nib",
                "nib": "marker"
            }
        ]),
        "surface",
        "hand",
    );
    let m_frame: RenderFrame =
        serde_json::from_str(&guidekit::render_agent_mark_json(&marker_req.to_string()).unwrap())
            .unwrap();
    let mut mbuf = RasterBuffer::new(640, 360, PixelFormat::Rgba8Premul);
    render_frame_at(&m_frame, frame_ink_duration(&m_frame) + 0.5, 1.0, &mut mbuf);
    let mut col_alphas = Vec::new();
    for y in 132..=148 {
        let a = mbuf.data()[(y * 640 + 170) * 4 + 3];
        if a > 40 {
            col_alphas.push(a);
        }
    }
    assert!(
        col_alphas.len() >= 8,
        "expected broad Copic marker band, got {} pixels",
        col_alphas.len()
    );
    let min_ma = *col_alphas.iter().min().unwrap();
    let max_ma = *col_alphas.iter().max().unwrap();
    assert!(
        max_ma - min_ma >= 24,
        "multi-dab Copic marker must keep distinct bristle fiber channels (no Beer-Lambert flattening), got min={min_ma} max={max_ma}"
    );

    // 2. 3D Box3d, perspective Circle, elevated solid Arrow, StatusPill, and Margin Note!
    let mut spatial_req = show_req(
        json!([
            {
                "kind": "box3d",
                "id": "cube-cage",
                "bounds": {"x": 110, "y": 90, "width": 160, "height": 140},
                "depth": 64,
                "color": "cyan",
                "show_axes": true,
                "label": "Cube 3D",
                "style": "clean"
            },
            {
                "kind": "circle",
                "id": "ground-orbit",
                "anchor": {"target_id": "save_button"},
                "padding": 14,
                "perspective_tilt": 0.62,
                "color": "orange",
                "style": "clean"
            },
            {
                "kind": "arrow",
                "id": "soar-arrow",
                "from": {"target_id": "save_button", "nx": 1.0, "ny": 0.5},
                "to": {"target_id": "panel_target", "nx": 0.0, "ny": 0.5},
                "elevation": 36,
                "color": "cyan",
                "style": "clean"
            },
            {
                "kind": "status_pill",
                "id": "working-pill",
                "position": {"x": 200, "y": 14},
                "variant": "working",
                "title": "Skydive · Analyzing 3D viewport",
                "dismissible": true
            },
            {
                "kind": "status_pill",
                "id": "pause-pill",
                "position": {"x": 420, "y": 14},
                "variant": "pause_confirm",
                "title": "Click to pause",
                "countdown_ms": 3000,
                "dismissible": true
            },
            {
                "kind": "underline",
                "id": "u-margin",
                "anchor": {"target_id": "panel_target"},
                "color": "orange",
                "style": "hand"
            },
            {
                "kind": "note",
                "id": "n-margin",
                "anchor": {"target_id": "panel_target"},
                "heading": "Safety Check",
                "body": "Borderless margin reading note.",
                "appearance": "margin",
                "badge_number": 10,
                "color": "orange"
            }
        ]),
        "surface",
        "hand",
    );
    spatial_req["targets"]["panel_target"] =
        json!({"x": 430, "y": 160, "width": 160, "height": 42});
    let s_frame: RenderFrame =
        serde_json::from_str(&guidekit::render_agent_mark_json(&spatial_req.to_string()).unwrap())
            .unwrap();
    assert_eq!(s_frame.items.len(), 7);
    let mut sbuf = RasterBuffer::new(640, 360, PixelFormat::Rgba8Premul);
    let dirty = render_frame_at(&s_frame, 1.2, 1.0, &mut sbuf);
    assert!(!dirty.is_empty());
    let lit = sbuf
        .data()
        .iter()
        .skip(3)
        .step_by(4)
        .filter(|&&a| a > 20)
        .count();
    assert!(
        lit > 4000,
        "expected rich 3D/pill rasterization, got {lit} lit px"
    );

    // 3. Active eraser tip is reported during live erasing and clears afterward!
    let er_req = show_req(
        json!([
            {
                "kind": "brush",
                "id": "wb-s",
                "points": [{"x": 80, "y": 180}, {"x": 280, "y": 180}],
                "width": 12,
                "color": "purple",
                "nib": "marker"
            },
            {
                "kind": "brush",
                "id": "wb-e",
                "points": [{"x": 160, "y": 150}, {"x": 190, "y": 210}],
                "width": 20,
                "nib": "eraser"
            }
        ]),
        "surface",
        "hand",
    );
    let e_frame: RenderFrame =
        serde_json::from_str(&guidekit::render_agent_mark_json(&er_req.to_string()).unwrap())
            .unwrap();
    let total = frame_ink_duration(&e_frame);
    let mut inc = IncrementalSceneInk::new(640, 360, PixelFormat::Rgba8Premul);
    inc.load_frame(&e_frame, 1.0);
    let mut saw_tip = false;
    for k in 0..40 {
        let t = total * (k as f64 / 39.0);
        inc.advance(t);
        if inc.active_eraser_tip(t).is_some() {
            saw_tip = true;
        }
    }
    assert!(saw_tip, "expected active_eraser_tip during active wipe");
    assert!(
        inc.active_eraser_tip(total + 0.5).is_none(),
        "eraser tip must disappear cleanly after wipe completes"
    );
}
