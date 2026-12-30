//! Dependency-free timing harness for the per-frame hot paths.
//!
//! Run with `cargo bench --bench hot_paths`. Pass a filter substring to run a
//! subset, for example `cargo bench --bench hot_paths -- crossing`.
use serde_json::{json, Value};
use std::hint::black_box;
use std::time::{Duration, Instant};

fn surface() -> Value {
    json!({
        "id": "display.primary",
        "clip": {"x": 0, "y": 0, "width": 1920, "height": 1080},
        "scale": 1.0,
        "theme": "dark"
    })
}

/// 128 brushes x 256 points. `crossing` zig-zags every segment across the clip
/// edge so each one takes the exact clipping path instead of the inside fast path.
fn brush_request(crossing: bool) -> String {
    let marks: Vec<Value> = (0..128)
        .map(|m| {
            let points: Vec<Value> = (0..256)
                .map(|i| {
                    let x = (i as f32) * 7.3 + (m as f32) * 0.37;
                    let y = if crossing {
                        if i % 2 == 0 {
                            -40.0 - m as f32
                        } else {
                            1120.0 + m as f32
                        }
                    } else {
                        200.0 + ((i * 37 + m * 11) % 600) as f32
                    };
                    json!({"x": x, "y": y})
                })
                .collect();
            json!({"kind": "brush", "id": format!("b{m}"), "points": points, "width": 4, "color": "accent"})
        })
        .collect();
    json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "guide_id": "bench",
        "step_id": "step",
        "surface": surface(),
        "marks": marks,
        "generation": 2,
        "current_generation": 1
    })
    .to_string()
}

fn target_request() -> String {
    let mut targets = serde_json::Map::new();
    let mut marks = Vec::new();
    for i in 0..32 {
        let id = format!("t{i}");
        targets.insert(
            id.clone(),
            json!({"x": 40 + i * 50, "y": 60 + i * 25, "width": 96, "height": 32}),
        );
        marks.push(json!({"kind": "circle", "id": format!("c{i}"), "anchor": {"target_id": id}, "padding": 6}));
        marks.push(json!({"kind": "note", "id": format!("n{i}"), "anchor": {"target_id": id}, "heading": "Here", "body": "Click this control to continue."}));
        marks.push(json!({"kind": "gesture", "id": format!("g{i}"), "from": {"target_id": id}, "to": {"target_id": "t0"}, "duration_ms": 400, "progress": 0.37}));
    }
    json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "guide_id": "bench",
        "step_id": "step",
        "surface": surface(),
        "targets": targets,
        "marks": marks,
        "generation": 2
    })
    .to_string()
}

fn stream_lines(events: usize) -> Vec<String> {
    let mut lines = vec![
        json!({"seq":1,"op":"open","protocol":"guidekit.ink.v1","surface":surface()}).to_string(),
    ];
    let mut seq = 2;
    let mut t = 0.0_f32;
    let mut next = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|_| {
                t += 0.05;
                json!({"x": 960.0 + 400.0 * t.cos(), "y": 540.0 + 300.0 * (t * 1.3).sin()})
            })
            .collect()
    };
    for stroke in 0..events / 64 {
        lines.push(json!({"seq":seq,"op":"begin","id":format!("s{stroke}"),"width":5,"color":"#FF5533","points":next(4)}).to_string());
        seq += 1;
        for _ in 0..62 {
            lines.push(
                json!({"seq":seq,"op":"append","id":format!("s{stroke}"),"points":next(8)})
                    .to_string(),
            );
            seq += 1;
        }
        lines.push(json!({"seq":seq,"op":"end","id":format!("s{stroke}")}).to_string());
        seq += 1;
    }
    lines
}

fn bench<F: FnMut()>(filter: &Option<String>, name: &str, units: &str, per_iter: f64, mut f: F) {
    if filter.as_ref().is_some_and(|f| !name.contains(f.as_str())) {
        return;
    }
    // Warm up, then size the batch to roughly one second.
    let start = Instant::now();
    let mut warm = 0_u64;
    while start.elapsed() < Duration::from_millis(200) {
        f();
        warm += 1;
    }
    let per = start.elapsed().as_secs_f64() / warm as f64;
    let iters = ((1.0 / per) as u64).clamp(3, 1_000_000);
    let mut samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let t = Instant::now();
        for _ in 0..iters {
            f();
        }
        samples.push(t.elapsed().as_secs_f64() / iters as f64);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = samples[2];
    println!(
        "{name:<34} {:>10.1} us/iter {:>12.0} {units}/s",
        median * 1e6,
        per_iter / median
    );
}

fn main() {
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let inside = brush_request(false);
    let crossing = brush_request(true);
    let targets = target_request();
    let lines = stream_lines(16_384);

    bench(
        &filter,
        "json/parse_value_inside",
        "bytes",
        inside.len() as f64,
        || {
            black_box(serde_json::from_str::<Value>(black_box(&inside)).unwrap());
        },
    );
    bench(
        &filter,
        "mark/brush_inside_32k_points",
        "points",
        32768.0,
        || {
            black_box(guidekit::render_agent_mark_json(black_box(&inside)).unwrap());
        },
    );
    bench(
        &filter,
        "mark/brush_crossing_32k_points",
        "points",
        32768.0,
        || {
            black_box(guidekit::render_agent_mark_json(black_box(&crossing)).unwrap());
        },
    );
    bench(&filter, "mark/targets_96_marks", "marks", 96.0, || {
        black_box(guidekit::render_agent_mark_json(black_box(&targets)).unwrap());
    });
    bench(
        &filter,
        "stream/process_16k_events",
        "events",
        lines.len() as f64,
        || {
            let mut s = guidekit::InkStream::default();
            for line in &lines {
                black_box(s.process_json(black_box(line)));
            }
        },
    );
    bench(&filter, "capabilities/json", "calls", 1.0, || {
        black_box(guidekit::agent_capabilities_json());
    });
}
