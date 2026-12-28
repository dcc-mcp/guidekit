use crate::presentation::{
    render_decided, CancelReason, FrameAction, GenerationPolicy, Mark, PresentationContract,
    RenderRequest, Surface,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const AGENT_MARK_PROTOCOL: &str = "guidekit.agent-mark.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordinateSpace {
    Surface,
    #[serde(rename = "normalized_1000")]
    Normalized1000,
}

impl Default for CoordinateSpace {
    fn default() -> Self {
        Self::Surface
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMarkOperation {
    Show,
    Clear,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentMarkRequest {
    pub protocol: String,
    pub operation: AgentMarkOperation,
    pub guide_id: String,
    pub step_id: String,
    pub surface: Surface,
    #[serde(default)]
    pub coordinate_space: CoordinateSpace,
    #[serde(default)]
    pub targets: HashMap<String, crate::presentation::Bounds>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub reduced_motion: bool,
    pub generation: u64,
    #[serde(default)]
    pub current_generation: Option<u64>,
    #[serde(default)]
    pub reason: Option<CancelReason>,
}

pub fn render_agent_mark_json(request: &str) -> Result<String, String> {
    let request: AgentMarkRequest = serde_json::from_str(request).map_err(|e| e.to_string())?;
    if request.protocol != AGENT_MARK_PROTOCOL {
        return Err(format!(
            "unsupported agent mark protocol: {}",
            request.protocol
        ));
    }

    let cancel_reason = match request.operation {
        AgentMarkOperation::Show => {
            if request.reason.is_some() {
                return Err("show operation cannot include reason".into());
            }
            None
        }
        AgentMarkOperation::Clear => Some(
            request
                .reason
                .ok_or("clear operation requires reason: stop, takeover or step_change")?,
        ),
    };

    let surface = request.surface;
    // Decide once, before normalizing obsolete geometry. Only a fresh show
    // can create ink. A scoped clear must be able to remove it unconditionally.
    let action = GenerationPolicy::AgentMarkV1.decide(
        request.generation,
        request.current_generation,
        cancel_reason,
    )?;
    let marks = if matches!(action, FrameAction::Render) {
        normalize_marks(request.marks, surface.clip, request.coordinate_space)?
    } else {
        Vec::new()
    };
    let render_request = RenderRequest {
        contract: PresentationContract {
            version: crate::presentation::PRESENTATION_VERSION,
            guide_id: request.guide_id,
            step_id: request.step_id,
            marks,
        },
        surface,
        targets: request.targets,
        reduced_motion: request.reduced_motion,
        generation: request.generation,
        current_generation: request.current_generation,
        cancel_reason,
    };
    let frame = render_decided(&render_request, action)?;
    let mut output = serde_json::to_value(frame).map_err(|e| e.to_string())?;
    let object = output
        .as_object_mut()
        .ok_or("rendered agent mark frame was not an object")?;
    object.insert("protocol".into(), json!(AGENT_MARK_PROTOCOL));
    object.insert("operation".into(), json!(request.operation));
    serde_json::to_string(&output).map_err(|e| e.to_string())
}

pub fn agent_capabilities_json() -> String {
    let capabilities: Value = json!({
        "protocol": AGENT_MARK_PROTOCOL,
        "command": "guidekit mark",
        "entrypoints": {
            "render": {
                "command":"guidekit render",
                "rust":"guidekit::render_presentation_json",
                "contract_version":crate::presentation::PRESENTATION_VERSION,
                "counter":"generation",
                "equal_show":"rendered",
                "older_cancel":"stale",
                "equal_cancel":"cleared",
                "cancel_field":"cancel_reason"
            },
            "mark": {
                "command":"guidekit mark",
                "rust":"guidekit::render_agent_mark_json",
                "protocol":AGENT_MARK_PROTOCOL,
                "counter":"generation",
                "equal_show":"stale",
                "older_cancel":"cleared",
                "equal_cancel":"cleared",
                "cancel_field":"operation=clear, reason"
            },
            "stream": {
                "command":"guidekit stream",
                "rust":"guidekit::InkStream",
                "protocol":crate::INK_PROTOCOL,
                "counter":"seq",
                "duplicate":"error",
                "older_clear":"error"
            }
        },
        "stream": {
            "protocol": crate::INK_PROTOCOL,
            "command": "guidekit stream",
            "transport": "ndjson",
            "operations": ["open","begin","append","end","cancel","paint","write","panel","reply","resize","clear"],
            "write":{"required":["position","text","font_size","color"],"font":"handwriting","display":"one committed run per event","font_size":[6,144]},
            "panel":{"required":["board","factor"],"font":"handwriting","display":"all lines together","board_fields":["id","anchor","pivot","width","height","radius","background","border","lines"],"line_fields":["position","text","font_size","color"]},
            "reply": {"required":["id","anchor","pivot","width","font_size","lines","interval_ms","factor"],"font":"system","display":"rounded dark plate with progressive text elements","interval_ms":[12,500],"max_lines":6,"font_size":[12,96],"instant":"optional boolean for restoring a previously presented message without replay"},
            "selection": {"absolute_scale":[0.25,4.0],"max_lines":16,"max_active":1,"allowed_while_selected":["resize","clear"],"pivot":"fraction of original width and height","line_position":"local to unscaled board"},
            "sequence":{"first":1,"strict":true,"only_clear_can_skip":true,"rejected_event_advances":false},
            "max_line_bytes":512,
            "max_sweeps_per_event": crate::stream::MAX_SWEEPS,
            "max_event_bytes": crate::stream::MAX_EVENT_BYTES,
            "max_points_per_event": crate::stream::MAX_POINTS,
            "brush": "opaque #RRGGBB, round"
        },
        "operations": [
            {"name": "show", "description": "Replace the current inert overlay frame."},
            {"name": "clear", "description": "Clear all marks with an explicit reason."}
        ],
        "marks": [
            {"kind": "circle", "scope": "target", "description": "Circle a target bounds."},
            {"kind": "arrow", "scope": "target", "description": "Draw a target-to-target direction arrow."},
            {"kind": "underline", "scope": "target", "description": "Underline a target."},
            {"kind": "note", "scope": "target", "description": "Attach a note to a target. The heading uses the handwriting font stack."},
            {"kind": "freehand", "scope": "target", "description": "Draw points relative to a target origin."},
            {"kind": "polyline", "scope": "screen", "description": "Draw a screen-space polyline with default theme styling."},
            {"kind": "brush", "scope": "screen", "description": "Draw a screen-space brush stroke with width, color, opacity, cap and join."},
            {"kind": "text", "scope": "screen", "description": "Place typed text at a screen-space point. Use font=handwriting for a handwritten note."},
            {"kind": "gesture", "scope": "target", "description": "Show an inert drag preview and optional ghost pointer."}
        ],
        "limits": {
            "max_marks": 128,
            "max_points_per_stroke": 256,
            "max_input_bytes": 1048576,
            "supported_scales": [1.0, 1.5, 2.0]
        },
        "safety": {
            "side_effects": "none",
            "input_execution": false,
            "speech": false,
            "input_passthrough": true,
            "host_must_clip_drawn_pixels": true
        },
        "generation": {
            "applies_to":AGENT_MARK_PROTOCOL,
            "maximum_reserved_for_cleanup":"18446744073709551615",
            "show_replaces_previous_frame": true,
            "late_frames_are_stale": true,
            "show_must_exceed_current":true,
            "clear_generation":"saturating_add(max(generation, current_generation), 1)",
            "clear_requires_reason": true
        },
        "coordinates": {
            "default_space": "surface",
            "surface": "Points and clip share one logical origin. Never add clip.x/y again.",
            "normalized_1000": "clip.origin + point * clip.size / 1000",
            "supported_spaces": ["surface", "normalized_1000"],
            "normalized_range": "0..=1000 on both axes",
            "device_pixel_ratio": "host supplied on surface and used when mapping logical points to native pixels"
        }
    });
    capabilities.to_string()
}

pub(crate) fn normalize_point(
    point: crate::presentation::Point,
    clip: crate::presentation::Bounds,
) -> Result<crate::presentation::Point, String> {
    if !point.x.is_finite()
        || !point.y.is_finite()
        || !(0.0..=1000.0).contains(&point.x)
        || !(0.0..=1000.0).contains(&point.y)
    {
        return Err("normalized_1000 point must be finite and within 0..=1000".into());
    }
    Ok(crate::presentation::Point {
        x: clip.x + clip.width * (point.x / 1000.0),
        y: clip.y + clip.height * (point.y / 1000.0),
    })
}

fn normalize_marks(
    marks: Vec<Mark>,
    clip: crate::presentation::Bounds,
    space: CoordinateSpace,
) -> Result<Vec<Mark>, String> {
    if space == CoordinateSpace::Surface {
        return Ok(marks);
    }
    marks
        .into_iter()
        .map(|mark| match mark {
            Mark::Polyline { id, points } => Ok(Mark::Polyline {
                id,
                points: points
                    .into_iter()
                    .map(|point| normalize_point(point, clip))
                    .collect::<Result<_, _>>()?,
            }),
            Mark::Brush {
                id,
                points,
                width,
                color,
                opacity,
                cap,
                join,
            } => Ok(Mark::Brush {
                id,
                points: points
                    .into_iter()
                    .map(|point| normalize_point(point, clip))
                    .collect::<Result<_, _>>()?,
                width,
                color,
                opacity,
                cap,
                join,
            }),
            Mark::Text {
                id,
                position,
                text,
                font,
                font_size,
                color,
                max_width,
            } => Ok(Mark::Text {
                id,
                position: normalize_point(position, clip)?,
                text,
                font,
                font_size,
                color,
                max_width,
            }),
            other => Ok(other),
        })
        .collect()
}
