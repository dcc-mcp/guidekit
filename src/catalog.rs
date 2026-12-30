//! Single source of truth for what an agent may draw.
//!
//! The mark catalog describes every `Mark` kind once: its fields, ranges,
//! defaults and intent. Capabilities, JSON Schemas, MCP-style tool manifests
//! and the validator limits are all derived from it, so a host that registers
//! GuideKit with a model (DCC Skydive, a Sky-style desktop companion, a CUA
//! adapter) never has to hand-copy a schema that can drift from the parser.
use serde::Serialize;
use serde_json::{json, Map, Value};

/// Hard request limits shared by the validator and every published schema.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Limits {
    pub max_marks: usize,
    pub max_points_per_stroke: usize,
    pub max_input_bytes: usize,
    pub max_key_bytes: usize,
    pub max_note_heading_bytes: usize,
    pub max_note_body_bytes: usize,
    pub max_text_bytes: usize,
    pub max_stroke_width: f32,
    pub min_font_size: f32,
    pub max_font_size: f32,
    pub min_text_width: f32,
    pub max_text_width: f32,
    pub min_device_pixel_ratio: f32,
    pub max_device_pixel_ratio: f32,
    pub normalized_extent: f32,
    pub max_obstacles: usize,
}

pub const LIMITS: Limits = Limits {
    max_marks: 128,
    max_points_per_stroke: 256,
    max_input_bytes: 1_048_576,
    max_key_bytes: 128,
    max_note_heading_bytes: 64,
    max_note_body_bytes: 512,
    max_text_bytes: 4096,
    max_stroke_width: 256.0,
    min_font_size: 1.0,
    max_font_size: 256.0,
    min_text_width: 1.0,
    max_text_width: 4096.0,
    min_device_pixel_ratio: 0.25,
    max_device_pixel_ratio: 8.0,
    normalized_extent: 1000.0,
    max_obstacles: 64,
};

pub const SUPPORTED_SCALES: [f32; 3] = [1.0, 1.5, 2.0];
/// GuideKit semantic tokens plus 24 Light/Dark desktop palette tokens.
pub const COLOR_TOKENS: [&str; 29] = [
    "stroke",
    "accent",
    "note_bg",
    "note_fg",
    "ghost_pointer",
    "red",
    "orange",
    "yellow",
    "green",
    "cyan",
    "blue",
    "purple",
    "pink",
    "white",
    "black",
    "gray",
    "primary",
    "secondary",
    "tertiary",
    "quaternary",
    "primary_fill",
    "secondary_fill",
    "tertiary_fill",
    "quaternary_fill",
    "link",
    "separator",
    "placeholder",
    "window_background",
    "clear",
];
pub const TEXT_STYLES: [&str; 11] = [
    "large_title",
    "title1",
    "title2",
    "title3",
    "headline",
    "body",
    "callout",
    "subheadline",
    "footnote",
    "caption1",
    "caption2",
];
pub const KEY_PATTERN: &str = "^[A-Za-z0-9._-]{1,128}$";
pub const HEX_COLOR_PATTERN: &str = "^#([0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$";

/// Where a mark's geometry comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Resolved from host-observed target bounds. Hidden when the target is gone.
    Target,
    /// Free screen geometry in the request coordinate space.
    Screen,
    /// Either a target anchor or a free screen position, exactly one.
    TargetOrScreen,
}

/// Value domain of one request field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldType {
    /// Stable identifier: ASCII letters, digits, `.`, `_` and `-`.
    Key,
    /// Reference to a host target plus a fractional point inside it.
    Anchor,
    /// Rectangle in the request coordinate space.
    Bounds,
    /// One point in the request coordinate space.
    Point {
        normalizable: bool,
    },
    /// 1..=max points.
    Points {
        normalizable: bool,
    },
    /// Finite number. `exclusive_min` rejects the bound itself.
    Number {
        min: Option<f32>,
        max: Option<f32>,
        exclusive_min: bool,
    },
    /// Unsigned integer with an inclusive minimum.
    Integer {
        min: u64,
    },
    Boolean,
    /// Non-blank UTF-8 text measured in bytes.
    Text {
        max_bytes: usize,
    },
    /// 1..=max_items non-blank UTF-8 lines measured in bytes.
    Lines {
        max_items: usize,
        max_bytes: usize,
    },
    /// Theme token or `#RRGGBB` / `#RRGGBBAA`.
    Color,
    Enum(&'static [&'static str]),
    /// Host-animated transition curve; see `Motion`.
    Motion,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSpec {
    pub name: &'static str,
    pub ty: FieldType,
    pub required: bool,
    /// JSON literal of the serde default, when the field is optional.
    pub default: Option<&'static str>,
    pub description: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkSpec {
    pub kind: &'static str,
    pub scope: Scope,
    /// One-line description shown to models and humans.
    pub summary: &'static str,
    /// Selection hint: when an agent should pick this kind over the others.
    pub use_when: &'static str,
    pub fields: &'static [FieldSpec],
    /// Exactly one of these fields must be present.
    pub exactly_one_of: &'static [&'static str],
    /// A minimal valid example in surface coordinates.
    pub example: &'static str,
}

impl MarkSpec {
    pub fn field(&self, name: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|f| f.name == name)
    }
}

const fn req(name: &'static str, ty: FieldType, description: &'static str) -> FieldSpec {
    FieldSpec {
        name,
        ty,
        required: true,
        default: None,
        description,
    }
}

const fn opt(
    name: &'static str,
    ty: FieldType,
    default: Option<&'static str>,
    description: &'static str,
) -> FieldSpec {
    FieldSpec {
        name,
        ty,
        required: false,
        default,
        description,
    }
}

const ID: FieldSpec = req(
    "id",
    FieldType::Key,
    "Stable mark id, unique within the frame. Reuse it across frames to update the same mark.",
);
const ANY: FieldType = FieldType::Number {
    min: None,
    max: None,
    exclusive_min: false,
};
const POINTS: FieldType = FieldType::Points { normalizable: true };
const PLACEMENTS: &[&str] = &["top", "bottom", "left", "right"];
const CAPS: &[&str] = &["butt", "round", "square"];
const JOINS: &[&str] = &["bevel", "miter", "round"];
const FONTS: &[&str] = &["handwriting", "system"];
const TEXT_ALIGNS: &[&str] = &["left", "center", "right"];
const NOTE_APPEARANCES: &[&str] = &["card", "margin"];
const STATUS_VARIANTS: &[&str] = &["working", "pause_confirm", "notice"];
const POINTER_STATES: &[&str] = &["hover", "press", "drag"];
const BUTTONS: &[&str] = &["left", "right", "middle"];
const POINTER_TREATMENTS: &[&str] = &[
    "system",
    "black",
    "cua",
    "click_effects",
    "skydive",
    "ghost",
];
const SPEED_PRESETS: &[&str] = &["deliberate", "balanced", "fast"];
const WIDTH_MODELS: &[&str] = &["fixed", "physical_nib"];
const BRUSH_NIBS: &[&str] = &[
    "felt_pen",
    "chisel_highlighter",
    "marker",
    "eraser",
    "vector",
];
const MARQUEE_ACTIONS: &[&str] = &["select", "copy", "cut", "paste", "move", "resize"];
const WHITEBOARD_PAPERS: &[&str] = &["dot_grid", "grid", "lined", "plain"];
const INK_STYLES: &[&str] = &["clean", "hand"];
/// Shared `style` field for marks that can be drawn as hand-drawn pressure ink.
const STYLE: FieldSpec = opt(
    "style",
    FieldType::Enum(INK_STYLES),
    None,
    "clean draws exact vectors; hand draws it as pressure-sensitive hand-drawn pen strokes (rendered as `ink`). Defaults to surface.ink_style.",
);
const LOCATION: &[&str] = &["anchor", "position"];
const RECT_LOCATION: &[&str] = &["anchor", "bounds"];
const MARQUEE_LOCATION: &[&str] = &["anchor", "bounds", "points"];

/// Every mark kind accepted by `guidekit.agent-mark.v1` and the legacy renderer.
pub const MARKS: &[MarkSpec] = &[
    MarkSpec {
        kind: "circle",
        scope: Scope::Target,
        summary: "Circle a target's bounds, optionally foreshortened onto a 3D perspective ground plane.",
        use_when: "Point out one control or region the user should look at, or draw a grounded 3D orbit ring.",
        fields: &[
            ID,
            req("anchor", FieldType::Anchor, "Target to circle."),
            opt(
                "padding",
                FieldType::Number {
                    min: Some(0.0),
                    max: None,
                    exclusive_min: false,
                },
                Some("0"),
                "Extra logical pixels around the target bounds.",
            ),
            opt(
                "perspective_tilt",
                FieldType::Number {
                    min: Some(0.0),
                    max: Some(0.8),
                    exclusive_min: false,
                },
                Some("0"),
                "3D ground-plane perspective foreshortening (0 = flat 2D ellipse, 0.5..0.75 = tilted 3D orbit ring with near/far depth shading and contact shadow).",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"accent\""),
                "Optional stroke color token or hex.",
            ),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"circle","id":"save-ring","anchor":{"target_id":"save_button"},"padding":6}"#,
    },
    MarkSpec {
        kind: "arrow",
        scope: Scope::Target,
        summary: "Draw a direction arrow (solid notched or hand-drawn) from one target point to another, with optional 3D soaring elevation.",
        use_when: "Show a relationship, flow step, or 3D elevated trajectory between two controls.",
        fields: &[
            ID,
            req("from", FieldType::Anchor, "Arrow tail."),
            req("to", FieldType::Anchor, "Arrow head."),
            opt(
                "elevation",
                FieldType::Number {
                    min: Some(0.0),
                    max: Some(120.0),
                    exclusive_min: false,
                },
                Some("0"),
                "3D soaring arc lift in logical pixels above the base chord, casting a soft ground shadow underneath.",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"accent\""),
                "Optional arrow color token or hex.",
            ),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"arrow","id":"to-save","from":{"target_id":"file_menu"},"to":{"target_id":"save_button"}}"#,
    },
    MarkSpec {
        kind: "underline",
        scope: Scope::Target,
        summary: "Underline a target with optional semantic color and delicate tapered hand-ink.",
        use_when: "Emphasize a label, webpage sentence, link or line of text without covering it.",
        fields: &[
            ID,
            req("anchor", FieldType::Anchor, "Target to underline."),
            opt(
                "offset_y",
                ANY,
                Some("0"),
                "Vertical offset below the target's bottom edge.",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"accent\""),
                "Optional underline color token or hex.",
            ),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"underline","id":"title-line","anchor":{"target_id":"title"},"offset_y":2}"#,
    },
    MarkSpec {
        kind: "note",
        scope: Scope::Target,
        summary: "Attach a short floating card note or borderless color-coded webpage reading margin note to a target.",
        use_when: "Explain a control in one or two sentences, or annotate webpage paragraphs in the side margin with circled indices.",
        fields: &[
            ID,
            req("anchor", FieldType::Anchor, "Target the note points at."),
            opt(
                "heading",
                FieldType::Text {
                    max_bytes: LIMITS.max_note_heading_bytes,
                },
                None,
                "Optional handwritten or colored heading.",
            ),
            req(
                "body",
                FieldType::Text {
                    max_bytes: LIMITS.max_note_body_bytes,
                },
                "Note body in the system font.",
            ),
            opt(
                "placement",
                FieldType::Enum(PLACEMENTS),
                Some("\"right\""),
                "Preferred side of the anchor.",
            ),
            opt(
                "appearance",
                FieldType::Enum(NOTE_APPEARANCES),
                Some("\"card\""),
                "card draws a floating glass card with leader pin; margin draws a clean borderless Skydive reading margin note.",
            ),
            opt(
                "badge_number",
                FieldType::Integer { min: 1 },
                None,
                "Optional circled index badge (1..=99, e.g. 10 -> ⑩) shown before margin notes.",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"accent\""),
                "Optional accent/ink color matching the underlined passage.",
            ),
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"note","id":"save-note","anchor":{"target_id":"save_button"},"heading":"Save here","body":"Click Save when the export finishes."}"#,
    },
    MarkSpec {
        kind: "freehand",
        scope: Scope::Target,
        summary: "Draw a stroke whose points are offsets from a target's top-left corner.",
        use_when: "Hand-drawn emphasis that must follow a control when it moves.",
        fields: &[
            ID,
            req(
                "anchor",
                FieldType::Anchor,
                "Target whose origin the points are relative to.",
            ),
            req(
                "points",
                FieldType::Points {
                    normalizable: false,
                },
                "Offsets in logical pixels from the target origin.",
            ),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"freehand","id":"tick","anchor":{"target_id":"save_button"},"points":[{"x":4,"y":20},{"x":12,"y":30},{"x":40,"y":2}]}"#,
    },
    MarkSpec {
        kind: "polyline",
        scope: Scope::Screen,
        summary: "Draw a screen-space polyline with default theme styling.",
        use_when: "A plain path or outline when no specific style is needed.",
        fields: &[
            ID,
            req("points", POINTS, "Points in the request coordinate space."),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"polyline","id":"path","points":[{"x":100,"y":100},{"x":300,"y":160}]}"#,
    },
    MarkSpec {
        kind: "brush",
        scope: Scope::Screen,
        summary: "Draw a screen-space brush stroke with fixed or physical speed/pressure nib dynamics.",
        use_when: "Circles, arrows, underlines or freehand ink at chosen screen points.",
        fields: &[
            ID,
            req(
                "points",
                POINTS,
                "Stroke points in the request coordinate space.",
            ),
            opt(
                "width",
                FieldType::Number {
                    min: Some(0.0),
                    max: Some(LIMITS.max_stroke_width),
                    exclusive_min: true,
                },
                None,
                "Stroke width in logical pixels. Defaults to 2 x surface.scale.",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"stroke\""),
                "Theme token, Skydive semantic color or hex color.",
            ),
            opt(
                "opacity",
                FieldType::Number {
                    min: Some(0.0),
                    max: Some(1.0),
                    exclusive_min: false,
                },
                Some("1"),
                "Stroke opacity.",
            ),
            opt("cap", FieldType::Enum(CAPS), Some("\"round\""), "Line cap."),
            opt(
                "join",
                FieldType::Enum(JOINS),
                Some("\"round\""),
                "Line join.",
            ),
            opt(
                "width_model",
                FieldType::Enum(WIDTH_MODELS),
                Some("\"fixed\""),
                "fixed draws uniform width; physical_nib replays the stroke with a natural pen speed profile so pressure swells on bends, thins on fast runs and tapers at pen-down and lift-off (rendered as `ink`).",
            ),
            opt(
                "nib",
                FieldType::Enum(BRUSH_NIBS),
                Some("\"felt_pen\""),
                "Physical raster nib engine: felt_pen (Beer-Lambert organic wet ink), chisel_highlighter (4x4 MSAA rotated chisel that never double-darkens on overlap), marker (high-flow bold nib), eraser (subtractive ink eraser), or vector (uniform crisp stroke).",
            ),
            opt(
                "seed",
                FieldType::Integer { min: 0 },
                None,
                "Deterministic noise seed for physical_nib width grain and taper lengths.",
            ),
            opt(
                "speed",
                FieldType::Number {
                    min: Some(60.0),
                    max: Some(10_000.0),
                    exclusive_min: false,
                },
                None,
                "Mean pen speed in logical pixels per second for physical_nib timing. Defaults to 1100 x surface.scale.",
            ),
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"brush","id":"ink","points":[{"x":1380,"y":180},{"x":1450,"y":220},{"x":1510,"y":180}],"width":6,"color":"accent"}"#,
    },
    MarkSpec {
        kind: "text",
        scope: Scope::Screen,
        summary: "Place typed text at a screen point using explicit size or semantic desktop text styles.",
        use_when: "A label or handwritten remark that is not attached to a target.",
        fields: &[
            ID,
            req(
                "position",
                FieldType::Point { normalizable: true },
                "Top-left text origin in the request coordinate space.",
            ),
            req(
                "text",
                FieldType::Text {
                    max_bytes: LIMITS.max_text_bytes,
                },
                "Displayed text.",
            ),
            opt(
                "font",
                FieldType::Enum(FONTS),
                Some("\"system\""),
                "Use handwriting for short handwritten notes.",
            ),
            opt(
                "font_size",
                FieldType::Number {
                    min: Some(LIMITS.min_font_size),
                    max: Some(LIMITS.max_font_size),
                    exclusive_min: false,
                },
                None,
                "Logical pixels. Overrides text_style size when set; otherwise defaults to text_style or 16 x surface.scale.",
            ),
            opt(
                "text_style",
                FieldType::Enum(&TEXT_STYLES),
                None,
                "Optional Skydive semantic desktop typography level (large_title 26/32 through caption2 10/13).",
            ),
            opt(
                "emphasized",
                FieldType::Boolean,
                Some("false"),
                "Render the label with semibold emphasis.",
            ),
            opt(
                "color",
                FieldType::Color,
                Some("\"stroke\""),
                "Theme token, Skydive semantic color or hex color.",
            ),
            opt(
                "max_width",
                FieldType::Number {
                    min: Some(LIMITS.min_text_width),
                    max: Some(LIMITS.max_text_width),
                    exclusive_min: false,
                },
                None,
                "Wrap width in logical pixels.",
            ),
            opt(
                "align",
                FieldType::Enum(TEXT_ALIGNS),
                Some("\"left\""),
                "Horizontal text alignment inside max_width (left, center, right).",
            ),
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"text","id":"hint","position":{"x":1200,"y":280},"text":"Click Save when ready","font":"handwriting"}"#,
    },
    MarkSpec {
        kind: "gesture",
        scope: Scope::Target,
        summary: "Show an inert drag preview with an optional ghost pointer.",
        use_when: "Demonstrate a drag or pointer path before the user performs it.",
        fields: &[
            ID,
            req("from", FieldType::Anchor, "Drag start."),
            req("to", FieldType::Anchor, "Drag end."),
            req(
                "duration_ms",
                FieldType::Integer { min: 1 },
                "Suggested animation duration.",
            ),
            opt(
                "progress",
                FieldType::Number {
                    min: Some(0.0),
                    max: Some(1.0),
                    exclusive_min: false,
                },
                Some("0"),
                "Ghost pointer position along the path.",
            ),
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"gesture","id":"drag","from":{"target_id":"layer"},"to":{"target_id":"trash"},"duration_ms":600,"progress":0.5}"#,
    },
    MarkSpec {
        kind: "pointer",
        scope: Scope::TargetOrScreen,
        summary: "Show the agent's presented pointer with Skydive flight physics, trail and velocity smear.",
        use_when: "Show where the agent is looking or about to act, with press or drag state.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target to point at. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Free point in the request coordinate space. Use this or anchor."),
            opt("state", FieldType::Enum(POINTER_STATES), Some("\"hover\""), "Pointer state the host should draw."),
            opt("button", FieldType::Enum(BUTTONS), None, "Button shown as pressed or dragging."),
            opt("angle", FieldType::Number { min: Some(-360.0), max: Some(360.0), exclusive_min: false }, None, "Pointer rotation in degrees. Defaults to 0."),
            opt("label", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Short caption next to the pointer."),
            opt("motion", FieldType::Motion, None, "How the host animates from the previous pointer position. Defaults to a spring with response 0.34 s and damping 0.74."),
            opt("treatment", FieldType::Enum(POINTER_TREATMENTS), None, "Visual cursor treatment (skydive, cua, click_effects, black, system, ghost)."),
            opt("speed_preset", FieldType::Enum(SPEED_PRESETS), None, "Logarithmic travel speed preset (deliberate 2600 pt/s, balanced 5200 pt/s, fast instant)."),
            opt("trail", FieldType::Boolean, None, "Render tapered fading cursor trail during flight."),
            opt("smear", FieldType::Boolean, None, "Apply velocity-aligned smear stretch up to 13% during fast flights."),
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"pointer","id":"agent","anchor":{"target_id":"save_button"},"state":"press","button":"left","label":"Saving"}"#,
    },
    MarkSpec {
        kind: "ripple",
        scope: Scope::TargetOrScreen,
        summary: "Play an expanding ring as click feedback.",
        use_when: "Confirm a click or tap the agent just performed or wants the user to perform.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target to ripple on. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Ripple center in the request coordinate space. Use this or anchor."),
            opt("radius", FieldType::Number { min: Some(1.0), max: Some(512.0), exclusive_min: false }, None, "Final radius in logical pixels. Defaults to 24 x surface.scale."),
            opt("duration_ms", FieldType::Integer { min: 1 }, Some("450"), "Expansion time, at most 10000."),
            opt("color", FieldType::Color, Some("\"accent\""), "Theme token, Skydive semantic color or hex color."),
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"ripple","id":"tap","position":{"x":1528,"y":100}}"#,
    },
    MarkSpec {
        kind: "spotlight",
        scope: Scope::Target,
        summary: "Dim the surface except a rounded window around one target.",
        use_when: "Focus attention on one region when the screen is busy. At most one per frame.",
        fields: &[
            ID,
            req("anchor", FieldType::Anchor, "Target to keep undimmed."),
            opt("padding", FieldType::Number { min: Some(0.0), max: None, exclusive_min: false }, Some("8"), "Extra logical pixels around the target."),
            opt("radius", FieldType::Number { min: Some(0.0), max: None, exclusive_min: false }, Some("8"), "Corner radius of the window."),
            opt("dim", FieldType::Number { min: Some(0.05), max: Some(0.9), exclusive_min: false }, Some("0.3"), "Scrim opacity outside the window."),
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"spotlight","id":"focus","anchor":{"target_id":"save_button"}}"#,
    },
    MarkSpec {
        kind: "rect",
        scope: Scope::TargetOrScreen,
        summary: "Draw a rounded glass or outline rectangle around a target or screen box.",
        use_when: "Frame a UI region, panel or bounding box with optional translucent fill and stroke.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target whose bounds are framed. Use this or bounds."),
            opt("bounds", FieldType::Bounds, None, "Screen-space rectangle in the request coordinate space. Use this or anchor."),
            opt("padding", FieldType::Number { min: Some(0.0), max: Some(256.0), exclusive_min: false }, Some("0"), "Extra logical pixels around the rectangle."),
            opt("radius", FieldType::Number { min: Some(0.0), max: Some(256.0), exclusive_min: false }, Some("8"), "Corner radius in logical pixels."),
            opt("fill", FieldType::Color, None, "Optional interior fill color."),
            opt("stroke", FieldType::Color, None, "Optional border color; defaults to accent when fill is also omitted."),
            opt("stroke_width", FieldType::Number { min: Some(0.0), max: Some(LIMITS.max_stroke_width), exclusive_min: true }, None, "Border width in logical pixels. Defaults to 2 x surface.scale."),
            opt("opacity", FieldType::Number { min: Some(0.0), max: Some(1.0), exclusive_min: false }, Some("1"), "Overall rectangle opacity."),
            STYLE,
        ],
        exactly_one_of: RECT_LOCATION,
        example: r#"{"kind":"rect","id":"save-box","anchor":{"target_id":"save_button"},"padding":6,"radius":10,"stroke":"accent"}"#,
    },
    MarkSpec {
        kind: "line",
        scope: Scope::Screen,
        summary: "Draw a straight line segment with optional dash styling.",
        use_when: "Connect two screen coordinates, draw an alignment guide or mark a divider.",
        fields: &[
            ID,
            req("from", FieldType::Point { normalizable: true }, "Start point in the request coordinate space."),
            req("to", FieldType::Point { normalizable: true }, "End point in the request coordinate space."),
            opt("width", FieldType::Number { min: Some(0.0), max: Some(LIMITS.max_stroke_width), exclusive_min: true }, None, "Line width in logical pixels. Defaults to 2 x surface.scale."),
            opt("color", FieldType::Color, Some("\"accent\""), "Theme token, Skydive semantic color or hex color."),
            opt("opacity", FieldType::Number { min: Some(0.0), max: Some(1.0), exclusive_min: false }, Some("1"), "Line opacity."),
            opt("cap", FieldType::Enum(CAPS), Some("\"round\""), "Line cap."),
            opt("dashed", FieldType::Boolean, Some("false"), "Draw as a dashed guide line."),
            STYLE,
        ],
        exactly_one_of: &[],
        example: r#"{"kind":"line","id":"guide-line","from":{"x":120,"y":120},"to":{"x":420,"y":120},"color":"cyan","dashed":true}"#,
    },
    MarkSpec {
        kind: "arc",
        scope: Scope::TargetOrScreen,
        summary: "Draw a circular arc or ring centered on a target or screen coordinate.",
        use_when: "Show a radial gauge, countdown progress ring, angle or circular callout.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target center for the arc. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Arc center in the request coordinate space. Use this or anchor."),
            opt("radius", FieldType::Number { min: Some(1.0), max: Some(2048.0), exclusive_min: false }, None, "Arc radius in logical pixels. Defaults to 24 x surface.scale."),
            opt("start_degrees", FieldType::Number { min: Some(-720.0), max: Some(720.0), exclusive_min: false }, Some("0"), "Start angle in degrees (0 is +X, clockwise in screen coordinates)."),
            opt("end_degrees", FieldType::Number { min: Some(-720.0), max: Some(720.0), exclusive_min: false }, Some("360"), "End angle in degrees."),
            opt("width", FieldType::Number { min: Some(0.0), max: Some(LIMITS.max_stroke_width), exclusive_min: true }, None, "Stroke width in logical pixels. Defaults to 2 x surface.scale."),
            opt("color", FieldType::Color, Some("\"accent\""), "Theme token, Skydive semantic color or hex color."),
            opt("opacity", FieldType::Number { min: Some(0.0), max: Some(1.0), exclusive_min: false }, Some("1"), "Arc opacity."),
            opt("cap", FieldType::Enum(CAPS), Some("\"round\""), "Stroke end cap."),
            STYLE,
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"arc","id":"progress-arc","anchor":{"target_id":"save_button"},"radius":34,"start_degrees":-90,"end_degrees":150,"color":"green"}"#,
    },
    MarkSpec {
        kind: "platter",
        scope: Scope::TargetOrScreen,
        summary: "Show a frosted glass backing platter that springs clear of host chrome obstacles.",
        use_when: "Present structured, high-legibility guidance or status in a floating glass card that never covers the composer or toolbar.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target the platter is placed near. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Desired top-left origin in the request coordinate space. Use this or anchor."),
            opt("width", FieldType::Number { min: Some(32.0), max: Some(2048.0), exclusive_min: false }, None, "Platter width in logical pixels. Defaults to 260 x surface.scale."),
            opt("height", FieldType::Number { min: Some(24.0), max: Some(1024.0), exclusive_min: false }, None, "Platter height in logical pixels. Defaults to an estimate from heading/body and text_style."),
            opt("heading", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional emphasized title line."),
            req("body", FieldType::Text { max_bytes: LIMITS.max_note_body_bytes }, "Platter message text."),
            opt("text_style", FieldType::Enum(&TEXT_STYLES), Some("\"body\""), "Skydive semantic typography level for the body."),
            opt("emphasized", FieldType::Boolean, Some("false"), "Emphasize body typography."),
            opt("tint", FieldType::Color, Some("\"window_background\""), "Frosted platter surface tint color."),
            opt("radius", FieldType::Number { min: Some(0.0), max: Some(128.0), exclusive_min: false }, Some("14"), "Corner radius in logical pixels."),
            opt("placement", FieldType::Enum(PLACEMENTS), Some("\"right\""), "Preferred side when anchored to a target."),
            opt("dismissible", FieldType::Boolean, Some("true"), "Host hint: allow user click-to-dismiss on the platter."),
            opt("motion", FieldType::Motion, None, "Spring/transition curve when the platter moves clear of obstacles. Defaults to response 0.34 s, damping 0.74."),
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"platter","id":"tip-platter","anchor":{"target_id":"save_button"},"heading":"Ready to export","body":"Click Save when all layers match.","text_style":"callout","placement":"top"}"#,
    },
    MarkSpec {
        kind: "marquee",
        scope: Scope::TargetOrScreen,
        summary: "Show an interactive or animated rectangular or lasso selection with two-pass marching ants, 8 resize handles and a live WxH dimension pill.",
        use_when: "Select, frame, crop, copy, move or resize a rectangular UI region or freeform lasso area.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target whose bounds are selected. Use one of anchor, bounds or points."),
            opt("bounds", FieldType::Bounds, None, "Screen-space selection rectangle in the request coordinate space. Use one of anchor, bounds or points."),
            opt("points", POINTS, None, "Polygon points for a freeform lasso selection in the request coordinate space. Use one of anchor, bounds or points."),
            opt("padding", FieldType::Number { min: Some(0.0), max: Some(256.0), exclusive_min: false }, Some("0"), "Extra logical pixels around the selection bounds."),
            opt("radius", FieldType::Number { min: Some(0.0), max: Some(128.0), exclusive_min: false }, Some("0"), "Optional corner radius in logical pixels."),
            opt("marching_ants", FieldType::Boolean, Some("true"), "Animate Skydive two-pass white-under-black [4,4] marching ants."),
            opt("handles", FieldType::Boolean, Some("true"), "Draw the 8 square resize handles (4 corners + 4 edge midpoints)."),
            opt("dim_outside", FieldType::Number { min: Some(0.0), max: Some(0.9), exclusive_min: false }, Some("0"), "Optional scrim opacity outside the selection box."),
            opt("drag_sweep", FieldType::Boolean, Some("true"), "Animate a critically-damped diagonal drag-sweep reveal when appearing."),
            opt("size_badge", FieldType::Boolean, Some("true"), "Show a live WxH pixel dimension badge above the selection."),
            opt("label", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional short label shown alongside the dimension badge."),
            opt("color", FieldType::Color, Some("\"accent\""), "Handle and tint accent color."),
            opt("action", FieldType::Enum(MARQUEE_ACTIONS), Some("\"select\""), "Semantic selection operation (select, copy, cut, paste, move, resize)."),
        ],
        exactly_one_of: MARQUEE_LOCATION,
        example: r#"{"kind":"marquee","id":"crop-box","anchor":{"target_id":"save_button"},"padding":8,"dim_outside":0.24,"label":"Region"}"#,
    },
    MarkSpec {
        kind: "whiteboard",
        scope: Scope::TargetOrScreen,
        summary: "Pull out a floating whiteboard / sketch canvas over the screen so subsequent brushes, text, and arrows draw on it.",
        use_when: "Sketch diagrams, formulas, workflows, or annotated explanations on a clean pull-out board without cluttering the app behind it.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target whose bounds frame the whiteboard. Use this or bounds."),
            opt("bounds", FieldType::Bounds, None, "Screen-space whiteboard rectangle in the request coordinate space. Use this or anchor."),
            opt("padding", FieldType::Number { min: Some(0.0), max: Some(256.0), exclusive_min: false }, Some("0"), "Extra logical pixels around the whiteboard bounds."),
            opt("title", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional header title on the whiteboard chrome bar."),
            opt("paper", FieldType::Enum(WHITEBOARD_PAPERS), Some("\"dot_grid\""), "Background paper pattern: dot_grid, grid, lined, or plain."),
            opt("background", FieldType::Color, None, "Optional paper background color; defaults to warm paper white (#FBF9F5F7)."),
            opt("border", FieldType::Color, Some("\"accent\""), "Optional border hairline color."),
            opt("radius", FieldType::Number { min: Some(0.0), max: Some(64.0), exclusive_min: false }, Some("16"), "Corner radius in logical pixels."),
            opt("pull_out", FieldType::Boolean, Some("true"), "Animate a critically-damped pull-out entrance."),
            opt("dim_outside", FieldType::Number { min: Some(0.0), max: Some(0.9), exclusive_min: false }, Some("0"), "Optional scrim opacity behind the whiteboard."),
            opt("dismissible", FieldType::Boolean, Some("true"), "Host hint: allow user click-to-dismiss."),
        ],
        exactly_one_of: RECT_LOCATION,
        example: r#"{"kind":"whiteboard","id":"sketch-board","bounds":{"x":220,"y":140,"width":560,"height":360},"title":"Workflow Sketch","paper":"dot_grid"}"#,
    },
    MarkSpec {
        kind: "reply",
        scope: Scope::TargetOrScreen,
        summary: "Present a Skydive-style progressive on-screen agent reply card that reveals lines in place and avoids host obstacles.",
        use_when: "Reply to the user directly on the screen with multi-line guidance or status without bouncing back to a separate chat window.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target the reply card sits near. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Desired top-left origin in the request coordinate space. Use this or anchor."),
            opt("width", FieldType::Number { min: Some(80.0), max: Some(2048.0), exclusive_min: false }, None, "Reply card width in logical pixels. Defaults to 360 x surface.scale."),
            opt("title", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional header title line."),
            req("lines", FieldType::Lines { max_items: 12, max_bytes: 256 }, "Ordered non-blank reply lines revealed progressively."),
            opt("interval_ms", FieldType::Integer { min: 12 }, Some("180"), "Delay between revealed lines in milliseconds (12..=1500)."),
            opt("instant", FieldType::Boolean, Some("false"), "Show all lines immediately without progressive reveal."),
            opt("tint", FieldType::Color, None, "Optional frosted card background tint."),
            opt("radius", FieldType::Number { min: Some(0.0), max: Some(128.0), exclusive_min: false }, Some("16"), "Corner radius in logical pixels."),
            opt("placement", FieldType::Enum(PLACEMENTS), Some("\"right\""), "Preferred side when anchored to a target."),
            opt("motion", FieldType::Motion, None, "Spring/transition curve when shifting clear of obstacles."),
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"reply","id":"agent-reply","anchor":{"target_id":"save_button"},"title":"Skydive Reply","lines":["1. Geometry verified cleanly.","2. Ready to export PNG."],"placement":"top"}"#,
    },
    MarkSpec {
        kind: "callout",
        scope: Scope::TargetOrScreen,
        summary: "Place a numbered step badge (1..99) with optional pill label and hand-drawn leader line.",
        use_when: "Number an ordered sequence of controls or regions in a step-by-step walkthrough.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target pointed to by the callout. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Screen point pointed to by the callout. Use this or anchor."),
            req("step", FieldType::Integer { min: 1 }, "Step number shown inside the badge (1..=99)."),
            opt("label", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional short label next to the step badge."),
            opt("placement", FieldType::Enum(PLACEMENTS), Some("\"top\""), "Offset direction of the badge relative to the anchor."),
            opt("color", FieldType::Color, Some("\"accent\""), "Badge accent color."),
            STYLE,
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"callout","id":"step-1","anchor":{"target_id":"save_button"},"step":1,"label":"Export","placement":"top"}"#,
    },
    MarkSpec {
        kind: "box3d",
        scope: Scope::TargetOrScreen,
        summary: "Draw a perspective 3D spatial bounding cage with translucent lit volume faces, dashed hidden back edges, grounded shadow, and optional X/Y/Z axes.",
        use_when: "Give 3D viewport meshes, objects, or layered UI regions unmistakable spatial depth and volume.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target whose bounds form the front face of the 3D cage. Use this or bounds."),
            opt("bounds", FieldType::Bounds, None, "Front-face rectangle in the request coordinate space. Use this or anchor."),
            opt("padding", FieldType::Number { min: Some(0.0), max: Some(256.0), exclusive_min: false }, Some("0"), "Extra logical pixels around the front face."),
            opt("depth", FieldType::Number { min: Some(8.0), max: Some(512.0), exclusive_min: false }, None, "3D extrusion depth in logical pixels. Defaults to 0.42 x min(width, height)."),
            opt("yaw_deg", FieldType::Number { min: Some(-80.0), max: Some(80.0), exclusive_min: false }, Some("-26"), "Horizontal perspective yaw in degrees (-80..=80)."),
            opt("pitch_deg", FieldType::Number { min: Some(-60.0), max: Some(60.0), exclusive_min: false }, Some("18"), "Vertical perspective pitch in degrees (-60..=60)."),
            opt("color", FieldType::Color, Some("\"accent\""), "Edge and translucent face color."),
            opt("fill_opacity", FieldType::Number { min: Some(0.0), max: Some(0.55), exclusive_min: false }, Some("0.11"), "Opacity of sunlit top/side translucent volume faces."),
            opt("show_axes", FieldType::Boolean, Some("false"), "Draw a crisp RGB X/Y/Z 3D spatial axis triad at the front corner."),
            opt("label", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, None, "Optional floating spatial tag above the 3D cage."),
            STYLE,
        ],
        exactly_one_of: RECT_LOCATION,
        example: r#"{"kind":"box3d","id":"cube-3d","bounds":{"x":520,"y":260,"width":220,"height":210},"depth":84,"color":"cyan","show_axes":true,"label":"Cube 3D"}"#,
    },
    MarkSpec {
        kind: "status_pill",
        scope: Scope::TargetOrScreen,
        summary: "Show a Skydive floating status/safety capsule (3.6s shimmer working pill, click-to-pause countdown confirm pill, or Guardian notice pill) with optional click-to-dismiss.",
        use_when: "Surface live agent working status, countdown pause/confirm controls, or Guardian safety intercept notices directly on screen.",
        fields: &[
            ID,
            opt("anchor", FieldType::Anchor, None, "Target to anchor the capsule above. Use this or position."),
            opt("position", FieldType::Point { normalizable: true }, None, "Top-left screen position in the request coordinate space. Use this or anchor."),
            opt("variant", FieldType::Enum(STATUS_VARIANTS), Some("\"working\""), "working (3.6s shimmer), pause_confirm (countdown confirm bar), or notice (Guardian safety alert)."),
            req("title", FieldType::Text { max_bytes: LIMITS.max_note_heading_bytes }, "Primary capsule headline."),
            opt("detail", FieldType::Text { max_bytes: 160 }, None, "Optional secondary detail or action hint."),
            opt("countdown_ms", FieldType::Integer { min: 200 }, Some("3600"), "Countdown or shimmer cycle period in milliseconds (200..=30000)."),
            opt("color", FieldType::Color, None, "Accent color (defaults to accent/orange/red by variant)."),
            opt("dismissible", FieldType::Boolean, Some("true"), "Host hint: attach an interactive click-to-dismiss close chip."),
        ],
        exactly_one_of: LOCATION,
        example: r#"{"kind":"status_pill","id":"agent-status","position":{"x":560,"y":24},"variant":"working","title":"Skydive · Observing viewport","dismissible":true}"#,
    },
];

pub fn mark_spec(kind: &str) -> Option<&'static MarkSpec> {
    MARKS.iter().find(|m| m.kind == kind)
}

fn number_schema(min: Option<f32>, max: Option<f32>, exclusive_min: bool) -> Value {
    let mut s = json!({"type": "number"});
    if let Some(min) = min {
        let key = if exclusive_min {
            "exclusiveMinimum"
        } else {
            "minimum"
        };
        s[key] = json!(min);
    }
    if let Some(max) = max {
        s["maximum"] = json!(max);
    }
    s
}

fn point_schema(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
        "required": ["x", "y"],
        "additionalProperties": false
    })
}

fn anchor_schema() -> Value {
    json!({
        "type": "object",
        "description": "Point inside a host target: origin + size * (nx, ny) + offset.",
        "properties": {
            "target_id": {"type": "string", "pattern": KEY_PATTERN, "description": "Key in `targets`."},
            "nx": {"type": "number", "default": 0.5, "description": "Fraction of target width."},
            "ny": {"type": "number", "default": 0.5, "description": "Fraction of target height."},
            "offset_x": {"type": "number", "default": 0},
            "offset_y": {"type": "number", "default": 0}
        },
        "required": ["target_id"],
        "additionalProperties": false
    })
}

/// JSON Schema (draft 2020-12) for one field.
pub fn field_schema(field: &FieldSpec) -> Value {
    let mut s = match field.ty {
        FieldType::Key => json!({"type": "string", "pattern": KEY_PATTERN}),
        FieldType::Anchor => anchor_schema(),
        FieldType::Bounds => bounds_schema(),
        FieldType::Point { .. } => point_schema("Point in the request coordinate space."),
        FieldType::Points { .. } => json!({
            "type": "array",
            "items": point_schema("Point."),
            "minItems": 1,
            "maxItems": LIMITS.max_points_per_stroke
        }),
        FieldType::Number {
            min,
            max,
            exclusive_min,
        } => number_schema(min, max, exclusive_min),
        FieldType::Integer { min } => {
            json!({"type": "integer", "minimum": min, "maximum": u32::MAX})
        }
        FieldType::Boolean => json!({"type": "boolean"}),
        FieldType::Text { max_bytes } => json!({
            "type": "string",
            "minLength": 1,
            "pattern": "\\S",
            "x-max-utf8-bytes": max_bytes
        }),
        FieldType::Lines {
            max_items,
            max_bytes,
        } => json!({
            "type": "array",
            "minItems": 1,
            "maxItems": max_items,
            "items": {
                "type": "string",
                "minLength": 1,
                "pattern": "\\S",
                "x-max-utf8-bytes": max_bytes
            }
        }),
        FieldType::Color => json!({
            "type": "string",
            "anyOf": [{"enum": COLOR_TOKENS}, {"pattern": HEX_COLOR_PATTERN}]
        }),
        FieldType::Enum(values) => json!({"type": "string", "enum": values}),
        FieldType::Motion => motion_schema(),
    };
    let object = s.as_object_mut().expect("field schemas are objects");
    object
        .entry("description")
        .or_insert_with(|| json!(field.description));
    if let Some(default) = field.default {
        object.insert(
            "default".into(),
            serde_json::from_str(default).expect("catalog defaults are JSON literals"),
        );
    }
    s
}

/// Transition curve schema shared by animated marks.
pub fn motion_schema() -> Value {
    let number = |min: f32, max: f32, default: Option<f32>, description: &str| {
        let mut s =
            json!({"type": "number", "minimum": min, "maximum": max, "description": description});
        if let Some(d) = default {
            s["default"] = json!(d);
        }
        s
    };
    json!({
        "type": "object",
        "oneOf": [
            {
                "properties": {
                    "kind": {"const": "spring"},
                    "response": number(0.05, 5.0, Some(crate::presentation::DEFAULT_SPRING_RESPONSE), "Undamped period in seconds."),
                    "damping": number(0.05, 1.0, Some(crate::presentation::DEFAULT_SPRING_DAMPING), "Damping fraction; 1 is critical.")
                },
                "required": ["kind"],
                "additionalProperties": false
            },
            {
                "properties": {
                    "kind": {"const": "critical"},
                    "omega": number(0.5, 60.0, Some(crate::presentation::DEFAULT_CRITICAL_OMEGA), "Angular frequency in 1/s.")
                },
                "required": ["kind"],
                "additionalProperties": false
            },
            {
                "properties": {
                    "kind": {"const": "logarithmic"},
                    "preset": {"type": "string", "enum": SPEED_PRESETS, "default": "balanced", "description": "Skydive logarithmic pointer timing preset (600*ln(1+d/100)/ln(7)) with omega=7 critically-damped easing."}
                },
                "required": ["kind"],
                "additionalProperties": false
            },
            {
                "properties": {
                    "kind": {"const": "linear"},
                    "speed": number(1.0, 20_000.0, None, "Logical pixels per second.")
                },
                "required": ["kind", "speed"],
                "additionalProperties": false
            },
            {
                "properties": {"kind": {"const": "instant"}},
                "required": ["kind"],
                "additionalProperties": false
            }
        ]
    })
}

/// JSON Schema for one mark kind, discriminated by the `kind` constant.
pub fn mark_schema(spec: &MarkSpec) -> Value {
    let mut properties = Map::new();
    properties.insert("kind".into(), json!({"const": spec.kind}));
    for field in spec.fields {
        properties.insert(field.name.into(), field_schema(field));
    }
    let mut required = vec!["kind"];
    required.extend(spec.fields.iter().filter(|f| f.required).map(|f| f.name));
    let mut schema = json!({
        "title": spec.kind,
        "description": format!("{} Use when: {}", spec.summary, spec.use_when),
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
        "x-guidekit-scope": spec.scope
    });
    if !spec.exactly_one_of.is_empty() {
        schema["oneOf"] = spec
            .exactly_one_of
            .iter()
            .map(|name| json!({"required": [name]}))
            .collect();
    }
    schema
}

/// `oneOf` over every mark kind.
pub fn marks_schema() -> Value {
    json!({
        "type": "array",
        "maxItems": LIMITS.max_marks,
        "description": "Complete frame. Include every mark that should stay visible.",
        "items": {"oneOf": MARKS.iter().map(mark_schema).collect::<Vec<_>>()}
    })
}

pub fn bounds_schema() -> Value {
    json!({
        "type": "object",
        "description": "Rectangle in logical surface coordinates.",
        "properties": {
            "x": {"type": "number"},
            "y": {"type": "number"},
            "width": {"type": "number", "minimum": 0},
            "height": {"type": "number", "minimum": 0}
        },
        "required": ["x", "y", "width", "height"],
        "additionalProperties": false
    })
}

pub fn targets_schema() -> Value {
    json!({
        "type": "object",
        "description": "Observed target bounds keyed by target id, in surface coordinates.",
        "propertyNames": {"pattern": KEY_PATTERN},
        "additionalProperties": bounds_schema()
    })
}

pub fn surface_schema() -> Value {
    json!({
        "type": "object",
        "description": "Host-owned overlay surface. Points and clip share one logical origin.",
        "properties": {
            "id": {"type": "string", "pattern": KEY_PATTERN},
            "clip": bounds_schema(),
            "scale": {"enum": SUPPORTED_SCALES},
            "theme": {"enum": ["light", "dark"]},
            "device_pixel_ratio": {
                "type": "number",
                "minimum": LIMITS.min_device_pixel_ratio,
                "maximum": LIMITS.max_device_pixel_ratio,
                "default": 1.0
            },
            "profile": {"type": "object", "description": "Optional presentation profile; see PRESENTATION.md."},
            "obstacles": {
                "type": "array",
                "maxItems": LIMITS.max_obstacles,
                "items": bounds_schema(),
                "description": "Optional reserved host chrome rectangles (composer bar, taskbar) that platters avoid."
            },
            "ink_style": {
                "enum": INK_STYLES,
                "default": "clean",
                "description": "Default style for marks without `style`. hand draws circles, boxes, arrows, underlines, lines, arcs and paths as pressure-sensitive hand-drawn pen strokes."
            }
        },
        "required": ["id", "clip", "scale", "theme"],
        "additionalProperties": false
    })
}

pub fn coordinate_space_schema() -> Value {
    json!({
        "enum": ["surface", "normalized_1000", "picture_px"],
        "default": "surface",
        "description": "normalized_1000 maps screen-scope points as clip.origin + point * clip.size / 1000. picture_px maps screenshot pixels as clip.origin + point * clip.size / picture.size. Target rectangles always use surface coordinates."
    })
}

pub fn picture_schema() -> Value {
    json!({
        "type": "object",
        "description": "Pixel size of the observation image used by picture_px.",
        "properties": {"width": {"type": "number", "minimum": 1}, "height": {"type": "number", "minimum": 1}},
        "required": ["width", "height"],
        "additionalProperties": false
    })
}

pub fn capture_schema() -> Value {
    json!({
        "enum": ["exclude", "include"],
        "description": "Host hint: exclude keeps marks out of the agent's own screen observations; include lets the agent see its marks."
    })
}

/// Complete JSON Schema of a `guidekit mark` request.
pub fn agent_mark_request_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://github.com/dcc-mcp/guidekit/schemas/agent-mark.v1.json",
        "title": "guidekit.agent-mark.v1 request",
        "type": "object",
        "properties": {
            "protocol": {"const": crate::AGENT_MARK_PROTOCOL},
            "operation": {"enum": ["show", "clear"]},
            "guide_id": {"type": "string", "pattern": KEY_PATTERN},
            "step_id": {"type": "string", "pattern": KEY_PATTERN},
            "surface": surface_schema(),
            "coordinate_space": coordinate_space_schema(),
            "picture": picture_schema(),
            "capture": capture_schema(),
            "targets": targets_schema(),
            "marks": marks_schema(),
            "reduced_motion": {"type": "boolean", "default": false},
            "generation": {"type": "integer", "minimum": 0},
            "current_generation": {"type": ["integer", "null"], "minimum": 0},
            "reason": {"enum": ["stop", "takeover", "step_change"]}
        },
        "required": ["protocol", "operation", "guide_id", "step_id", "surface", "generation"],
        "additionalProperties": false,
        "allOf": [
            {"if": {"properties": {"operation": {"const": "clear"}}}, "then": {"required": ["reason"]}},
            {"if": {"properties": {"operation": {"const": "show"}}}, "then": {"not": {"required": ["reason"]}}}
        ]
    })
}

/// Compact catalog entries for `guidekit capabilities`.
pub fn capability_marks() -> Value {
    Value::Array(
        MARKS
            .iter()
            .map(|m| {
                json!({
                    "kind": m.kind,
                    "scope": m.scope,
                    "description": m.summary,
                    "use_when": m.use_when,
                    "fields": m.fields.iter().map(|f| f.name).collect::<Vec<_>>(),
                    "required": m.fields.iter().filter(|f| f.required).map(|f| f.name).collect::<Vec<_>>(),
                    "exactly_one_of": m.exactly_one_of
                })
            })
            .collect(),
    )
}
