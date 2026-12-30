use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub mod agent;
pub mod catalog;
pub mod ink;
pub mod physics;
pub mod presentation;
pub mod raster;
pub mod stream;
pub mod tools;
pub use agent::{
    agent_capabilities_json, render_agent_mark, render_agent_mark_json, AgentMarkOperation,
    AgentMarkRequest, CaptureHint, CoordinateSpace, PictureSize, AGENT_MARK_PROTOCOL,
};
pub use catalog::{agent_mark_request_schema, MarkSpec, LIMITS, MARKS};
pub use ink::{
    hit_test_selection_handle, selection_handle_rects, InkPen, InkSample, InkScribe, InkStroke,
    InkStyle, MarqueeHandle, ALL_MARQUEE_HANDLES,
};
pub use physics::{
    critically_damped_ease, effective_pointer_distance, evaluate_cursor_motion, ink_noise,
    pointer_move_duration_preset, pointer_move_duration_speed, resolve_platter_offsets,
    resolve_skydive_color, smooth_ink_polyline, spring_pop, spring_pop_scale, CursorFlightMode,
    CursorFrameState, CursorSegment, InkDab, InkPacer, LayoutMetrics, PointerSpeedPreset,
    RasterInkPen, Spring2D, SpringParams, TapBurst, TapRing, TextStyle, TrailSample, Vec2,
};
pub use presentation::{
    render_presentation_json, BrushNib, BrushWidthModel, MarqueeAction, NoteAppearance,
    RenderFrame, RenderedMark, StatusPillVariant, TextAlign, WhiteboardPaper,
};
pub use raster::{
    callout_pill_layout, draw_gaussian_box_shadow, draw_marquee, frame_ink_duration,
    mark_ink_duration, rasterize_ink_stroke, rasterize_marker_stroke, render_frame_at,
    stamp_beer_lambert_dab, stamp_chisel_marker_dab, stamp_chisel_marker_dab_oriented,
    ActiveEraserTip, CalloutLayout, ChiselHighlighterLayer, DirtyRect, IncrementalInkLayer,
    IncrementalSceneInk, PixelFormat, RasterBuffer, Rgba,
};
pub use stream::{InkStream, INK_PROTOCOL};
pub use tools::{agent_tools_json, call_agent_tool_json, PATCH_TOOL, TOOL_CALL_PROTOCOL};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    guide: Guide,
    facts: HashMap<String, bool>,
    #[serde(default)]
    previous_step: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Guide {
    id: String,
    version: u32,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    id: String,
    instruction: String,
    condition: String,
}

fn key(s: &str) -> bool {
    (1..=catalog::LIMITS.max_key_bytes).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn evaluate(req: Request) -> Result<Value, String> {
    let guide = req.guide;
    if guide.version != 1 || !key(&guide.id) || !(1..=256).contains(&guide.steps.len()) {
        return Err("invalid guide id, version or step count".into());
    }
    let mut ids = HashSet::new();
    for step in &guide.steps {
        if !key(&step.id)
            || !ids.insert(&step.id)
            || !key(&step.condition)
            || step.instruction.trim().is_empty()
            || step.instruction.len() > 4096
        {
            return Err(format!("invalid or duplicate step: {}", step.id));
        }
    }
    let active = guide
        .steps
        .iter()
        .position(|s| !req.facts.get(&s.condition).copied().unwrap_or(false));
    let mut out = match active {
        Some(i) => {
            let s = &guide.steps[i];
            json!({"status":"active","step_id":s.id,"instruction":s.instruction})
        }
        None => json!({"status":"completed","step_id":null}),
    };
    if let Some(prev) = req.previous_step {
        let old = guide
            .steps
            .iter()
            .position(|s| s.id == prev)
            .ok_or("unknown previous_step")?;
        out["event"] = json!(match active {
            None => "completed",
            Some(i) if i < old => "recovery",
            Some(i) if i > old => "advanced",
            _ => "unchanged",
        });
    }
    Ok(out)
}

/// Evaluate a complete snapshot. Missing facts are false. No guide code runs.
pub fn evaluate_json(request: &str) -> Result<String, String> {
    let req = serde_json::from_str(request).map_err(|e| e.to_string())?;
    evaluate(req).map(|v| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Value {
        json!({"guide":{"id":"sample","version":1,"steps":[
        {"id":"a","instruction":"A","condition":"a.done"},
        {"id":"b","instruction":"B","condition":"b.done"}]},"facts":{}})
    }
    #[test]
    fn transitions() {
        let mut r = request();
        for (facts, prev, event, id) in [
            (json!({}), "b", "recovery", json!("a")),
            (json!({"a.done":true}), "a", "advanced", json!("b")),
            (
                json!({"a.done":true,"b.done":true}),
                "b",
                "completed",
                Value::Null,
            ),
        ] {
            r["facts"] = facts;
            r["previous_step"] = json!(prev);
            let out: Value = serde_json::from_str(&evaluate_json(&r.to_string()).unwrap()).unwrap();
            assert_eq!(out["step_id"], id);
            assert_eq!(out["event"], event);
        }
    }
    #[test]
    fn rejects_invalid() {
        for (path, value) in [
            ("/guide/version", json!(2)),
            ("/guide/steps/1/id", json!("a")),
            ("/facts", json!({"ok":1})),
            ("/guide/steps", json!([])),
        ] {
            let mut r = request();
            *r.pointer_mut(path).unwrap() = value;
            assert!(evaluate_json(&r.to_string()).is_err());
        }
        let mut r = request();
        r["guide"]["steps"][0]["exec"] = json!("forbidden");
        assert!(evaluate_json(&r.to_string()).is_err());
    }
}
