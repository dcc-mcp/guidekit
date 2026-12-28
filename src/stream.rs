//! Ordered, incremental ink. One transport instance owns one surface.
//! The host owns pixels. Keep two distinct samples across packet boundaries.
use crate::agent::{normalize_point, CoordinateSpace};
use crate::presentation::{validate_surface, Bounds, Point, Surface};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{self, BufRead, Read, Write};

pub const INK_PROTOCOL: &str = "guidekit.ink.v1";
pub const MAX_EVENT_BYTES: usize = 65536;
pub const MAX_POINTS: usize = 256;
pub const MAX_SWEEPS: usize = 128;
const MAX_SEQ: u64 = (1 << 53) - 1;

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
    },
    Append {
        id: String,
        points: Vec<Point>,
    },
    End {
        id: String,
    },
    Cancel {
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

#[derive(Debug, Serialize)]
pub struct InkDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selection>,
    #[serde(flatten)]
    pub event: InkEvent,
    /// Each cubic has a start, two controls and an end, in surface units.
    pub cubics: Vec<[Point; 4]>,
}

#[derive(Default)]
pub struct InkStream {
    last: u64,
    surface: Option<(Surface, CoordinateSpace)>,
    active: Option<String>,
    history: Option<(Point, Point)>,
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
            } => {
                if self.active.is_some() || !crate::key(id) {
                    return Err("stroke already active or invalid id".into());
                }
                if !width.is_finite() || *width <= 0.0 || *width > 256.0 || !opaque_rgb(color) {
                    return Err("expected width in (0,256] and opaque #RRGGBB".into());
                }
                self.map(points)?;
                self.active = Some(id.clone());
                self.extend(points, &mut cubics);
            }
            Append { id, points } => {
                self.require_active(id)?;
                self.map(points)?;
                self.extend(points, &mut cubics);
            }
            End { id } | Cancel { id } => {
                self.require_active(id)?;
                self.active = None;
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
                self.board = None;
                self.interval_ms = 0;
                self.instant = false;
            }
        }
        if self.active.is_none() {
            self.history = None;
        }
        if let Some(s) = selection.as_mut() {
            s.interval_ms = self.interval_ms;
            s.instant = self.instant;
        }
        self.last = event.seq;
        Ok(InkDelta {
            event,
            cubics,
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
            Ok(delta) => {
                let mut response = json!(delta);
                response["status"] = json!("ok");
                response.to_string()
            }
            Err(e) => self.error(Some(seq), &e),
        }
    }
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
