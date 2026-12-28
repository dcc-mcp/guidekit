use guidekit::{InkStream, INK_PROTOCOL};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn open() -> Value {
    json!({"op":"open","protocol":INK_PROTOCOL,"seq":1,"coordinate_space":"normalized_1000",
        "surface":{"id":"primary","theme":"light","scale":1,"device_pixel_ratio":1.5,
        "clip":{"x":20.5,"y":30.5,"width":800,"height":400}}})
}
fn begin(n: u64) -> Value {
    json!({"op":"begin","seq":n,"id":"ink","color":"#007AFF","width":4,"points":[{"x":0,"y":250}]})
}
fn run(s: &mut InkStream, v: Value) -> Value {
    serde_json::from_str(&s.process_json(&v.to_string())).unwrap()
}
fn ok(s: &mut InkStream, v: Value) -> Value {
    let r = run(s, v);
    assert_eq!(r["status"], "ok", "{r}");
    r
}
fn started() -> InkStream {
    let mut s = InkStream::default();
    ok(&mut s, open());
    ok(&mut s, begin(2));
    s
}

#[test]
fn session_lift_cancel_clear_and_late_packets() {
    let mut s = started();
    ok(&mut s, json!({"seq":3,"id":"ink","op":"end"}));
    assert_eq!(
        run(&mut s, json!({"seq":4,"id":"ink","op":"cancel"}))["last_seq"],
        3
    );
    ok(&mut s, begin(4));
    ok(&mut s, json!({"seq":5,"op":"cancel","id":"ink"}));
    ok(&mut s, begin(6));
    ok(&mut s, json!({"seq":40,"op":"clear"}));
    for v in [
        begin(7),
        begin(40),
        begin(42),
        json!({"seq":41,"id":"ink","op":"end"}),
    ] {
        assert_eq!(run(&mut s, v)["last_seq"], 40);
    }
    ok(&mut s, begin(41));
}

#[test]
fn raw_stream_coordinates_share_the_nonzero_clip_origin() {
    let mut s = InkStream::default();
    let mut req = open();
    req.as_object_mut().unwrap().remove("coordinate_space");
    ok(&mut s, req);
    let invalid = run(&mut s, begin(2));
    assert_eq!(invalid["last_seq"], 1);
    let mut first = begin(2);
    first["points"] = json!([{"x":20.5,"y":30.5}]);
    let d = ok(&mut s, first);
    assert_eq!(d["points"][0], json!({"x":20.5,"y":30.5}));
    let next = ok(
        &mut s,
        json!({"op":"append","seq":3,"id":"ink","points":[{"x":25.5,"y":66.5}]}),
    );
    assert_eq!(next["cubics"][0][3], json!({"x":25.5,"y":66.5}));
}

#[test]
fn equal_sequences_never_commit_or_clear_another_event() {
    let mut s = started();
    for event in [
        json!({"op":"end","seq":2,"id":"ink"}),
        json!({"op":"cancel","seq":2,"id":"ink"}),
        json!({"op":"clear","seq":2}),
        json!({"op":"append","seq":2,"id":"ink","points":[{"x":500,"y":800}]}),
    ] {
        let result = run(&mut s, event);
        assert_eq!(result["status"], "error");
        assert_eq!(result["last_seq"], 2);
    }
    let next = ok(
        &mut s,
        json!({"op":"append","seq":3,"id":"ink","points":[{"x":100,"y":250}]}),
    );
    assert_eq!(next["cubics"][0][0], json!({"x":20.5,"y":130.5}));
    ok(&mut s, json!({"op":"clear","seq":4}));
    assert_eq!(run(&mut s, begin(4))["last_seq"], 4);
    ok(&mut s, begin(5));
}

#[test]
fn bad_batch_does_not_move_tip_or_consume_sequence() {
    let mut s = started();
    let huge = vec![json!({"x":0,"y":0}); 257];
    for v in [
        begin(3),
        json!({"op":"append","seq":3,"id":"other","points":[{"x":2,"y":4}]}),
        json!({"op":"append","seq":3,"id":"ink","points":[{"x":200,"y":500},{"x":1001,"y":2}]}),
        json!({"op":"append","seq":3,"id":"ink","points":huge}),
        json!({"op":"append","seq":3,"id":"ink","points":[]}),
        json!({"op":"clear","seq":3,"unknown":0}),
    ] {
        assert_eq!(run(&mut s, v)["last_seq"], 2);
    }
    let r = ok(
        &mut s,
        json!({"op":"append","seq":3,"id":"ink","points":[{"x":1000,"y":500}]}),
    );
    assert_eq!(r["cubics"][0][0], json!({"x":20.5,"y":130.5}));
    assert_eq!(r["cubics"][0][3], json!({"x":820.5,"y":230.5}));
}

#[test]
fn curve_is_invariant_to_packet_boundaries_and_repeated_points() {
    let p = json!([{"x":70,"y":400},{"x":70,"y":400},{"x":200,"y":420},{"x":0,"y":0}]);
    let mut a = started();
    let mut b = started();
    let all = ok(&mut a, json!({"seq":3,"op":"append","id":"ink","points":p}));
    let mut split = Vec::new();
    for (i, point) in p.as_array().unwrap().iter().enumerate() {
        let d = ok(
            &mut b,
            json!({"seq":3+i,"op":"append","id":"ink","points":[point]}),
        );
        assert_eq!(d["points"].as_array().unwrap().len(), 1);
        split.extend(d["cubics"].as_array().unwrap().clone());
    }
    assert_eq!(split.len(), 3);
    assert_eq!(Value::Array(split), all["cubics"]);
}

#[test]
fn accepts_long_strokes_without_returning_old_points() {
    let mut s = started();
    for n in 3..=400 {
        let out = ok(
            &mut s,
            json!({"seq":n,"op":"append","id":"ink","points":[{"x":n,"y":0}]}),
        );
        assert_eq!(out["cubics"].as_array().unwrap().len(), 1);
    }
    ok(&mut s, json!({"seq":401,"op":"end","id":"ink"}));
    assert_eq!(ok(&mut s, begin(402))["cubics"], json!([]));
}

#[test]
fn rejects_bad_open_and_invalid_styles() {
    let mut s = InkStream::default();
    let mut v = open();
    v["protocol"] = json!("unknown");
    assert_eq!(run(&mut s, v)["status"], "error");
    let mut raw = open();
    raw["coordinate_space"] = json!("surface");
    ok(&mut s, raw);
    let mut b = begin(2);
    assert_eq!(run(&mut s, b.clone())["status"], "error");
    b["points"][0]["x"] = json!(50);
    for bad in [json!("#FF000080"), json!("url(x)"), json!("#abc")] {
        b["color"] = bad;
        assert_eq!(run(&mut s, b.clone())["status"], "error");
    }
    b["color"] = json!("#ff0000");
    ok(&mut s, b);
}

#[test]
fn malformed_and_oversized_lines_drain_before_retry() {
    let mut buf = vec![b'x'; 100000];
    buf.extend_from_slice(b"\n\xff\n");
    writeln!(buf, "{}\r", open()).unwrap();
    let mut out = Vec::new();
    guidekit::stream::serve(&buf[..], &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["status"], "error");
    assert_eq!(lines[1]["last_seq"], 0);
    assert_eq!(lines[2]["status"], "ok");
}

#[test]
fn handwriting_uses_surface_coordinates_and_cannot_interrupt_a_stroke() {
    let mut s = started();
    let mut v = json!({"op":"write","seq":3,"position":{"x":500,"y":250},"text":"手写","font_size":36,"color":"#003377"});
    assert_eq!(run(&mut s, v.clone())["last_seq"], 2);
    ok(&mut s, json!({"op":"cancel","seq":3,"id":"ink"}));
    v["seq"] = json!(4);
    assert_eq!(
        ok(&mut s, v.clone())["position"],
        json!({"x":420.5,"y":130.5})
    );
    v["seq"] = json!(5);
    v["text"] = json!("one\ntwo");
    assert_eq!(run(&mut s, v)["last_seq"], 4);
    ok(&mut s, json!({"op":"clear","seq":5}));
}

#[test]
fn paint_validates_entire_batch_and_maps_independent_sweeps() {
    let mut s = started();
    let stroke =
        json!({"from":{"x":0,"y":1000},"to":{"x":500,"y":250},"width":1.5,"color":"#FFAABB"});
    let mut event = json!({"op":"paint","seq":3,"strokes":[stroke,stroke]});
    assert_eq!(run(&mut s, event.clone())["last_seq"], 2);
    ok(&mut s, json!({"op":"end","seq":3,"id":"ink"}));
    event["seq"] = json!(4);
    event["strokes"][1]["to"]["y"] = json!(2000);
    assert_eq!(run(&mut s, event.clone())["last_seq"], 3);
    event["strokes"] = json!(vec![stroke.clone(); 129]);
    assert_eq!(run(&mut s, event.clone())["last_seq"], 3);
    event["strokes"] = json!([stroke]);
    let accepted = ok(&mut s, event);
    assert_eq!(accepted["strokes"][0]["from"], json!({"x":20.5,"y":430.5}));
    assert_eq!(accepted["strokes"][0]["to"], json!({"x":420.5,"y":130.5}));
    ok(&mut s, json!({"seq":5,"op":"clear"}));
}

#[test]
fn retained_board_zoom_uses_absolute_geometry_and_preserves_the_pivot() {
    let mut s = InkStream::default();
    ok(&mut s, open());
    let start = ok(
        &mut s,
        json!({"seq":2,"op":"panel","factor":1.0,"board":{
        "id":"note","anchor":{"x":500,"y":500},"pivot":{"x":0.25,"y":0.5},
        "background":"#101010","border":"#00bbcc","width":240,"height":120,"radius":14,
        "lines":[{"position":{"x":20,"y":30},"text":"选择 Windows","font_size":28,"color":"#FFFFFF"}]}}),
    );
    let resize =
        |seq: u64, factor: f32| json!({"seq":seq,"op":"resize","id":"note","factor":factor});
    for (n, scale) in [(3, 1.25_f32), (4, 0.75), (5, 1.5), (6, 1.0)] {
        let d = ok(&mut s, resize(n, scale));
        let g = &d["selection"];
        let k = f64::from(scale);
        assert_eq!(g["bounds"]["width"], 240.0 * k);
        assert_eq!(g["bounds"]["height"], 120.0 * k);
        assert_eq!(g["radius"], 14.0 * k);
        assert_eq!(g["bounds"]["x"], 420.5 - 60.0 * k);
        assert_eq!(g["bounds"]["y"], 230.5 - 60.0 * k);
        assert_eq!(g["lines"][0]["position"]["x"], 420.5 - 40.0 * k);
        assert_eq!(g["lines"][0]["position"]["y"], 230.5 - 30.0 * k);
        assert_eq!(g["lines"][0]["font_size"], 28.0 * k);
        if scale == 1.0 {
            assert_eq!(g, &start["selection"]);
        }
    }
    for event in [
        resize(7, 4.0),
        resize(7, 0.1),
        begin(7),
        json!({"op":"resize","seq":7,"id":"wrong","factor":1}),
    ] {
        assert_eq!(run(&mut s, event)["last_seq"], 6);
    }
    ok(&mut s, json!({"op":"clear","seq":7}));
    assert_eq!(run(&mut s, resize(8, 1.0))["last_seq"], 7);
}

#[test]
fn reply_is_distinct_from_handwriting_and_preserves_timing_on_resize() {
    let mut s = InkStream::default();
    ok(&mut s, open());
    let mut req = json!({"seq":2,"op":"reply","id":"tip","anchor":{"x":500,"y":500},
        "pivot":{"x":0.5,"y":0.5},"width":290,"font_size":22,"factor":1,
        "interval_ms":0,"lines":["DCC Buddy","选 Windows 版"]});
    assert_eq!(run(&mut s, req.clone())["last_seq"], 1);
    req["interval_ms"] = json!(55);
    let d = ok(&mut s, req);
    assert_eq!(d["selection"]["background"], "#111317");
    assert_eq!(d["selection"]["instant"], false);
    assert_eq!(d["selection"]["lines"][1]["text"], "选 Windows 版");
    let enlarged = ok(
        &mut s,
        json!({"seq":3,"op":"resize","id":"tip","factor":1.25}),
    );
    assert_eq!(enlarged["selection"]["interval_ms"], 55);
    assert_eq!(enlarged["selection"]["lines"][1]["font_size"], 27.5);
    ok(&mut s, json!({"seq":4,"op":"clear"}));
    let restore = ok(
        &mut s,
        json!({"seq":5,"op":"reply","id":"tip","anchor":{"x":500,"y":500},
        "pivot":{"x":0.5,"y":0.5},"width":290,"font_size":22,"factor":1,"instant":true,
        "interval_ms":55,"lines":["DCC Buddy","选 Windows 版"]}),
    );
    assert_eq!(restore["selection"]["instant"], true);
    assert_eq!(restore["selection"]["interval_ms"], 55);
    let resize = ok(
        &mut s,
        json!({"seq":6,"op":"resize","id":"tip","factor":1.25}),
    );
    assert_eq!(resize["selection"]["instant"], true);
    ok(&mut s, json!({"seq":7,"op":"clear"}));
    ok(&mut s, begin(8));
}

#[test]
fn cli_replies_before_eof_and_matches_sdk() {
    let mut p = Command::new(env!("CARGO_BIN_EXE_guidekit"))
        .arg("stream")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(p.stdout.take().unwrap());
    let mut s = InkStream::default();
    for v in [
        open(),
        begin(2),
        json!({"seq":3,"op":"append","id":"ink","points":[{"x":750,"y":50}]}),
        json!({"seq":4,"op":"clear"}),
    ] {
        writeln!(p.stdin.as_mut().unwrap(), "{v}").unwrap();
        let mut line = String::new();
        assert!(out.read_line(&mut line).unwrap() > 0);
        assert_eq!(line.trim(), s.process_json(&v.to_string()));
    }
    drop(p.stdin.take());
    assert!(p.wait().unwrap().success());
}
