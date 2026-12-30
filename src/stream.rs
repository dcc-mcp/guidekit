//! Ordered, incremental ink. One transport instance owns one surface.
//! The host owns pixels. Keep two distinct samples across packet boundaries.
use crate::agent::{normalize_point, CoordinateSpace};
use crate::ink::InkSample;
use crate::physics::{smoothstep, InkDab, RasterInkPen};
use crate::presentation::{validate_surface, Bounds, BrushWidthModel, Point, Surface};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{self, BufRead, Read, Write};

pub const INK_PROTOCOL: &str = "guidekit.ink.v1";
pub const MAX_EVENT_BYTES: usize = 65536;
pub const MAX_POINTS: usize = 256;
pub const MAX_SWEEPS: usize = 128;
const MAX_SEQ: u64 = (1 << 53) - 1;

/// Tool slots for real-time ink streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InkTool {
    #[default]
    Pen,
    Pen2,
    Pen3,
    Pen4,
    Pen5,
    Pen6,
    Pen7,
    Eraser,
    MarkerBg,
}

fn opaque_rgb(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Letter {
    pub position: Point,
    pub text: String,
    pub font_size: f32,
    pub color: String,
}

/// Immutable local geometry. Pivot is fractional, anchor is a surface point.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    pub id: String,
    pub anchor: Point,
    pub pivot: Point,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub background: String,
    pub border: String,
    pub lines: Vec<Letter>,
}

#[derive(Debug, Serialize)]
pub struct Selection {
    pub interval_ms: u32,
    pub instant: bool,
    pub bounds: Bounds,
    pub factor: f32,
    pub radius: f32,
    pub background: String,
    pub border: String,
    pub lines: Vec<Letter>,
}

impl Board {
    pub fn resolve(&self, factor: f32, clip: Bounds) -> Result<Selection, String> {
        if !crate::key(&self.id)
            || !(0.25..=4.0).contains(&factor)
            || !(0.0..=1.0).contains(&self.pivot.x)
            || !(0.0..=1.0).contains(&self.pivot.y)
            || !(1.0..=16384.0).contains(&self.width)
            || !(1.0..=16384.0).contains(&self.height)
            || !(0.0..=self.width.min(self.height) / 2.0).contains(&self.radius)
            || !opaque_rgb(&self.background)
            || !opaque_rgb(&self.border)
            || !(1..=16).contains(&self.lines.len())
        {
            return Err("invalid selection, scale or style".into());
        }
        let width = self.width * factor;
        let height = self.height * factor;
        let x = self.anchor.x - width * self.pivot.x;
        let y = self.anchor.y - height * self.pivot.y;
        if !clip.contains_point(Point { x, y })
            || !clip.contains_point(Point {
                x: x + width,
                y: y + height,
            })
        {
            return Err("selection outside clip".into());
        }
        let mut lines = self.lines.clone();
        for line in &mut lines {
            if !(0.0..self.width).contains(&line.position.x)
                || !(0.0..self.height).contains(&line.position.y)
                || !valid_letter(&line.text, line.font_size, &line.color)
            {
                return Err("invalid selection lettering".into());
            }
            line.position.x = x + line.position.x * factor;
            line.position.y = y + line.position.y * factor;
            line.font_size *= factor;
        }
        Ok(Selection {
            interval_ms: 0,
            instant: false,
            bounds: Bounds {
                x,
                y,
                width,
                height,
            },
            factor,
            radius: self.radius * factor,
            background: self.background.clone(),
            border: self.border.clone(),
            lines,
        })
    }
}

fn valid_letter(text: &str, size: f32, color: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 512
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        && (6.0..=144.0).contains(&size)
        && opaque_rgb(color)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct InkEvent {
    pub seq: u64,
    #[serde(flatten)]
    pub command: InkCommand,
}

/// An independent, opaque, round-ended brush mark. Equal endpoints make a dab.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub from: Point,
    pub to: Point,
    pub width: f32,
    pub color: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum InkCommand {
    Open {
        protocol: String,
        surface: Surface,
        #[serde(default)]
        coordinate_space: CoordinateSpace,
    },
    Begin {
        id: String,
        width: f32,
        color: String,
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool: Option<InkTool>,
        #[serde(default, skip_serializing_if = "is_fixed_model")]
        width_model: BrushWidthModel,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        speed: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dt_ms: Option<f32>,
    },
    Append {
        id: String,
        points: Vec<Point>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dt_ms: Option<f32>,
        #[serde(default, skip_serializing_if = "is_false")]
        lift_off: bool,
    },
    End {
        id: String,
    },
    Cancel {
        id: String,
    },
    /// Abort an active stroke because the user took over the pointer.
    Interrupt {
        id: String,
    },
    Panel {
        board: Board,
        factor: f32,
    },
    Reply {
        id: String,
        anchor: Point,
        pivot: Point,
        width: f32,
        font_size: f32,
        lines: Vec<String>,
        factor: f32,
        interval_ms: u32,
        #[serde(default)]
        instant: bool,
    },
    Resize {
        id: String,
        factor: f32,
    },
    /// Commit a small ordered group of separate brush marks in one update.
    Paint {
        strokes: Vec<Sweep>,
    },
    /// Commit one single-line run in the host's local handwriting face.
    Write {
        position: Point,
        text: String,
        font_size: f32,
        color: String,
    },
    Clear {},
}

fn is_fixed_model(model: &BrushWidthModel) -> bool {
    *model == BrushWidthModel::Fixed
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Serialize)]
pub struct InkDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selection>,
    #[serde(flatten)]
    pub event: InkEvent,
    /// Each cubic has a start, two controls and an end, in surface units.
    pub cubics: Vec<[Point; 4]>,
    /// Physical `RasterInkPen` dabs emitted when `width_model` is `physical_nib`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dabs: Vec<InkDab>,
    /// Pressure samples along the smoothed curve for `physical_nib` strokes.
    /// Hosts fill the outline `p ± n * w / 2` and may replay it by `t`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ink: Vec<InkSample>,
    /// True when an active stroke was aborted by user takeover (`op: "interrupt"`).
    #[serde(skip_serializing_if = "is_false")]
    pub interrupted: bool,
}

/// Flatten this packet's causal cubics so the pen follows the smooth curve
/// instead of the sparse input chords. Falls back to the raw points.
fn flatten(cubics: &[[Point; 4]], points: &[Point]) -> Vec<Point> {
    if cubics.is_empty() {
        return points.to_vec();
    }
    let mut out = Vec::new();
    for c in cubics {
        let chord =
            (f64::from(c[3].x) - f64::from(c[0].x)).hypot(f64::from(c[3].y) - f64::from(c[0].y));
        let steps = ((chord / 2.5).ceil() as usize).clamp(1, 64);
        for k in 1..=steps {
            let u = k as f32 / steps as f32;
            let v = 1.0 - u;
            let (a, b, c2, d) = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
            out.push(Point {
                x: a * c[0].x + b * c[1].x + c2 * c[2].x + d * c[3].x,
                y: a * c[0].y + b * c[1].y + c2 * c[2].y + d * c[3].y,
            });
        }
    }
    out
}

/// Converts live pen dabs into timed pressure samples with a pen-down taper.
#[derive(Debug, Clone)]
struct StrokeClock {
    t: f64,
    dist: f64,
    last: Option<(f64, f64)>,
    entry: f64,
}

impl StrokeClock {
    fn new(width: f64, scale: f64) -> Self {
        Self {
            t: 0.0,
            dist: 0.0,
            last: None,
            entry: (1.6 * width).max(3.0 * scale),
        }
    }

    fn samples(&mut self, dabs: &[InkDab], dt: f64) -> Vec<InkSample> {
        let n = dabs.len().max(1) as f64;
        let t0 = self.t;
        self.t += dt;
        dabs.iter()
            .enumerate()
            .map(|(i, d)| {
                let p = (f64::from(d.x), f64::from(d.y));
                if let Some(q) = self.last {
                    self.dist += (p.0 - q.0).hypot(p.1 - q.1);
                }
                self.last = Some(p);
                // A dab radius is 1.4x the nib radius; the nominal nib is a quarter width
                // at full pressure, so ~2.86 r recovers the requested stroke width.
                let entry = 0.3 + 0.7 * smoothstep(self.dist / self.entry);
                InkSample {
                    x: d.x,
                    y: d.y,
                    w: ((f64::from(d.radius) * 2.86 * entry).max(0.2) * 100.0).round() as f32
                        / 100.0,
                    t: ((t0 + dt * (i as f64 + 1.0) / n) * 1000.0).round() as f32 / 1000.0,
                }
            })
            .collect()
    }
}

#[derive(Default)]
pub struct InkStream {
    last: u64,
    surface: Option<(Surface, CoordinateSpace)>,
    active: Option<String>,
    history: Option<(Point, Point)>,
    pen: Option<(RasterInkPen, f64, StrokeClock)>,
    board: Option<Board>,
    interval_ms: u32,
    instant: bool,
}

impl InkStream {
    /// Accept one event atomically and return just its delta in surface units.
    /// A clear may skip missing sequence numbers to fence off late packets.
    pub fn apply(&mut self, mut event: InkEvent) -> Result<InkDelta, String> {
        use InkCommand::*;
        if event.seq <= self.last || event.seq > MAX_SEQ {
            return Err("stale or invalid sequence".into());
        }
        if event.seq != self.last + 1 && !matches!(event.command, Clear {}) {
            return Err("sequence gap".into());
        }
        if self.surface.is_none() && !matches!(event.command, Open { .. }) {
            return Err("open a surface first".into());
        }
        let mut cubics = Vec::new();
        let mut dabs = Vec::new();
        let mut ink = Vec::new();
        let mut interrupted = false;
        let mut selection = None;
        if self.board.is_some() && !matches!(event.command, Resize { .. } | Clear {}) {
            return Err("resize or clear the current selection first".into());
        }
        match &mut event.command {
            Reply {
                id,
                anchor,
                pivot,
                width,
                font_size,
                lines,
                factor,
                interval_ms,
                instant,
            } => {
                if self.active.is_some()
                    || !(12..=500).contains(interval_ms)
                    || !(1..=6).contains(&lines.len())
                    || !(12.0..=96.0).contains(font_size)
                {
                    return Err(
                        "reply requires a lifted pen, 1..6 lines, 12..96 DIP and 12..500 ms".into(),
                    );
                }
                self.map(std::slice::from_mut(anchor))?;
                let em = *font_size;
                let board = Board {
                    id: id.clone(),
                    anchor: *anchor,
                    pivot: *pivot,
                    width: *width,
                    height: em * (1.4 * lines.len() as f32 + 1.1),
                    radius: em * 0.87,
                    background: "#111317".into(),
                    border: "#343942".into(),
                    lines: lines
                        .iter()
                        .enumerate()
                        .map(|(i, text)| Letter {
                            text: text.clone(),
                            position: Point {
                                x: em * 0.88,
                                y: em * (0.73 + 1.4 * i as f32),
                            },
                            font_size: em,
                            color: "#FAFBFC".into(),
                        })
                        .collect(),
                };
                selection = Some(board.resolve(
                    *factor,
                    self.surface.as_ref().ok_or("missing surface")?.0.clip,
                )?);
                self.board = Some(board);
                self.interval_ms = *interval_ms;
                self.instant = *instant;
            }
            Panel { board, factor } => {
                if self.active.is_some() {
                    return Err("lift before selecting".into());
                }
                self.map(std::slice::from_mut(&mut board.anchor))?;
                selection = Some(board.resolve(
                    *factor,
                    self.surface.as_ref().ok_or("missing surface")?.0.clip,
                )?);
                self.board = Some(board.clone());
            }
            Resize { id, factor } => {
                let board = self
                    .board
                    .as_ref()
                    .filter(|b| b.id == *id)
                    .ok_or("unknown selection")?;
                selection = Some(board.resolve(
                    *factor,
                    self.surface.as_ref().ok_or("missing surface")?.0.clip,
                )?);
            }
            Open {
                protocol,
                surface,
                coordinate_space,
            } => {
                if self.surface.is_some() || protocol != INK_PROTOCOL {
                    return Err("invalid protocol or already open".into());
                }
                validate_surface(surface)?;
                if *coordinate_space == CoordinateSpace::PicturePx {
                    return Err("picture_px is not supported by guidekit.ink.v1".into());
                }
                let r = surface.clip;
                if r.width <= 0.0
                    || r.height <= 0.0
                    || [r.x, r.y, r.width, r.height]
                        .iter()
                        .any(|v| v.abs() > 16_777_216.0)
                {
                    return Err("empty or oversized drawing surface".into());
                }
                self.surface = Some((surface.clone(), *coordinate_space));
            }
            Begin {
                id,
                width,
                color,
                points,
                width_model,
                seed,
                speed,
                dt_ms,
                ..
            } => {
                if self.active.is_some() || !crate::key(id) {
                    return Err("stroke already active or invalid id".into());
                }
                if !width.is_finite() || *width <= 0.0 || *width > 256.0 || !opaque_rgb(color) {
                    return Err("expected width in (0,256] and opaque #RRGGBB".into());
                }
                if speed.is_some_and(|s| !s.is_finite() || !(1.0..=10_000.0).contains(&s))
                    || dt_ms.is_some_and(|d| !d.is_finite() || !(0.5..=5000.0).contains(&d))
                {
                    return Err("invalid ink speed or dt_ms".into());
                }
                self.map(points)?;
                self.active = Some(id.clone());
                self.extend(points, &mut cubics);
                if *width_model == BrushWidthModel::PhysicalNib {
                    let scale =
                        f64::from(self.surface.as_ref().map(|(s, _)| s.scale).unwrap_or(1.0));
                    let pen_seed = seed.map(u64::from).unwrap_or_else(|| {
                        id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |acc, b| {
                            (acc ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                        })
                    });
                    let mut pen = RasterInkPen::new(points[0], f64::from(*width), pen_seed);
                    let dt = f64::from(dt_ms.unwrap_or(16.666_666)) / 1000.0;
                    let norm_scale = scale.max(1.0) * 1800.0;
                    let path = flatten(&cubics, points);
                    let step = pen.step(&path, dt, norm_scale, 0.0, false);
                    let mut clock = StrokeClock::new(f64::from(*width), scale);
                    ink.extend(clock.samples(&step, dt));
                    dabs.extend(step);
                    self.pen = Some((pen, norm_scale, clock));
                } else {
                    self.pen = None;
                }
            }
            Append {
                id,
                points,
                dt_ms,
                lift_off,
            } => {
                self.require_active(id)?;
                if dt_ms.is_some_and(|d| !d.is_finite() || !(0.5..=5000.0).contains(&d)) {
                    return Err("invalid ink dt_ms".into());
                }
                self.map(points)?;
                self.extend(points, &mut cubics);
                if let Some((pen, norm_scale, clock)) = self.pen.as_mut() {
                    let dt = f64::from(dt_ms.unwrap_or(16.666_666)) / 1000.0;
                    let path = flatten(&cubics, points);
                    let step = pen.step(&path, dt, *norm_scale, 0.0, *lift_off);
                    ink.extend(clock.samples(&step, dt));
                    dabs.extend(step);
                }
            }
            End { id } | Cancel { id } => {
                self.require_active(id)?;
                self.active = None;
                self.pen = None;
            }
            Interrupt { id } => {
                self.require_active(id)?;
                self.active = None;
                self.pen = None;
                interrupted = true;
            }
            Paint { strokes } => {
                if self.active.is_some() || !(1..=MAX_SWEEPS).contains(&strokes.len()) {
                    return Err("lift before painting 1..=128 independent strokes".into());
                }
                for stroke in strokes {
                    if !(opaque_rgb(&stroke.color) && stroke.width > 0.0 && stroke.width <= 256.0) {
                        return Err("invalid sweep style".into());
                    }
                    self.map(std::slice::from_mut(&mut stroke.from))?;
                    self.map(std::slice::from_mut(&mut stroke.to))?;
                }
            }
            Write {
                position,
                text,
                font_size,
                color,
            } => {
                if self.active.is_some() {
                    return Err("lift or cancel before writing".into());
                }
                if !valid_letter(text, *font_size, color) {
                    return Err("invalid handwriting run".into());
                }
                self.map(std::slice::from_mut(position))?;
            }
            Clear {} => {
                self.active = None;
                self.pen = None;
                self.board = None;
                self.interval_ms = 0;
                self.instant = false;
            }
        }
        if self.active.is_none() {
            self.history = None;
            self.pen = None;
        }
        if let Some(s) = selection.as_mut() {
            s.interval_ms = self.interval_ms;
            s.instant = self.instant;
        }
        self.last = event.seq;
        Ok(InkDelta {
            event,
            cubics,
            dabs,
            ink,
            interrupted,
            selection,
        })
    }

    // Causal Hermite interpolation. Respect corners, bound the previous
    // tangent, and end at the newest sample without waiting for a future one.
    fn extend(&mut self, points: &[Point], curves: &mut Vec<[Point; 4]>) {
        for &b in points {
            let Some((prev, a)) = self.history else {
                self.history = Some((b, b));
                continue;
            };
            if a == b {
                continue;
            }
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let (px, py) = (a.x - prev.x, a.y - prev.y);
            let prior = px.hypot(py);
            let c1 = if prior > 0.0 && px * dx + py * dy > 0.0 {
                let ratio = dx.hypot(dy).min(prior) / prior / 3.0;
                Point {
                    x: a.x + px * ratio,
                    y: a.y + py * ratio,
                }
            } else {
                Point {
                    x: a.x + dx / 3.0,
                    y: a.y + dy / 3.0,
                }
            };
            let c2 = Point {
                x: b.x - dx / 3.0,
                y: b.y - dy / 3.0,
            };
            curves.push([a, c1, c2, b]);
            self.history = Some((a, b));
        }
    }

    fn require_active(&self, id: &str) -> Result<(), String> {
        if self.active.as_deref() != Some(id) {
            return Err("stroke id is not active".into());
        }
        Ok(())
    }

    fn map(&self, points: &mut [Point]) -> Result<(), String> {
        let (s, space) = self.surface.as_ref().ok_or("missing surface")?;
        if !(1..=MAX_POINTS).contains(&points.len()) {
            return Err("expected 1..=256 new points".into());
        }
        for p in points {
            if *space == CoordinateSpace::Normalized1000 {
                *p = normalize_point(*p, s.clip)?;
            }
            if !s.clip.contains_point(*p) {
                return Err("point outside surface clip".into());
            }
        }
        Ok(())
    }

    fn error(&self, seq: Option<u64>, message: &str) -> String {
        json!({"status":"error","seq":seq,"last_seq":self.last,"error":message}).to_string()
    }

    /// One JSON response per input, including recoverable errors.
    pub fn process_json(&mut self, input: &str) -> String {
        if input.len() > MAX_EVENT_BYTES {
            return self.error(None, "oversized event");
        }
        let event = match serde_json::from_str::<InkEvent>(input) {
            Ok(event) => event,
            Err(_) => return self.error(None, "invalid event or JSON"),
        };
        let seq = event.seq;
        match self.apply(event) {
            Ok(delta) => serde_json::to_string(&OkDelta {
                status: "ok",
                delta: &delta,
            })
            .unwrap_or_else(|_| self.error(Some(seq), "unserializable delta")),
            Err(e) => self.error(Some(seq), &e),
        }
    }
}

/// Single-pass success envelope; avoids building a `serde_json::Value` tree.
#[derive(Serialize)]
struct OkDelta<'a> {
    status: &'static str,
    #[serde(flatten)]
    delta: &'a InkDelta,
}

/// Read bounded lines and flush each result without waiting for EOF.
pub fn serve(mut reader: impl BufRead, mut writer: impl Write) -> io::Result<()> {
    let mut session = InkStream::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        let size = reader
            .by_ref()
            .take((MAX_EVENT_BYTES + 2) as u64)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            return Ok(());
        }
        if !line.ends_with(b"\n") && size > MAX_EVENT_BYTES {
            reader.skip_until(b'\n')?;
        }
        if line.ends_with(b"\n") {
            line.pop();
        }
        if line.ends_with(b"\r") {
            line.pop();
        }
        let response = match std::str::from_utf8(&line) {
            Ok(s) => session.process_json(s),
            Err(_) => session.error(None, "expected UTF-8"),
        };
        writeln!(writer, "{response}")?;
        writer.flush()?;
    }
}
