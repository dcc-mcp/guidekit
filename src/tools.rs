//! Agent-facing tool surface.
//!
//! A model should only author intent: which marks to draw and why. The host
//! owns everything it can observe or must keep consistent: the overlay
//! surface, the session generation, and observed target bounds. This module
//! publishes MCP-compatible tool definitions for the intent half, merges a
//! model's tool call with host context into a `guidekit.agent-mark.v1`
//! request, and returns the frame plus a per-mark report the model can read
//! back to verify what the user actually sees.
use crate::agent::{
    normalize_marks, render_agent_mark, AgentFrame, AgentMarkOperation, AgentMarkRequest,
    CaptureHint, PictureSize,
};
use crate::catalog::{self, KEY_PATTERN, LIMITS};
use crate::physics::LayoutMetrics;
use crate::presentation::{Anchor, Bounds, CancelReason, Mark, RenderFrame, Surface};
use crate::{key, CoordinateSpace, AGENT_MARK_PROTOCOL};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const TOOL_CALL_PROTOCOL: &str = "guidekit.tool-call.v1";
pub const SHOW_TOOL: &str = "guidekit_mark_show";
pub const PATCH_TOOL: &str = "guidekit_mark_patch";
pub const CLEAR_TOOL: &str = "guidekit_mark_clear";

/// Fields an adapter must supply from its own state, never from the model.
const HOST_FIELDS: [&str; 10] = [
    "guide_id",
    "step_id",
    "surface",
    "generation",
    "current_generation",
    "current_marks",
    "targets",
    "picture",
    "capture",
    "supported_kinds",
];

/// MCP `tools/list`-compatible definitions derived from the mark catalog.
pub fn agent_tools_json() -> String {
    static CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHE.get_or_init(build_tools).clone()
}

fn build_tools() -> String {
    let annotations = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });
    let kinds: Vec<String> = catalog::MARKS
        .iter()
        .map(|m| format!("{} ({})", m.kind, m.use_when.trim_end_matches('.')))
        .collect();
    json!({
        "protocol": TOOL_CALL_PROTOCOL,
        "call": "guidekit call",
        "host_fields": HOST_FIELDS,
        "tools": [
            {
                "name": SHOW_TOOL,
                "title": "Annotate the screen",
                "description": format!(
                    "Draw an inert, click-through annotation frame over the user's screen. Each call replaces every mark from the previous call, so include all marks that should stay visible. Nothing is clicked or typed. Prefer target-scoped marks with target ids from the latest observation; they follow controls and hide when a control disappears. Kinds: {}.",
                    kinds.join("; ")
                ),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "marks": catalog::marks_schema(),
                        "coordinate_space": catalog::coordinate_space_schema(),
                        "targets": catalog::targets_schema(),
                        "frame_id": {"type": "string", "description": "Id of the observation these marks were placed on. A stale id is refused so marks never land on moved UI."}
                    },
                    "required": ["marks"],
                    "additionalProperties": false
                },
                "annotations": annotations,
                "x-guidekit": {"maps_to": "guidekit mark", "operation": "show", "host_fields": HOST_FIELDS}
            },
            {
                "name": PATCH_TOOL,
                "title": "Update or remove annotations by id",
                "description": "Incrementally upsert marks by stable id and/or remove specific mark ids from the host's active scene without resending unchanged marks (Skydive DrawingScene semantics).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "upsert": catalog::marks_schema(),
                        "remove": {
                            "type": "array",
                            "maxItems": LIMITS.max_marks,
                            "items": {"type": "string", "pattern": KEY_PATTERN},
                            "description": "Stable mark ids to remove from the active frame."
                        },
                        "coordinate_space": catalog::coordinate_space_schema(),
                        "targets": catalog::targets_schema(),
                        "frame_id": {"type": "string", "description": "Id of the observation these marks were placed on."}
                    },
                    "additionalProperties": false
                },
                "annotations": annotations,
                "x-guidekit": {"maps_to": "guidekit mark", "operation": "show", "host_fields": HOST_FIELDS}
            },
            {
                "name": CLEAR_TOOL,
                "title": "Clear screen annotations",
                "description": "Remove every annotation from the user's screen. Call this before acting on the user's behalf, when the user takes over, or when the current step changes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "reason": {
                            "enum": ["stop", "takeover", "step_change"],
                            "description": "stop: task finished or cancelled. takeover: the agent or the user is about to act. step_change: moving to another step."
                        }
                    },
                    "required": ["reason"],
                    "additionalProperties": false
                },
                "annotations": annotations,
                "x-guidekit": {"maps_to": "guidekit mark", "operation": "clear", "host_fields": HOST_FIELDS}
            }
        ]
    })
    .to_string()
}

/// Host-owned state merged into every tool call.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostContext {
    pub guide_id: String,
    pub step_id: String,
    pub surface: Surface,
    pub generation: u64,
    #[serde(default)]
    pub current_generation: Option<u64>,
    /// Observed bounds. They override same-id estimates from the model.
    #[serde(default)]
    pub targets: HashMap<String, Bounds>,
    #[serde(default)]
    pub reduced_motion: bool,
    /// Pixel size of the screenshot the model saw; enables `picture_px`.
    #[serde(default)]
    pub picture: Option<PictureSize>,
    /// Capture-visibility hint forwarded to the frame.
    #[serde(default)]
    pub capture: Option<CaptureHint>,
    /// Id of the latest observation. Calls authored against another one are refused.
    #[serde(default)]
    pub frame_id: Option<String>,
    /// Mark kinds this host can draw. Omit to allow the whole catalog.
    #[serde(default)]
    pub supported_kinds: Option<Vec<String>>,
    /// Active marks currently displayed by the host (in surface coordinates),
    /// used as the base scene for `guidekit_mark_patch`.
    #[serde(default)]
    pub current_marks: Vec<Mark>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    protocol: String,
    tool: String,
    #[serde(default)]
    arguments: Value,
    context: HostContext,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowArgs {
    marks: Vec<Mark>,
    #[serde(default)]
    coordinate_space: CoordinateSpace,
    #[serde(default)]
    targets: HashMap<String, Bounds>,
    #[serde(default)]
    frame_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchArgs {
    #[serde(default)]
    upsert: Vec<Mark>,
    #[serde(default)]
    remove: Vec<String>,
    #[serde(default)]
    coordinate_space: CoordinateSpace,
    #[serde(default)]
    targets: HashMap<String, Bounds>,
    #[serde(default)]
    frame_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClearArgs {
    reason: CancelReason,
}

/// What happened to one requested mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkOutcome {
    /// At least part of the mark is inside the clip.
    Visible,
    /// Every referenced target exists but the geometry lies outside the clip.
    ClippedOut,
    /// A referenced target is missing from the observation.
    Hidden,
}

#[derive(Debug, Serialize)]
pub struct MarkReport {
    pub id: String,
    pub kind: &'static str,
    pub outcome: MarkOutcome,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing_targets: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CallReport {
    pub requested: usize,
    pub visible: usize,
    pub marks: Vec<MarkReport>,
    /// Model-supplied target ids replaced by host observations.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overridden_targets: Vec<String>,
    /// One plain sentence a model can quote or act on.
    pub summary: String,
    /// Observation the marks were authored against, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    /// Layout metrics for the surface scale (`DrawingLayoutMetrics`).
    pub layout_metrics: LayoutMetrics,
}

#[derive(Serialize)]
struct CallResult<'a> {
    protocol: &'static str,
    tool: &'a str,
    is_error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    frame: Option<AgentFrame<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<CallReport>,
}

fn kind_of(mark: &Mark) -> &'static str {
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

fn anchors_of(mark: &Mark) -> Vec<&Anchor> {
    match mark {
        Mark::Circle { anchor, .. }
        | Mark::Underline { anchor, .. }
        | Mark::Note { anchor, .. }
        | Mark::Freehand { anchor, .. }
        | Mark::Spotlight { anchor, .. } => vec![anchor],
        Mark::Arrow { from, to, .. } | Mark::Gesture { from, to, .. } => vec![from, to],
        Mark::Pointer { anchor, .. }
        | Mark::Ripple { anchor, .. }
        | Mark::Rect { anchor, .. }
        | Mark::Arc { anchor, .. }
        | Mark::Platter { anchor, .. }
        | Mark::Marquee { anchor, .. }
        | Mark::Whiteboard { anchor, .. }
        | Mark::Reply { anchor, .. }
        | Mark::Callout { anchor, .. }
        | Mark::Box3d { anchor, .. }
        | Mark::StatusPill { anchor, .. } => anchor.iter().collect(),
        Mark::Polyline { .. } | Mark::Brush { .. } | Mark::Text { .. } | Mark::Line { .. } => {
            Vec::new()
        }
    }
}

fn report(
    marks: &[Mark],
    targets: &HashMap<String, Bounds>,
    frame: &RenderFrame,
    overridden: Vec<String>,
) -> CallReport {
    let visible_ids: HashSet<&str> = frame.items.iter().map(|i| i.id()).collect();
    let reports: Vec<MarkReport> = marks
        .iter()
        .map(|mark| {
            let mut missing: Vec<String> = Vec::new();
            for anchor in anchors_of(mark) {
                if !targets.contains_key(&anchor.target_id) && !missing.contains(&anchor.target_id)
                {
                    missing.push(anchor.target_id.clone());
                }
            }
            let id = mark.id();
            let outcome = if !missing.is_empty() {
                MarkOutcome::Hidden
            } else if visible_ids.contains(id) {
                MarkOutcome::Visible
            } else {
                MarkOutcome::ClippedOut
            };
            MarkReport {
                id: id.to_string(),
                kind: kind_of(mark),
                outcome,
                missing_targets: missing,
            }
        })
        .collect();
    let visible = reports
        .iter()
        .filter(|r| r.outcome == MarkOutcome::Visible)
        .count();
    let mut summary = format!("{visible} of {} marks visible.", reports.len());
    for r in reports.iter().filter(|r| r.outcome != MarkOutcome::Visible) {
        match r.outcome {
            MarkOutcome::Hidden => summary.push_str(&format!(
                " {} {} hidden: missing target {}.",
                r.kind,
                r.id,
                r.missing_targets.join(", ")
            )),
            MarkOutcome::ClippedOut => summary.push_str(&format!(
                " {} {} is outside the visible surface.",
                r.kind, r.id
            )),
            MarkOutcome::Visible => {}
        }
    }
    CallReport {
        requested: reports.len(),
        visible,
        marks: reports,
        overridden_targets: overridden,
        summary,
        frame_id: None,
        layout_metrics: LayoutMetrics::for_scale(frame.scale),
    }
}

fn error_result(tool: &str, message: String) -> Result<String, String> {
    serde_json::to_string(&CallResult {
        protocol: TOOL_CALL_PROTOCOL,
        tool,
        is_error: true,
        error: Some(message),
        frame: None,
        report: None,
    })
    .map_err(|e| e.to_string())
}

/// Execute one agent tool call against host context. Pure and inert.
///
/// Envelope problems (wrong protocol, unknown tool, malformed host context)
/// are host bugs and return `Err`. Problems in the model's `arguments` return
/// `Ok` with `is_error: true` and a message the model can correct.
pub fn call_agent_tool_json(input: &str) -> Result<String, String> {
    if input.len() > LIMITS.max_input_bytes {
        return Err("tool call exceeds 1 MiB".into());
    }
    let call: ToolCall = serde_json::from_str(input).map_err(|e| e.to_string())?;
    if call.protocol != TOOL_CALL_PROTOCOL {
        return Err(format!("unsupported tool call protocol: {}", call.protocol));
    }
    let ctx = call.context;
    if let Some(id) = ctx.targets.keys().find(|id| !key(id)) {
        return Err(format!("invalid host target id: {id}"));
    }
    let base = |operation, marks, coordinate_space, targets, reason| AgentMarkRequest {
        protocol: AGENT_MARK_PROTOCOL.into(),
        operation,
        guide_id: ctx.guide_id.clone(),
        step_id: ctx.step_id.clone(),
        surface: ctx.surface.clone(),
        coordinate_space,
        picture: ctx.picture,
        capture: ctx.capture,
        targets,
        marks,
        reduced_motion: ctx.reduced_motion,
        generation: ctx.generation,
        current_generation: ctx.current_generation,
        reason,
    };
    match call.tool.as_str() {
        SHOW_TOOL => {
            let args: ShowArgs = match serde_json::from_value(call.arguments) {
                Ok(args) => args,
                Err(e) => return error_result(SHOW_TOOL, format!("invalid arguments: {e}")),
            };
            // Freshness gate: marks placed on an old picture land on the wrong UI.
            if let (Some(seen), Some(latest)) = (&args.frame_id, &ctx.frame_id) {
                if seen != latest {
                    return error_result(
                        SHOW_TOOL,
                        format!("stale observation: marks target frame {seen} but the latest frame is {latest}; observe again and retry"),
                    );
                }
            }
            if let Some(kinds) = &ctx.supported_kinds {
                if let Some(mark) = args
                    .marks
                    .iter()
                    .find(|m| !kinds.iter().any(|k| k == kind_of(m)))
                {
                    return error_result(
                        SHOW_TOOL,
                        format!(
                            "this host cannot draw {} marks ({}); supported kinds: {}",
                            kind_of(mark),
                            mark.id(),
                            kinds.join(", ")
                        ),
                    );
                }
            }
            let mut targets = args.targets;
            let mut overridden: Vec<String> = ctx
                .targets
                .keys()
                .filter(|id| targets.contains_key(*id))
                .cloned()
                .collect();
            overridden.sort();
            targets.extend(ctx.targets.iter().map(|(k, v)| (k.clone(), *v)));
            let marks_for_report = args.marks.clone();
            let request = base(
                AgentMarkOperation::Show,
                args.marks,
                args.coordinate_space,
                targets.clone(),
                None,
            );
            let frame = match render_agent_mark(request) {
                Ok(frame) => frame,
                Err(e) => return error_result(SHOW_TOOL, e),
            };
            let report = (frame.status == crate::presentation::FrameStatus::Rendered).then(|| {
                let mut r = report(&marks_for_report, &targets, &frame, overridden);
                r.frame_id = ctx.frame_id.clone();
                r
            });
            serde_json::to_string(&CallResult {
                protocol: TOOL_CALL_PROTOCOL,
                tool: SHOW_TOOL,
                is_error: false,
                error: None,
                frame: Some(AgentFrame {
                    protocol: AGENT_MARK_PROTOCOL,
                    operation: AgentMarkOperation::Show,
                    capture: ctx.capture,
                    frame: &frame,
                }),
                report,
            })
            .map_err(|e| e.to_string())
        }
        PATCH_TOOL => {
            let args: PatchArgs = match serde_json::from_value(call.arguments) {
                Ok(args) => args,
                Err(e) => return error_result(PATCH_TOOL, format!("invalid arguments: {e}")),
            };
            if let (Some(seen), Some(latest)) = (&args.frame_id, &ctx.frame_id) {
                if seen != latest {
                    return error_result(
                        PATCH_TOOL,
                        format!("stale observation: marks target frame {seen} but the latest frame is {latest}; observe again and retry"),
                    );
                }
            }
            if args.remove.len() > LIMITS.max_marks || args.remove.iter().any(|id| !key(id)) {
                return error_result(PATCH_TOOL, "invalid remove mark ids".into());
            }
            let normalized_upserts = match normalize_marks(
                args.upsert,
                ctx.surface.clip,
                args.coordinate_space,
                ctx.picture,
            ) {
                Ok(m) => m,
                Err(e) => return error_result(PATCH_TOOL, e),
            };
            let remove_set: HashSet<&str> = args.remove.iter().map(String::as_str).collect();
            let mut merged: Vec<Mark> = ctx
                .current_marks
                .into_iter()
                .filter(|m| !remove_set.contains(m.id()))
                .collect();
            for mark in normalized_upserts {
                if let Some(slot) = merged
                    .iter_mut()
                    .find(|existing| existing.id() == mark.id())
                {
                    *slot = mark;
                } else {
                    merged.push(mark);
                }
            }
            if let Some(kinds) = &ctx.supported_kinds {
                if let Some(mark) = merged
                    .iter()
                    .find(|m| !kinds.iter().any(|k| k == kind_of(m)))
                {
                    return error_result(
                        PATCH_TOOL,
                        format!(
                            "this host cannot draw {} marks ({}); supported kinds: {}",
                            kind_of(mark),
                            mark.id(),
                            kinds.join(", ")
                        ),
                    );
                }
            }
            let mut targets = args.targets;
            let mut overridden: Vec<String> = ctx
                .targets
                .keys()
                .filter(|id| targets.contains_key(*id))
                .cloned()
                .collect();
            overridden.sort();
            targets.extend(ctx.targets.iter().map(|(k, v)| (k.clone(), *v)));
            let marks_for_report = merged.clone();
            let request = base(
                AgentMarkOperation::Show,
                merged,
                CoordinateSpace::Surface,
                targets.clone(),
                None,
            );
            let frame = match render_agent_mark(request) {
                Ok(frame) => frame,
                Err(e) => return error_result(PATCH_TOOL, e),
            };
            let report = (frame.status == crate::presentation::FrameStatus::Rendered).then(|| {
                let mut r = report(&marks_for_report, &targets, &frame, overridden);
                r.frame_id = ctx.frame_id.clone();
                r
            });
            serde_json::to_string(&CallResult {
                protocol: TOOL_CALL_PROTOCOL,
                tool: PATCH_TOOL,
                is_error: false,
                error: None,
                frame: Some(AgentFrame {
                    protocol: AGENT_MARK_PROTOCOL,
                    operation: AgentMarkOperation::Show,
                    capture: ctx.capture,
                    frame: &frame,
                }),
                report,
            })
            .map_err(|e| e.to_string())
        }
        CLEAR_TOOL => {
            let args: ClearArgs = match serde_json::from_value(call.arguments) {
                Ok(args) => args,
                Err(e) => return error_result(CLEAR_TOOL, format!("invalid arguments: {e}")),
            };
            let request = base(
                AgentMarkOperation::Clear,
                Vec::new(),
                CoordinateSpace::Surface,
                ctx.targets.clone(),
                Some(args.reason),
            );
            let frame = render_agent_mark(request)?;
            serde_json::to_string(&CallResult {
                protocol: TOOL_CALL_PROTOCOL,
                tool: CLEAR_TOOL,
                is_error: false,
                error: None,
                frame: Some(AgentFrame {
                    protocol: AGENT_MARK_PROTOCOL,
                    operation: AgentMarkOperation::Clear,
                    capture: ctx.capture,
                    frame: &frame,
                }),
                report: None,
            })
            .map_err(|e| e.to_string())
        }
        other => Err(format!(
            "unknown tool: {other} (expected {SHOW_TOOL}, {PATCH_TOOL} or {CLEAR_TOOL})"
        )),
    }
}
