//! The catalog is the single source of truth for agent-facing marks. These
//! tests fail when the parser, the schema, the capabilities and the tool
//! manifest drift apart.
use guidekit::catalog::{self, FieldType, LIMITS, MARKS};
use guidekit::presentation::Mark;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};

fn run_cli(mode: &str, input: Option<&Value>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_guidekit"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    if let Some(input) = input {
        stdin.write_all(input.to_string().as_bytes()).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

/// Minimal JSON Schema subset: enough to check that every published keyword
/// agrees with the Rust parser on valid and invalid samples.
fn validate(schema: &Value, value: &Value, path: &str) -> Result<(), String> {
    let fail = |why: &str| Err(format!("{path}: {why}"));
    if let Some(c) = schema.get("const") {
        if c != value {
            return fail("const mismatch");
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array) {
        if !options.contains(value) {
            return fail("not in enum");
        }
    }
    if let Some(any) = schema.get("anyOf").and_then(Value::as_array) {
        if !any.iter().any(|s| validate(s, value, path).is_ok()) {
            return fail("no anyOf branch matched");
        }
    }
    if let Some(one) = schema.get("oneOf").and_then(Value::as_array) {
        let matches = one
            .iter()
            .filter(|s| validate(s, value, path).is_ok())
            .count();
        if matches != 1 {
            return fail(&format!("{matches} oneOf branches matched"));
        }
    }
    if let Some(ty) = schema.get("type") {
        let types: Vec<&str> = match ty {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let ok = types.iter().any(|t| match *t {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.is_u64() || value.is_i64(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => false,
        });
        if !ok {
            return fail(&format!("expected {types:?}"));
        }
    }
    if let Some(n) = value.as_f64() {
        if schema
            .get("minimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n < m)
        {
            return fail("below minimum");
        }
        if schema
            .get("maximum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n > m)
        {
            return fail("above maximum");
        }
        if schema
            .get("exclusiveMinimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n <= m)
        {
            return fail("not above exclusiveMinimum");
        }
    }
    if let Some(s) = value.as_str() {
        if schema
            .get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| (s.chars().count() as u64) < m)
        {
            return fail("too short");
        }
        if schema
            .get("x-max-utf8-bytes")
            .and_then(Value::as_u64)
            .is_some_and(|m| s.len() as u64 > m)
        {
            return fail("too many bytes");
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
            let ok = match pattern {
                "\\S" => !s.trim().is_empty(),
                catalog::KEY_PATTERN => {
                    (1..=128).contains(&s.len())
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                }
                catalog::HEX_COLOR_PATTERN => {
                    (s.len() == 7 || s.len() == 9)
                        && s.starts_with('#')
                        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
                }
                other => panic!("teach the test validator pattern {other}"),
            };
            if !ok {
                return fail("pattern mismatch");
            }
        }
    }
    if let Some(items) = value.as_array() {
        if schema
            .get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| (items.len() as u64) < m)
        {
            return fail("too few items");
        }
        if schema
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| items.len() as u64 > m)
        {
            return fail("too many items");
        }
        if let Some(item_schema) = schema.get("items") {
            for (i, item) in items.iter().enumerate() {
                validate(item_schema, item, &format!("{path}/{i}"))?;
            }
        }
    }
    if let Some(object) = value.as_object() {
        for name in schema
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !object.contains_key(name.as_str().unwrap()) {
                return fail(&format!("missing {name}"));
            }
        }
        let props = schema.get("properties").and_then(Value::as_object);
        for (k, v) in object {
            match props.and_then(|p| p.get(k)) {
                Some(s) => validate(s, v, &format!("{path}/{k}"))?,
                None => match schema.get("additionalProperties") {
                    Some(Value::Bool(false)) => return fail(&format!("unexpected {k}")),
                    Some(s @ Value::Object(_)) => validate(s, v, &format!("{path}/{k}"))?,
                    _ => {}
                },
            }
        }
        for rule in schema
            .get("allOf")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if validate(&rule["if"], value, path).is_ok() {
                let then = &rule["then"];
                if let Some(not) = then.get("not") {
                    if validate(not, value, path).is_ok() {
                        return fail("forbidden by allOf");
                    }
                } else {
                    validate(then, value, path)?;
                }
            }
        }
    }
    Ok(())
}

fn exhaustive_kind(mark: &Mark) -> &'static str {
    // Adding a Mark variant breaks this match until the catalog covers it.
    match mark {
        Mark::Circle { .. } => "circle",
        Mark::Arrow { .. } => "arrow",
        Mark::Underline { .. } => "underline",
        Mark::Note { .. } => "note",
        Mark::Freehand { .. } => "freehand",
        Mark::Polyline { .. } => "polyline",
        Mark::Brush { .. } => "brush",
        Mark::Text { .. } => "text",
        Mark::Gesture { .. } => "gesture",
        Mark::Pointer { .. } => "pointer",
        Mark::Ripple { .. } => "ripple",
        Mark::Spotlight { .. } => "spotlight",
        Mark::Rect { .. } => "rect",
        Mark::Line { .. } => "line",
        Mark::Arc { .. } => "arc",
        Mark::Platter { .. } => "platter",
        Mark::Marquee { .. } => "marquee",
        Mark::Whiteboard { .. } => "whiteboard",
        Mark::Reply { .. } => "reply",
        Mark::Callout { .. } => "callout",
        Mark::Box3d { .. } => "box3d",
        Mark::StatusPill { .. } => "status_pill",
    }
}

fn surface() -> Value {
    json!({"id":"display.primary","clip":{"x":0,"y":0,"width":1920,"height":1080},"scale":1.0,"theme":"light"})
}

fn targets() -> Value {
    json!({
        "save_button": {"x": 1480, "y": 80, "width": 96, "height": 40},
        "file_menu": {"x": 10, "y": 10, "width": 60, "height": 24},
        "title": {"x": 400, "y": 20, "width": 300, "height": 32},
        "layer": {"x": 100, "y": 600, "width": 200, "height": 28},
        "trash": {"x": 120, "y": 980, "width": 40, "height": 40}
    })
}

fn show_request(marks: Value) -> Value {
    json!({
        "protocol": "guidekit.agent-mark.v1",
        "operation": "show",
        "guide_id": "catalog",
        "step_id": "step",
        "surface": surface(),
        "targets": targets(),
        "marks": marks,
        "generation": 1
    })
}

#[test]
fn catalog_covers_every_mark_and_matches_serde_fields() {
    let mut kinds = BTreeSet::new();
    for spec in MARKS {
        assert!(kinds.insert(spec.kind), "duplicate kind {}", spec.kind);
        let example: Value = serde_json::from_str(spec.example).unwrap();
        let mark: Mark = serde_json::from_value(example.clone())
            .unwrap_or_else(|e| panic!("{} example: {e}", spec.kind));
        assert_eq!(exhaustive_kind(&mark), spec.kind);
        // Serde writes every field, so its key set is the parser's field set.
        let written = serde_json::to_value(&mark).unwrap();
        let serde_keys: BTreeSet<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut catalog_keys: BTreeSet<&str> = spec.fields.iter().map(|f| f.name).collect();
        catalog_keys.insert("kind");
        assert_eq!(serde_keys, catalog_keys, "{} fields drifted", spec.kind);
        // Optional catalog defaults are the values serde fills in.
        for field in spec
            .fields
            .iter()
            .filter(|f| !f.required && f.default.is_some())
        {
            if example.get(field.name).is_none() {
                let default: Value = serde_json::from_str(field.default.unwrap()).unwrap();
                let filled = &written[field.name];
                assert!(
                    filled.is_null()
                        || filled == &default
                        || filled
                            .as_f64()
                            .zip(default.as_f64())
                            .is_some_and(|(a, b)| (a - b).abs() < 1e-6),
                    "{}.{} default {default} != {filled}",
                    spec.kind,
                    field.name
                );
            }
        }
        // Every example renders visibly with the shared targets.
        let frame: Value = serde_json::from_str(
            &guidekit::render_agent_mark_json(&show_request(json!([example])).to_string()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            frame["items"].as_array().unwrap().len(),
            1,
            "{} example hidden",
            spec.kind
        );
    }
    assert_eq!(kinds.len(), 22);
}

#[test]
fn schema_accepts_what_the_parser_accepts_and_rejects_what_it_rejects() {
    let schema = guidekit::agent_mark_request_schema();
    assert_eq!(schema, run_cli("schema", None));
    let all_examples: Vec<Value> = MARKS
        .iter()
        .map(|m| serde_json::from_str(m.example).unwrap())
        .collect();
    let shipped: Value =
        serde_json::from_str(include_str!("../examples/agent-mark/request.json")).unwrap();
    for valid in [show_request(Value::Array(all_examples.clone())), shipped] {
        validate(&schema, &valid, "").unwrap();
        guidekit::render_agent_mark_json(&valid.to_string()).unwrap();
    }

    type Mutation = Box<dyn Fn(&mut Value)>;
    let mutations: Vec<(&str, Mutation)> = vec![
        (
            "unknown mark field",
            Box::new(|r| r["marks"][6]["colour"] = json!("accent")),
        ),
        (
            "unknown kind",
            Box::new(|r| r["marks"][0]["kind"] = json!("sparkle")),
        ),
        (
            "bad color",
            Box::new(|r| r["marks"][6]["color"] = json!("not_a_color")),
        ),
        (
            "zero width",
            Box::new(|r| r["marks"][6]["width"] = json!(0)),
        ),
        (
            "opacity above one",
            Box::new(|r| r["marks"][6]["opacity"] = json!(1.5)),
        ),
        (
            "blank note body",
            Box::new(|r| r["marks"][3]["body"] = json!("   ")),
        ),
        (
            "long heading",
            Box::new(|r| r["marks"][3]["heading"] = json!("h".repeat(65))),
        ),
        (
            "bad placement",
            Box::new(|r| r["marks"][3]["placement"] = json!("center")),
        ),
        (
            "too many points",
            Box::new(|r| r["marks"][5]["points"] = json!(vec![json!({"x":1,"y":1}); 257])),
        ),
        (
            "empty points",
            Box::new(|r| r["marks"][5]["points"] = json!([])),
        ),
        (
            "zero duration",
            Box::new(|r| r["marks"][8]["duration_ms"] = json!(0)),
        ),
        (
            "bad id",
            Box::new(|r| r["marks"][0]["id"] = json!("has space")),
        ),
        (
            "unsupported scale",
            Box::new(|r| r["surface"]["scale"] = json!(1.25)),
        ),
        (
            "clear without reason",
            Box::new(|r| r["operation"] = json!("clear")),
        ),
        (
            "show with reason",
            Box::new(|r| r["reason"] = json!("stop")),
        ),
        (
            "pointer with anchor and position",
            Box::new(|r| r["marks"][9]["position"] = json!({"x": 1, "y": 1})),
        ),
        (
            "ripple without location",
            Box::new(|r| {
                r["marks"][10].as_object_mut().unwrap().remove("position");
            }),
        ),
        (
            "spring response too long",
            Box::new(|r| r["marks"][9]["motion"] = json!({"kind": "spring", "response": 9})),
        ),
        (
            "linear motion without speed",
            Box::new(|r| r["marks"][9]["motion"] = json!({"kind": "linear"})),
        ),
        (
            "unknown pointer state",
            Box::new(|r| r["marks"][9]["state"] = json!("wiggle")),
        ),
        (
            "spotlight too dark",
            Box::new(|r| r["marks"][11]["dim"] = json!(0.95)),
        ),
        (
            "picture without size",
            Box::new(|r| r["picture"] = json!({"width": 0, "height": 10})),
        ),
        (
            "unknown capture hint",
            Box::new(|r| r["capture"] = json!("blur")),
        ),
        (
            "unknown top-level field",
            Box::new(|r| r["priority"] = json!(1)),
        ),
    ];
    for (name, mutate) in mutations {
        let mut invalid = show_request(Value::Array(all_examples.clone()));
        mutate(&mut invalid);
        assert!(
            validate(&schema, &invalid, "").is_err(),
            "schema accepted {name}"
        );
        assert!(
            guidekit::render_agent_mark_json(&invalid.to_string()).is_err(),
            "parser accepted {name}"
        );
    }
}

#[test]
fn limits_are_enforced_exactly_at_the_published_bounds() {
    let brush = |n: usize| json!({"kind":"brush","id":"b","points":vec![json!({"x":5,"y":5}); n]});
    assert!(guidekit::render_agent_mark_json(
        &show_request(json!([brush(LIMITS.max_points_per_stroke)])).to_string()
    )
    .is_ok());
    assert!(guidekit::render_agent_mark_json(
        &show_request(json!([brush(LIMITS.max_points_per_stroke + 1)])).to_string()
    )
    .is_err());
    let many = |n: usize| -> Value {
        (0..n)
            .map(|i| json!({"kind":"polyline","id":format!("p{i}"),"points":[{"x":1,"y":1}]}))
            .collect()
    };
    assert!(
        guidekit::render_agent_mark_json(&show_request(many(LIMITS.max_marks)).to_string()).is_ok()
    );
    assert!(guidekit::render_agent_mark_json(
        &show_request(many(LIMITS.max_marks + 1)).to_string()
    )
    .is_err());

    let caps = run_cli("capabilities", None);
    assert_eq!(caps["limits"]["max_marks"], LIMITS.max_marks);
    assert_eq!(
        caps["limits"]["max_points_per_stroke"],
        LIMITS.max_points_per_stroke
    );
    assert_eq!(
        caps["limits"]["all"]["max_note_body_bytes"],
        LIMITS.max_note_body_bytes
    );
    assert_eq!(caps["marks"].as_array().unwrap().len(), MARKS.len());
    for (cap, spec) in caps["marks"].as_array().unwrap().iter().zip(MARKS) {
        assert_eq!(cap["kind"], spec.kind);
        assert_eq!(cap["use_when"], spec.use_when);
    }
    assert_eq!(
        caps["entrypoints"]["call"]["protocol"],
        guidekit::TOOL_CALL_PROTOCOL
    );
}

#[test]
fn every_field_type_produces_a_described_schema() {
    for spec in MARKS {
        for field in spec.fields {
            let s = catalog::field_schema(field);
            assert!(
                s["description"].as_str().is_some_and(|d| !d.is_empty()),
                "{}.{}",
                spec.kind,
                field.name
            );
            if let FieldType::Points { .. } = field.ty {
                assert_eq!(s["maxItems"], LIMITS.max_points_per_stroke);
            }
        }
    }
}

fn context() -> Value {
    json!({
        "guide_id": "agent.session",
        "step_id": "step.1",
        "surface": surface(),
        "generation": 8,
        "current_generation": 7,
        "targets": {"save_button": {"x": 1480, "y": 80, "width": 96, "height": 40}}
    })
}

fn call(tool: &str, arguments: Value) -> Value {
    let input = json!({"protocol": "guidekit.tool-call.v1", "tool": tool, "arguments": arguments, "context": context()});
    let direct: Value =
        serde_json::from_str(&guidekit::call_agent_tool_json(&input.to_string()).unwrap()).unwrap();
    assert_eq!(direct, run_cli("call", Some(&input)));
    direct
}

#[test]
fn tool_manifest_is_mcp_shaped_and_derived_from_the_catalog() {
    let tools = run_cli("tools", None);
    assert_eq!(
        tools,
        serde_json::from_str::<Value>(&guidekit::agent_tools_json()).unwrap()
    );
    let list = tools["tools"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    for tool in list {
        assert!(tool["name"].as_str().unwrap().starts_with("guidekit_mark_"));
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        // Host-owned state never appears in what the model is asked to author.
        for host in [
            "surface",
            "generation",
            "current_generation",
            "guide_id",
            "step_id",
        ] {
            assert!(
                tool["inputSchema"]["properties"].get(host).is_none(),
                "{host}"
            );
        }
    }
    let show = &list[0];
    assert_eq!(
        show["inputSchema"]["properties"]["marks"],
        catalog::marks_schema()
    );
    for spec in MARKS {
        assert!(show["description"].as_str().unwrap().contains(spec.kind));
    }
}

#[test]
fn show_call_merges_host_context_and_reports_each_mark() {
    let out = call(
        "guidekit_mark_show",
        json!({
            "coordinate_space": "normalized_1000",
            // The model's estimate is replaced by the host observation.
            "targets": {"save_button": {"x": 0, "y": 0, "width": 1, "height": 1}},
            "marks": [
                {"kind": "circle", "id": "ring", "anchor": {"target_id": "save_button"}, "padding": 4},
                {"kind": "note", "id": "ghost", "anchor": {"target_id": "export_button"}, "body": "Export here."},
                {"kind": "brush", "id": "ink", "points": [{"x": 100, "y": 100}, {"x": 500, "y": 400}]},
                {"kind": "underline", "id": "below", "anchor": {"target_id": "save_button"}, "offset_y": 5000}
            ]
        }),
    );
    assert_eq!(out["is_error"], false);
    let frame = &out["frame"];
    assert_eq!(frame["protocol"], "guidekit.agent-mark.v1");
    assert_eq!(frame["status"], "rendered");
    assert_eq!(frame["generation"], 8);
    assert_eq!(
        frame["items"][0]["bounds"],
        json!({"x": 1476.0, "y": 76.0, "width": 104.0, "height": 48.0})
    );
    assert_eq!(
        frame["items"][1]["segments"][0][0],
        json!({"x": 192.0, "y": 108.0})
    );
    let report = &out["report"];
    assert_eq!(report["requested"], 4);
    assert_eq!(report["visible"], 2);
    let outcomes: Vec<(&str, &str)> = report["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["id"].as_str().unwrap(), m["outcome"].as_str().unwrap()))
        .collect();
    assert_eq!(
        outcomes,
        [
            ("ring", "visible"),
            ("ghost", "hidden"),
            ("ink", "visible"),
            ("below", "clipped_out")
        ]
    );
    assert_eq!(
        report["marks"][1]["missing_targets"],
        json!(["export_button"])
    );
    assert_eq!(report["overridden_targets"], json!(["save_button"]));
    let summary = report["summary"].as_str().unwrap();
    assert!(summary.starts_with("2 of 4 marks visible."), "{summary}");
    assert!(summary.contains("export_button"));
}

#[test]
fn model_mistakes_are_tool_errors_and_host_mistakes_fail() {
    let bad = call(
        "guidekit_mark_show",
        json!({"marks": [{"kind": "brush", "id": "x", "points": [{"x": 1, "y": 1}], "colour": "red"}]}),
    );
    assert_eq!(bad["is_error"], true);
    assert!(bad["error"].as_str().unwrap().contains("colour"));
    assert!(bad.get("frame").is_none());

    let invalid_width = call(
        "guidekit_mark_show",
        json!({"marks": [{"kind": "brush", "id": "x", "points": [{"x": 1, "y": 1}], "width": 999}]}),
    );
    assert_eq!(invalid_width["is_error"], true);
    assert!(invalid_width["error"]
        .as_str()
        .unwrap()
        .contains("brush width"));

    for (tool, protocol) in [
        ("guidekit_mark_draw", "guidekit.tool-call.v1"),
        ("guidekit_mark_show", "guidekit.tool-call.v0"),
    ] {
        let input = json!({"protocol": protocol, "tool": tool, "arguments": {"marks": []}, "context": context()});
        assert!(guidekit::call_agent_tool_json(&input.to_string()).is_err());
    }
    let mut missing_surface = json!({"protocol": "guidekit.tool-call.v1", "tool": "guidekit_mark_show", "arguments": {"marks": []}, "context": context()});
    missing_surface["context"]
        .as_object_mut()
        .unwrap()
        .remove("surface");
    assert!(guidekit::call_agent_tool_json(&missing_surface.to_string()).is_err());
}

#[test]
fn clear_call_follows_agent_mark_generation_rules() {
    let cleared = call("guidekit_mark_clear", json!({"reason": "takeover"}));
    assert_eq!(cleared["is_error"], false);
    assert_eq!(cleared["frame"]["status"], "cleared");
    assert_eq!(cleared["frame"]["cancel_reason"], "takeover");
    assert_eq!(cleared["frame"]["generation"], 9);
    assert!(cleared.get("report").is_none());
    let missing = call("guidekit_mark_clear", json!({}));
    assert_eq!(missing["is_error"], true);
}
