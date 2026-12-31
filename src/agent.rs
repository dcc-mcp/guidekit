use crate::catalog::LIMITS;
use crate::presentation::{
    render_decided, CancelReason, FrameAction, GenerationPolicy, Mark, PresentationContract,
    RenderFrame, RenderRequest, Surface,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const AGENT_MARK_PROTOCOL: &str = "guidekit.agent-mark.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CoordinateSpace {
    #[default]
    Surface,
    #[serde(rename = "normalized_1000")]
    Normalized1000,
    /// Pixels of the screenshot the model saw: `clip.origin + p * clip.size / picture.size`.
    #[serde(rename = "picture_px")]
    PicturePx,
}

/// Size of the observation image whose pixels `picture_px` points refer to.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PictureSize {
    pub width: f32,
    pub height: f32,
}

/// Host hint for screen-capture visibility of the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureHint {
    /// Keep marks out of the agent's own observations (for example
    /// `WDA_EXCLUDEFROMCAPTURE`), so the model sees the unannotated UI.
    Exclude,
    /// Let observations include the marks, for self-verification.
    Include,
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
    pub picture: Option<PictureSize>,
    #[serde(default)]
    pub capture: Option<CaptureHint>,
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
    let operation = request.operation;
    let capture = request.capture;
    let frame = render_agent_mark(request)?;
    // Serialize once, straight to text. Going through `serde_json::Value`
    // allocated a map entry per field and point before printing it again.
    serde_json::to_string(&AgentFrame {
        protocol: AGENT_MARK_PROTOCOL,
        operation,
        capture,
        frame: &frame,
    })
    .map_err(|e| e.to_string())
}

/// Typed entry point used by the JSON wrapper and the agent tool adapter.
pub fn render_agent_mark(request: AgentMarkRequest) -> Result<RenderFrame, String> {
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
        normalize_marks(
            request.marks,
            surface.clip,
            request.coordinate_space,
            request.picture,
        )?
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
    render_decided(&render_request, action)
}

#[derive(Serialize)]
pub(crate) struct AgentFrame<'a> {
    pub(crate) protocol: &'static str,
    pub(crate) operation: AgentMarkOperation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) capture: Option<CaptureHint>,
    #[serde(flatten)]
    pub(crate) frame: &'a RenderFrame,
}

pub fn agent_capabilities_json() -> String {
    // The document is static; build it once per process.
    static CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHE.get_or_init(build_capabilities).clone()
}

fn build_capabilities() -> String {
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
            },
            "call": {
                "command":"guidekit call",
                "rust":"guidekit::call_agent_tool_json",
                "protocol":crate::TOOL_CALL_PROTOCOL,
                "counter":"context.generation, same rules as mark",
                "tools":"guidekit tools"
            }
        },
        "stream": {
            "protocol": crate::INK_PROTOCOL,
            "command": "guidekit stream",
            "transport": "ndjson",
            "operations": ["open","begin","append","end","cancel","interrupt","paint","write","panel","reply","resize","clear"],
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
        "marks": crate::catalog::capability_marks(),
        "schemas": {
            "request": {"command": "guidekit schema", "rust": "guidekit::agent_mark_request_schema", "dialect": "https://json-schema.org/draft/2020-12/schema"},
            "tools": {"command": "guidekit tools", "rust": "guidekit::agent_tools_json", "call": "guidekit call", "protocol": crate::TOOL_CALL_PROTOCOL}
        },
        "limits": {
            "max_marks": LIMITS.max_marks,
            "max_points_per_stroke": LIMITS.max_points_per_stroke,
            "max_input_bytes": LIMITS.max_input_bytes,
            "supported_scales": crate::catalog::SUPPORTED_SCALES,
            "all": LIMITS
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
            "picture_px": "clip.origin + point * clip.size / picture.size; requires picture {width, height}",
            "supported_spaces": ["surface", "normalized_1000", "picture_px"],
            "normalized_range": "0..=1000 on both axes",
            "device_pixel_ratio": "host supplied on surface and used when mapping logical points to native pixels"
        },
        "motion": {
            "applies_to": ["pointer", "platter"],
            "kinds": ["spring", "critical", "logarithmic", "linear", "instant"],
            "default": crate::presentation::Motion::DEFAULT,
            "default_settle_ms": crate::presentation::Motion::DEFAULT.settle_ms(),
            "logarithmic_presets_pt_per_s": {"deliberate": 2600, "balanced": 5200, "fast": "instant"},
            "reduced_motion": "instant",
            "clock": "host"
        },
        "typography": {
            "styles": crate::catalog::TEXT_STYLES,
            "metrics_1x": {
                "large_title": [26, 32],
                "title1": [22, 26],
                "title2": [17, 22],
                "title3": [15, 20],
                "headline": [13, 16],
                "body": [13, 16],
                "callout": [12, 15],
                "subheadline": [11, 14],
                "footnote": [10, 13],
                "caption1": [10, 13],
                "caption2": [10, 13]
            }
        },
        "layout_metrics_1x": crate::physics::LayoutMetrics::for_scale(1.0),
        "capture": {
            "field": "capture",
            "values": ["exclude", "include"],
            "default": "host decides",
            "exclude": "keep marks out of the agent's own screen observations"
        }
    });
    capabilities.to_string()
}

pub(crate) fn normalize_point(
    point: crate::presentation::Point,
    clip: crate::presentation::Bounds,
) -> Result<crate::presentation::Point, String> {
    let extent = LIMITS.normalized_extent;
    if !point.x.is_finite()
        || !point.y.is_finite()
        || !(0.0..=extent).contains(&point.x)
        || !(0.0..=extent).contains(&point.y)
    {
        return Err("normalized_1000 point must be finite and within 0..=1000".into());
    }
    Ok(crate::presentation::Point {
        x: clip.x + clip.width * (point.x / extent),
        y: clip.y + clip.height * (point.y / extent),
    })
}

/// Map one screen-scope point from the request space into surface coordinates.
fn map_point(
    point: crate::presentation::Point,
    clip: crate::presentation::Bounds,
    space: CoordinateSpace,
    picture: Option<PictureSize>,
) -> Result<crate::presentation::Point, String> {
    match space {
        CoordinateSpace::Surface => Ok(point),
        CoordinateSpace::Normalized1000 => normalize_point(point, clip),
        CoordinateSpace::PicturePx => {
            let picture = picture.ok_or("picture_px requires picture {width, height}")?;
            if !point.x.is_finite()
                || !point.y.is_finite()
                || !(0.0..=picture.width).contains(&point.x)
                || !(0.0..=picture.height).contains(&point.y)
            {
                return Err("picture_px point must be finite and inside the picture".into());
            }
            Ok(crate::presentation::Point {
                x: clip.x + clip.width * (point.x / picture.width),
                y: clip.y + clip.height * (point.y / picture.height),
            })
        }
    }
}

/// Map one screen-scope rectangle from the request space into surface coordinates.
fn map_bounds(
    bounds: crate::presentation::Bounds,
    clip: crate::presentation::Bounds,
    space: CoordinateSpace,
    picture: Option<PictureSize>,
) -> Result<crate::presentation::Bounds, String> {
    if !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width < 0.0
        || bounds.height < 0.0
    {
        return Err("bounds width and height must be finite and non-negative".into());
    }
    let tl = map_point(
        crate::presentation::Point {
            x: bounds.x,
            y: bounds.y,
        },
        clip,
        space,
        picture,
    )?;
    let br = map_point(
        crate::presentation::Point {
            x: bounds.x + bounds.width,
            y: bounds.y + bounds.height,
        },
        clip,
        space,
        picture,
    )?;
    Ok(crate::presentation::Bounds {
        x: tl.x,
        y: tl.y,
        width: (br.x - tl.x).max(0.0),
        height: (br.y - tl.y).max(0.0),
    })
}

pub(crate) fn normalize_marks(
    marks: Vec<Mark>,
    clip: crate::presentation::Bounds,
    space: CoordinateSpace,
    picture: Option<PictureSize>,
) -> Result<Vec<Mark>, String> {
    if let Some(p) = picture {
        if !(p.width.is_finite() && p.height.is_finite() && p.width >= 1.0 && p.height >= 1.0) {
            return Err("picture width and height must be finite and at least 1".into());
        }
    }
    if space == CoordinateSpace::Surface {
        return Ok(marks);
    }
    let map = |p| map_point(p, clip, space, picture);
    let map_all = |points: Vec<crate::presentation::Point>| -> Result<Vec<_>, String> {
        points.into_iter().map(map).collect()
    };
    marks
        .into_iter()
        .map(|mark| {
            Ok(match mark {
                Mark::Polyline { id, points, style } => Mark::Polyline {
                    id,
                    points: map_all(points)?,
                    style,
                },
                Mark::Brush {
                    id,
                    points,
                    width,
                    color,
                    opacity,
                    cap,
                    join,
                    width_model,
                    nib,
                    seed,
                    speed,
                } => Mark::Brush {
                    id,
                    points: map_all(points)?,
                    width,
                    color,
                    opacity,
                    cap,
                    join,
                    width_model,
                    nib,
                    seed,
                    speed,
                },
                Mark::Text {
                    id,
                    position,
                    text,
                    font,
                    font_size,
                    text_style,
                    emphasized,
                    color,
                    max_width,
                    align,
                } => Mark::Text {
                    id,
                    position: map(position)?,
                    text,
                    font,
                    font_size,
                    text_style,
                    emphasized,
                    color,
                    max_width,
                    align,
                },
                Mark::Pointer {
                    id,
                    anchor,
                    position,
                    state,
                    button,
                    angle,
                    label,
                    motion,
                    treatment,
                    speed_preset,
                    trail,
                    smear,
                    sprite_path,
                    sprite_hotspot,
                    sprite_size,
                    badge_path,
                    accent,
                } => Mark::Pointer {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    state,
                    button,
                    angle,
                    label,
                    motion,
                    treatment,
                    speed_preset,
                    trail,
                    smear,
                    sprite_path,
                    sprite_hotspot,
                    sprite_size,
                    badge_path,
                    accent,
                },
                Mark::Ripple {
                    id,
                    anchor,
                    position,
                    radius,
                    duration_ms,
                    color,
                } => Mark::Ripple {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    radius,
                    duration_ms,
                    color,
                },
                Mark::Rect {
                    id,
                    anchor,
                    bounds,
                    padding,
                    radius,
                    fill,
                    stroke,
                    stroke_width,
                    opacity,
                    style,
                } => Mark::Rect {
                    id,
                    anchor,
                    bounds: bounds
                        .map(|b| map_bounds(b, clip, space, picture))
                        .transpose()?,
                    padding,
                    radius,
                    fill,
                    stroke,
                    stroke_width,
                    opacity,
                    style,
                },
                Mark::Line {
                    id,
                    from,
                    to,
                    width,
                    color,
                    opacity,
                    cap,
                    dashed,
                    style,
                } => Mark::Line {
                    id,
                    from: map(from)?,
                    to: map(to)?,
                    width,
                    color,
                    opacity,
                    cap,
                    dashed,
                    style,
                },
                Mark::Arc {
                    id,
                    anchor,
                    position,
                    radius,
                    start_degrees,
                    end_degrees,
                    width,
                    color,
                    opacity,
                    cap,
                    style,
                } => Mark::Arc {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    radius,
                    start_degrees,
                    end_degrees,
                    width,
                    color,
                    opacity,
                    cap,
                    style,
                },
                Mark::Platter {
                    id,
                    anchor,
                    position,
                    width,
                    height,
                    heading,
                    body,
                    text_style,
                    emphasized,
                    tint,
                    radius,
                    placement,
                    dismissible,
                    motion,
                } => Mark::Platter {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    width,
                    height,
                    heading,
                    body,
                    text_style,
                    emphasized,
                    tint,
                    radius,
                    placement,
                    dismissible,
                    motion,
                },
                Mark::Marquee {
                    id,
                    anchor,
                    bounds,
                    points,
                    padding,
                    radius,
                    marching_ants,
                    handles,
                    dim_outside,
                    drag_sweep,
                    size_badge,
                    label,
                    color,
                    action,
                } => Mark::Marquee {
                    id,
                    anchor,
                    bounds: bounds
                        .map(|b| map_bounds(b, clip, space, picture))
                        .transpose()?,
                    points: points.map(map_all).transpose()?,
                    padding,
                    radius,
                    marching_ants,
                    handles,
                    dim_outside,
                    drag_sweep,
                    size_badge,
                    label,
                    color,
                    action,
                },
                Mark::Whiteboard {
                    id,
                    anchor,
                    bounds,
                    padding,
                    title,
                    paper,
                    background,
                    border,
                    radius,
                    pull_out,
                    dim_outside,
                    dismissible,
                } => Mark::Whiteboard {
                    id,
                    anchor,
                    bounds: bounds
                        .map(|b| map_bounds(b, clip, space, picture))
                        .transpose()?,
                    padding,
                    title,
                    paper,
                    background,
                    border,
                    radius,
                    pull_out,
                    dim_outside,
                    dismissible,
                },
                Mark::Reply {
                    id,
                    anchor,
                    position,
                    width,
                    title,
                    lines,
                    interval_ms,
                    instant,
                    tint,
                    radius,
                    placement,
                    motion,
                } => Mark::Reply {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    width,
                    title,
                    lines,
                    interval_ms,
                    instant,
                    tint,
                    radius,
                    placement,
                    motion,
                },
                Mark::Callout {
                    id,
                    anchor,
                    position,
                    step,
                    label,
                    placement,
                    color,
                    style,
                } => Mark::Callout {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    step,
                    label,
                    placement,
                    color,
                    style,
                },
                Mark::Box3d {
                    id,
                    anchor,
                    bounds,
                    padding,
                    depth,
                    yaw_deg,
                    pitch_deg,
                    color,
                    fill_opacity,
                    show_axes,
                    label,
                    style,
                } => Mark::Box3d {
                    id,
                    anchor,
                    bounds: bounds
                        .map(|b| map_bounds(b, clip, space, picture))
                        .transpose()?,
                    padding,
                    depth,
                    yaw_deg,
                    pitch_deg,
                    color,
                    fill_opacity,
                    show_axes,
                    label,
                    style,
                },
                Mark::StatusPill {
                    id,
                    anchor,
                    position,
                    variant,
                    title,
                    detail,
                    countdown_ms,
                    color,
                    dismissible,
                } => Mark::StatusPill {
                    id,
                    anchor,
                    position: position.map(map).transpose()?,
                    variant,
                    title,
                    detail,
                    countdown_ms,
                    color,
                    dismissible,
                },
                other @ (Mark::Circle { .. }
                | Mark::Arrow { .. }
                | Mark::Underline { .. }
                | Mark::Note { .. }
                | Mark::Freehand { .. }
                | Mark::Gesture { .. }
                | Mark::Spotlight { .. }) => other,
            })
        })
        .collect()
}
