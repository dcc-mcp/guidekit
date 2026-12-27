use crate::key;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const PRESENTATION_VERSION: u32 = 1;
pub const HANDWRITING_FONT_STACK: &str =
    "\"Buddy Ink\", \"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", system-ui, sans-serif";
pub const SYSTEM_FONT_STACK: &str =
    "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelReason {
    Stop,
    Takeover,
    StepChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Bounds {
    fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width >= 0.0
            && self.height >= 0.0
            && self.right().is_finite()
            && self.bottom().is_finite()
    }

    fn right(&self) -> f32 {
        self.x + self.width
    }

    fn bottom(&self) -> f32 {
        self.y + self.height
    }

    fn clip_rect(&self, rect: Bounds) -> Option<Bounds> {
        let left = self.x.max(rect.x);
        let top = self.y.max(rect.y);
        let right = self.right().min(rect.right());
        let bottom = self.bottom().min(rect.bottom());
        if right <= left || bottom <= top {
            None
        } else {
            Some(Bounds {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            })
        }
    }

    fn clip_point(&self, p: Point) -> Point {
        Point {
            x: p.x.clamp(self.x, self.right()),
            y: p.y.clamp(self.y, self.bottom()),
        }
    }

    fn contains_point(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    fn clip_segment(&self, p0: Point, p1: Point) -> Option<(Point, Point)> {
        #[derive(Clone, Copy)]
        enum ClipEdge {
            None,
            Left,
            Right,
            Top,
            Bottom,
        }

        let p0x = f64::from(p0.x);
        let p0y = f64::from(p0.y);
        let dx = f64::from(p1.x) - p0x;
        let dy = f64::from(p1.y) - p0y;
        let left = f64::from(self.x);
        let top = f64::from(self.y);
        let right = f64::from(self.right());
        let bottom = f64::from(self.bottom());
        let mut t0 = 0.0_f64;
        let mut t1 = 1.0_f64;
        let mut e0 = ClipEdge::None;
        let mut e1 = ClipEdge::None;
        let checks = [
            (-dx, p0x - left, ClipEdge::Left),
            (dx, right - p0x, ClipEdge::Right),
            (-dy, p0y - top, ClipEdge::Top),
            (dy, bottom - p0y, ClipEdge::Bottom),
        ];
        for (p, q, edge) in checks {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    if r > t1 {
                        return None;
                    }
                    if r > t0 {
                        t0 = r;
                        e0 = edge;
                    }
                } else {
                    if r < t0 {
                        return None;
                    }
                    if r < t1 {
                        t1 = r;
                        e1 = edge;
                    }
                }
            }
        }
        let endpoint = |t: f64, edge: ClipEdge| {
            let x = match edge {
                ClipEdge::Left => self.x,
                ClipEdge::Right => self.right(),
                _ => (p0x + t * dx) as f32,
            };
            let y = match edge {
                ClipEdge::Top => self.y,
                ClipEdge::Bottom => self.bottom(),
                _ => (p0y + t * dy) as f32,
            };
            self.clip_point(Point { x, y })
        };
        Some((endpoint(t0, e0), endpoint(t1, e1)))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub target_id: String,
    #[serde(default = "default_half")]
    pub nx: f32,
    #[serde(default = "default_half")]
    pub ny: f32,
    #[serde(default)]
    pub offset_x: f32,
    #[serde(default)]
    pub offset_y: f32,
}

fn default_half() -> f32 {
    0.5
}

impl Anchor {
    fn resolve(&self, targets: &HashMap<String, Bounds>) -> Option<(Bounds, Point)> {
        let b = *targets.get(&self.target_id)?;
        let p = Point {
            x: b.x + b.width * self.nx + self.offset_x,
            y: b.y + b.height * self.ny + self.offset_y,
        };
        Some((b, p))
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mark {
    Circle {
        id: String,
        anchor: Anchor,
        #[serde(default)]
        padding: f32,
    },
    Arrow {
        id: String,
        from: Anchor,
        to: Anchor,
    },
    Underline {
        id: String,
        anchor: Anchor,
        #[serde(default)]
        offset_y: f32,
    },
    Note {
        id: String,
        anchor: Anchor,
        #[serde(default)]
        heading: Option<String>,
        body: String,
        #[serde(default)]
        placement: Option<Placement>,
    },
    Freehand {
        id: String,
        anchor: Anchor,
        points: Vec<Point>,
    },
    Gesture {
        id: String,
        from: Anchor,
        to: Anchor,
        duration_ms: u32,
        #[serde(default)]
        progress: f32,
    },
}

impl Mark {
    fn id(&self) -> &str {
        match self {
            Mark::Circle { id, .. }
            | Mark::Arrow { id, .. }
            | Mark::Underline { id, .. }
            | Mark::Note { id, .. }
            | Mark::Freehand { id, .. }
            | Mark::Gesture { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationContract {
    pub version: u32,
    pub guide_id: String,
    pub step_id: String,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub id: String,
    pub clip: Bounds,
    pub scale: f32,
    pub theme: Theme,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    pub contract: PresentationContract,
    pub surface: Surface,
    pub targets: HashMap<String, Bounds>,
    #[serde(default)]
    pub reduced_motion: bool,
    pub generation: u64,
    #[serde(default)]
    pub current_generation: Option<u64>,
    #[serde(default)]
    pub cancel_reason: Option<CancelReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThemeTokens {
    pub theme: Theme,
    pub stroke: &'static str,
    pub accent: &'static str,
    pub note_bg: &'static str,
    pub note_fg: &'static str,
    pub ghost_pointer: &'static str,
    pub heading_font: &'static str,
    pub body_font: &'static str,
}

impl ThemeTokens {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self {
                theme,
                stroke: "#102544",
                accent: "#1559BC",
                note_bg: "#FFFEF8",
                note_fg: "#102544",
                ghost_pointer: "#00658D",
                heading_font: HANDWRITING_FONT_STACK,
                body_font: SYSTEM_FONT_STACK,
            },
            Theme::Dark => Self {
                theme,
                stroke: "#F1F7FC",
                accent: "#57D4F3",
                note_bg: "#142338",
                note_fg: "#F1F7FC",
                ghost_pointer: "#78E2FE",
                heading_font: HANDWRITING_FONT_STACK,
                body_font: SYSTEM_FONT_STACK,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RenderedMark {
    Circle {
        id: String,
        bounds: Bounds,
        stroke_width: f32,
    },
    Arrow {
        id: String,
        from: Point,
        to: Point,
        stroke_width: f32,
    },
    Underline {
        id: String,
        from: Point,
        to: Point,
        stroke_width: f32,
    },
    Note {
        id: String,
        anchor: Point,
        placement: Placement,
        heading: Option<String>,
        heading_font: &'static str,
        body: String,
        body_font: &'static str,
    },
    Freehand {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
    },
    Gesture {
        id: String,
        from: Point,
        to: Point,
        duration_ms: u32,
        animated: bool,
        ghost_pointer: Option<Point>,
        stroke_width: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStatus {
    Rendered,
    Cleared,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderFrame {
    pub version: u32,
    pub status: FrameStatus,
    pub guide_id: String,
    pub step_id: String,
    pub surface_id: String,
    pub clip: Bounds,
    pub scale: f32,
    pub input_passthrough: bool,
    pub generation: u64,
    pub cancel_reason: Option<CancelReason>,
    pub tokens: ThemeTokens,
    pub items: Vec<RenderedMark>,
    pub hidden_anchors: Vec<String>,
}

fn is_finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn rendered_mark_is_finite(mark: &RenderedMark) -> bool {
    match mark {
        RenderedMark::Circle {
            bounds,
            stroke_width,
            ..
        } => bounds.is_valid() && stroke_width.is_finite(),
        RenderedMark::Arrow {
            from,
            to,
            stroke_width,
            ..
        }
        | RenderedMark::Underline {
            from,
            to,
            stroke_width,
            ..
        } => is_finite_point(*from) && is_finite_point(*to) && stroke_width.is_finite(),
        RenderedMark::Note { anchor, .. } => is_finite_point(*anchor),
        RenderedMark::Freehand {
            segments,
            stroke_width,
            ..
        } => stroke_width.is_finite() && segments.iter().flatten().all(|p| is_finite_point(*p)),
        RenderedMark::Gesture {
            from,
            to,
            ghost_pointer,
            stroke_width,
            ..
        } => {
            is_finite_point(*from)
                && is_finite_point(*to)
                && ghost_pointer.is_none_or(is_finite_point)
                && stroke_width.is_finite()
        }
    }
}

fn validate_scale(scale: f32) -> bool {
    (scale - 1.0).abs() < f32::EPSILON
        || (scale - 1.5).abs() < f32::EPSILON
        || (scale - 2.0).abs() < f32::EPSILON
}

fn validate_anchor(a: &Anchor) -> Result<(), String> {
    if !key(&a.target_id)
        || !a.nx.is_finite()
        || !a.ny.is_finite()
        || !a.offset_x.is_finite()
        || !a.offset_y.is_finite()
    {
        return Err(format!("invalid anchor target: {}", a.target_id));
    }
    Ok(())
}

pub fn validate_contract(c: &PresentationContract) -> Result<(), String> {
    if c.version != PRESENTATION_VERSION || !key(&c.guide_id) || !key(&c.step_id) {
        return Err("invalid presentation version, guide_id or step_id".into());
    }
    if c.marks.len() > 128 {
        return Err("too many marks (max 128)".into());
    }
    let mut ids = HashSet::new();
    for mark in &c.marks {
        if !key(mark.id()) || !ids.insert(mark.id()) {
            return Err(format!("invalid or duplicate mark id: {}", mark.id()));
        }
        match mark {
            Mark::Circle {
                anchor, padding, ..
            } => {
                validate_anchor(anchor)?;
                if !padding.is_finite() || *padding < 0.0 {
                    return Err(format!("invalid circle padding: {}", mark.id()));
                }
            }
            Mark::Arrow { from, to, .. } => {
                validate_anchor(from)?;
                validate_anchor(to)?;
            }
            Mark::Underline {
                anchor, offset_y, ..
            } => {
                validate_anchor(anchor)?;
                if !offset_y.is_finite() {
                    return Err(format!("invalid underline offset: {}", mark.id()));
                }
            }
            Mark::Note {
                anchor,
                heading,
                body,
                ..
            } => {
                validate_anchor(anchor)?;
                if body.trim().is_empty() || body.len() > 512 {
                    return Err(format!("invalid note body: {}", mark.id()));
                }
                if let Some(h) = heading {
                    if h.trim().is_empty() || h.len() > 64 {
                        return Err(format!("invalid note heading: {}", mark.id()));
                    }
                }
            }
            Mark::Freehand { anchor, points, .. } => {
                validate_anchor(anchor)?;
                if points.is_empty() || points.len() > 256 {
                    return Err(format!("invalid freehand points: {}", mark.id()));
                }
                if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
                    return Err(format!("non-finite freehand point: {}", mark.id()));
                }
            }
            Mark::Gesture {
                from,
                to,
                duration_ms,
                progress,
                ..
            } => {
                validate_anchor(from)?;
                validate_anchor(to)?;
                if *duration_ms == 0 || !progress.is_finite() || !(0.0..=1.0).contains(progress) {
                    return Err(format!("invalid gesture timing: {}", mark.id()));
                }
            }
        }
    }
    Ok(())
}

pub fn render_frame(req: &RenderRequest) -> Result<RenderFrame, String> {
    let tokens = ThemeTokens::for_theme(req.surface.theme);
    let base_stroke = 2.0 * req.surface.scale;
    let clip = req.surface.clip;

    let empty_frame = |status, generation, cancel_reason| RenderFrame {
        version: PRESENTATION_VERSION,
        status,
        guide_id: req.contract.guide_id.clone(),
        step_id: req.contract.step_id.clone(),
        surface_id: req.surface.id.clone(),
        clip,
        scale: req.surface.scale,
        input_passthrough: true,
        generation,
        cancel_reason,
        tokens: tokens.clone(),
        items: Vec::new(),
        hidden_anchors: Vec::new(),
    };

    if let Some(current) = req.current_generation {
        if req.generation < current {
            return Ok(empty_frame(FrameStatus::Stale, current, None));
        }
    }

    if let Some(reason) = req.cancel_reason {
        return Ok(empty_frame(
            FrameStatus::Cleared,
            req.generation.saturating_add(1),
            Some(reason),
        ));
    }

    if req.generation == u64::MAX {
        return Err("generation exhausted: u64::MAX is reserved for cancellation cleanup".into());
    }

    validate_contract(&req.contract)?;
    if !key(&req.surface.id) || !req.surface.clip.is_valid() || !validate_scale(req.surface.scale) {
        return Err("invalid surface id, clip bounds or scale (expected 1.0, 1.5 or 2.0)".into());
    }
    for (target_id, bounds) in &req.targets {
        if !key(target_id) || !bounds.is_valid() {
            return Err(format!("invalid target bounds: {target_id}"));
        }
    }

    let mut items = Vec::new();
    let mut hidden_anchors = Vec::new();
    let mut push_hidden = |target_id: &str| {
        if !hidden_anchors.iter().any(|existing| existing == target_id) {
            hidden_anchors.push(target_id.to_string());
        }
    };

    for mark in &req.contract.marks {
        match mark {
            Mark::Circle {
                id,
                anchor,
                padding,
            } => {
                if let Some((b, _)) = anchor.resolve(&req.targets) {
                    let expanded = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !expanded.is_valid() {
                        return Err(format!("non-finite circle bounds: {id}"));
                    }
                    if clip.clip_rect(expanded).is_some() {
                        items.push(RenderedMark::Circle {
                            id: id.clone(),
                            bounds: expanded,
                            stroke_width: base_stroke,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Arrow { id, from, to } => {
                match (from.resolve(&req.targets), to.resolve(&req.targets)) {
                    (Some((_, fp)), Some((_, tp))) => {
                        if let Some((cfp, ctp)) = clip.clip_segment(fp, tp) {
                            items.push(RenderedMark::Arrow {
                                id: id.clone(),
                                from: cfp,
                                to: ctp,
                                stroke_width: base_stroke,
                            });
                        }
                    }
                    (f, t) => {
                        if f.is_none() {
                            push_hidden(&from.target_id);
                        }
                        if t.is_none() {
                            push_hidden(&to.target_id);
                        }
                    }
                }
            }
            Mark::Underline {
                id,
                anchor,
                offset_y,
            } => {
                if let Some((b, _)) = anchor.resolve(&req.targets) {
                    let y = b.bottom() + *offset_y;
                    if let Some((cfp, ctp)) =
                        clip.clip_segment(Point { x: b.x, y }, Point { x: b.right(), y })
                    {
                        items.push(RenderedMark::Underline {
                            id: id.clone(),
                            from: cfp,
                            to: ctp,
                            stroke_width: base_stroke,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Note {
                id,
                anchor,
                heading,
                body,
                placement,
            } => {
                if let Some((_b, p)) = anchor.resolve(&req.targets) {
                    if !is_finite_point(p) {
                        return Err(format!("non-finite note anchor: {id}"));
                    }
                    items.push(RenderedMark::Note {
                        id: id.clone(),
                        anchor: clip.clip_point(p),
                        placement: placement.unwrap_or(Placement::Right),
                        heading: heading.clone(),
                        heading_font: HANDWRITING_FONT_STACK,
                        body: body.clone(),
                        body_font: SYSTEM_FONT_STACK,
                    });
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Freehand { id, anchor, points } => {
                if let Some((b, _)) = anchor.resolve(&req.targets) {
                    let abs_points: Vec<Point> = points
                        .iter()
                        .map(|p| Point {
                            x: b.x + p.x,
                            y: b.y + p.y,
                        })
                        .collect();
                    let segments: Vec<Vec<Point>> = if abs_points.len() == 1 {
                        if clip.contains_point(abs_points[0]) {
                            vec![vec![abs_points[0]]]
                        } else {
                            Vec::new()
                        }
                    } else {
                        let mut segs: Vec<Vec<Point>> = Vec::new();
                        let mut current: Vec<Point> = Vec::new();
                        for pair in abs_points.windows(2) {
                            if let Some((a, b)) = clip.clip_segment(pair[0], pair[1]) {
                                if current.last().copied() == Some(a) {
                                    if current.last().copied() != Some(b) {
                                        current.push(b);
                                    }
                                } else {
                                    if !current.is_empty() {
                                        segs.push(std::mem::take(&mut current));
                                    }
                                    current.push(a);
                                    if b != a {
                                        current.push(b);
                                    }
                                }
                            } else if !current.is_empty() {
                                segs.push(std::mem::take(&mut current));
                            }
                        }
                        if !current.is_empty() {
                            segs.push(current);
                        }
                        segs
                    };
                    if !segments.is_empty() {
                        items.push(RenderedMark::Freehand {
                            id: id.clone(),
                            segments,
                            stroke_width: base_stroke,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Gesture {
                id,
                from,
                to,
                duration_ms,
                progress,
            } => match (from.resolve(&req.targets), to.resolve(&req.targets)) {
                (Some((_, fp)), Some((_, tp))) => {
                    let progress = f64::from(*progress);
                    let raw_ghost = Point {
                        x: (f64::from(fp.x) + (f64::from(tp.x) - f64::from(fp.x)) * progress)
                            as f32,
                        y: (f64::from(fp.y) + (f64::from(tp.y) - f64::from(fp.y)) * progress)
                            as f32,
                    };
                    if let Some((cfp, ctp)) = clip.clip_segment(fp, tp) {
                        let (animated, ghost_pointer) = if req.reduced_motion {
                            (false, None)
                        } else {
                            let gp = clip.contains_point(raw_ghost).then_some(raw_ghost);
                            (true, gp)
                        };
                        items.push(RenderedMark::Gesture {
                            id: id.clone(),
                            from: cfp,
                            to: ctp,
                            duration_ms: *duration_ms,
                            animated,
                            ghost_pointer,
                            stroke_width: base_stroke,
                        });
                    }
                }
                (f, t) => {
                    if f.is_none() {
                        push_hidden(&from.target_id);
                    }
                    if t.is_none() {
                        push_hidden(&to.target_id);
                    }
                }
            },
        }
    }

    if !items.iter().all(rendered_mark_is_finite) {
        return Err("rendered frame contains non-finite coordinates".into());
    }

    Ok(RenderFrame {
        version: PRESENTATION_VERSION,
        status: FrameStatus::Rendered,
        guide_id: req.contract.guide_id.clone(),
        step_id: req.contract.step_id.clone(),
        surface_id: req.surface.id.clone(),
        clip,
        scale: req.surface.scale,
        input_passthrough: true,
        generation: req.generation,
        cancel_reason: None,
        tokens,
        items,
        hidden_anchors,
    })
}

/// Render a presentation frame from JSON. Pure and inert: never executes input or speech.
pub fn render_presentation_json(request: &str) -> Result<String, String> {
    let req: RenderRequest = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let frame = render_frame(&req)?;
    serde_json::to_string(&frame).map_err(|e| e.to_string())
}
