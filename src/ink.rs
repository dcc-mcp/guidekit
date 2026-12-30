//! Hand-drawn pressure ink.
//!
//! Turns any centerline into a sequence of `(x, y, width, time)` samples the
//! way a person moves a pen: the stroke starts slowly, accelerates through
//! straight runs, slows down on bends and lifts off with a taper. Speed drives
//! virtual pressure with the same response as Skydive's `RasterInkPen`
//! (`1.18 - 0.95 * speed`), and pressure drives width. Hosts fill the outline
//! between `p ± n * w / 2` and reveal it by `t` to replay the pen.
//!
//! Shape generators (`hand_*`) give geometric marks a human gesture: a circle
//! is one looping stroke that starts near ten o'clock and overshoots, a box is
//! two L-shaped strokes, an arrow is a slightly bowed shaft plus two barbs.
//!
//! Everything here is pure and deterministic for a given seed.
use crate::physics::{ink_noise, smooth_ink_polyline, smoothstep};
use crate::presentation::{Bounds, Point};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// How strokes of geometric marks are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InkStyle {
    /// Exact vector primitives (the historical default).
    #[default]
    Clean,
    /// One or more pressure-sensitive hand-drawn strokes in `ink`.
    Hand,
}

/// One centerline sample: position, full stroke width and pen time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InkSample {
    pub x: f32,
    pub y: f32,
    /// Full stroke width at this sample in logical pixels.
    pub w: f32,
    /// Seconds since the mark's first pen-down.
    pub t: f32,
}

/// One continuous pen-down stroke.
pub type InkStroke = Vec<InkSample>;

const SALT_ENTRY: u64 = 0x2545_F491_4F6C_DD1D;
const SALT_EXIT: u64 = 0x9E6C_63D0_676A_9A99;
const SALT_SPEED: u64 = 0xA076_1D64_78BD_642F;
const SALT_WIDTH: u64 = 0xE703_7ED1_A0B4_28DB;
const SALT_WIDTH_FINE: u64 = 0x8EBC_6AF0_9C88_C6E3;
const SALT_SHAPE: u64 = 0x5899_65CC_7537_4CC3;
const SALT_GAP: u64 = 0x1D8E_4E27_C47D_124F;
const SALT_PRESSURE: u64 = 0xC2B2_AE3D_27D4_EB4F;
/// Nib held at about 35° below horizontal, like a right-handed marker.
const NIB_COS: f64 = 0.819_152_044_288_991_8;
const NIB_SIN: f64 = 0.573_576_436_351_046;

fn direction(path: &[(f64, f64)], i: usize) -> (f64, f64) {
    let a = path[i.saturating_sub(1)];
    let b = path[(i + 1).min(path.len() - 1)];
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if len < 1e-9 {
        (1.0, 0.0)
    } else {
        (dx / len, dy / len)
    }
}

/// Stable FNV-1a seed for a mark id.
pub fn seed_from_id(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |acc, b| {
        (acc ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn round_to(v: f64, step: f64) -> f32 {
    ((v / step).round() * step) as f32
}

/// Smooth noise in `[-1, 1]` with a chosen spatial period.
fn noise(x: f64, period: f64, seed: u64, salt: u64) -> f64 {
    // `ink_noise` uses `period = max(4 * width, 12)`; rescale `x` so any period works.
    ink_noise(x * 12.0 / period.max(1e-6), 3.0, seed, salt)
}

fn unit(seed: u64, salt: u64) -> f64 {
    0.5 * (noise(0.37, 1.0, seed, salt) + 1.0)
}

/// Pen parameters shared by every stroke of a mark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkPen {
    /// Nominal full width in logical pixels at medium pressure.
    pub width: f64,
    /// Surface scale (1, 1.5 or 2). Sets sampling density and length constants.
    pub scale: f64,
    pub seed: u64,
    /// Mean pen speed in logical pixels per second.
    pub speed: f64,
}

impl InkPen {
    pub fn new(width: f64, scale: f64, seed: u64, speed: f64) -> Self {
        Self {
            width: width.max(0.5),
            scale: scale.max(0.5),
            seed,
            speed: speed.clamp(60.0, 10_000.0),
        }
    }

    /// Replay one pen-down stroke through `centerline`, starting at time `t0`.
    /// Returns the samples and the pen-up time.
    pub fn stroke(&self, centerline: &[Point], t0: f64, salt: u64) -> (InkStroke, f64) {
        let pts: Vec<Point> = centerline
            .iter()
            .copied()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .collect();
        if pts.is_empty() {
            return (Vec::new(), t0);
        }
        let seed = self.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let w = self.width;
        let smooth = smooth_ink_polyline(&pts, 1.0);
        let ds = (1.1 * self.scale).max(0.6);
        let (path, len) = resample(&smooth, ds);
        if path.len() < 2 || len < 0.5 {
            let p = path
                .first()
                .copied()
                .unwrap_or((f64::from(pts[0].x), f64::from(pts[0].y)));
            let dot = InkSample {
                x: round_to(p.0, 0.01),
                y: round_to(p.1, 0.01),
                w: round_to(w * 0.95, 0.01),
                t: round_to(t0, 0.001),
            };
            return (vec![dot], t0 + 0.05);
        }
        let n = path.len();

        // Arc length at every sample (the last span can be shorter than `ds`).
        let mut arc = Vec::with_capacity(n);
        arc.push(0.0);
        for i in 1..n {
            let d = (path[i].0 - path[i - 1].0).hypot(path[i].1 - path[i - 1].1);
            arc.push(arc[i - 1] + d);
        }

        // Curvature from the turning angle, box-filtered over ~6 px.
        let mut kappa = vec![0.0; n];
        for i in 1..n - 1 {
            let (ax, ay) = (path[i].0 - path[i - 1].0, path[i].1 - path[i - 1].1);
            let (bx, by) = (path[i + 1].0 - path[i].0, path[i + 1].1 - path[i].1);
            let ang = (ax * by - ay * bx).atan2(ax * bx + ay * by).abs();
            let span = 0.5 * (ax.hypot(ay) + bx.hypot(by)).max(1e-6);
            kappa[i] = ang / span;
        }
        let radius = ((6.0 * self.scale / ds).round() as usize).max(1);
        let kappa = box_filter(&kappa, radius);

        // Natural speed profile: a gentle bell over the stroke, clearly slower
        // on corners/bends (two-thirds power law), with organic hand drift.
        let r0 = 60.0 * self.scale;
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let u = arc[i] / len;
            let bell = (4.0 * u * (1.0 - u)).max(0.0).powf(0.42);
            let mut s = 0.16 + 0.84 * bell;
            s *= (1.0 + kappa[i] * r0).powf(-0.55);
            s *= 1.0 + 0.12 * noise(arc[i], 84.0 * self.scale, seed, SALT_SPEED);
            v.push(s.max(0.05));
        }

        // Time: fit the requested mean speed, then integrate trapezoidally.
        let mut rel = 0.0;
        for i in 1..n {
            rel += (arc[i] - arc[i - 1]) * 2.0 / (v[i] + v[i - 1]);
        }
        let duration = (len / self.speed).clamp(0.10, 1.45);
        let k = duration / rel.max(1e-9);

        // Entry and exit tapers, varied per stroke for calligraphic landing & flick-off.
        let r_in = unit(seed, SALT_ENTRY);
        let r_out = unit(seed, SALT_EXIT);
        let l_in = (0.13 * len).min((1.5 + 1.6 * r_in) * w).max(0.5);
        let l_out = (0.34 * len).min((3.2 + 4.0 * r_out) * w).max(0.5);

        let mut out = Vec::with_capacity(n);
        let mut t = t0;
        let mut pressure = 0.55;
        for i in 0..n {
            let dt = if i == 0 {
                0.0
            } else {
                k * (arc[i] - arc[i - 1]) * 2.0 / (v[i] + v[i - 1])
            };
            t += dt;
            // `RasterInkPen` speed -> pressure response, low-passed by 65 ms.
            let target = (1.18 - 0.95 * v[i]).clamp(0.16, 1.0);
            pressure += (target - pressure) * (1.0 - (-dt / 0.065).exp());
            if i == 0 {
                pressure = 0.52 + 0.48 * (target - 0.52);
            }
            let rem = len - arc[i];
            let entry = 0.16 + 0.84 * smoothstep(arc[i] / l_in).powf(0.85);
            let exit = 0.04 + 0.96 * smoothstep(rem / l_out).powf(1.15);
            let organic = 1.0
                + 0.075 * noise(arc[i], 5.5 * w, seed, SALT_WIDTH)
                + 0.028 * noise(arc[i], 1.5 * w, seed, SALT_WIDTH_FINE);
            // Hand pressure drifts slowly on top of the speed response.
            let p = (pressure + 0.26 * noise(arc[i], 110.0 * self.scale, seed, SALT_PRESSURE))
                .clamp(0.10, 1.0);
            // A held pen is wider across its nib angle than along it.
            let (dx, dy) = direction(&path, i);
            let across = (dx * NIB_COS + dy * NIB_SIN).abs();
            let nib = 0.60 + 0.56 * (1.0 - across * across).sqrt();
            let width = w * (0.17 + 1.30 * p) * nib * entry * exit * organic;
            out.push(InkSample {
                x: round_to(path[i].0, 0.01),
                y: round_to(path[i].1, 0.01),
                w: round_to(width.max(0.2), 0.01),
                t: round_to(t, 0.001),
            });
        }
        (out, t)
    }
}

/// Sequences several strokes of one mark with short pen lifts between them.
#[derive(Debug, Clone)]
pub struct InkScribe {
    pen: InkPen,
    t: f64,
    strokes: Vec<InkStroke>,
}

impl InkScribe {
    pub fn new(pen: InkPen) -> Self {
        Self {
            pen,
            t: 0.0,
            strokes: Vec::new(),
        }
    }

    pub fn draw(&mut self, centerline: &[Point]) -> &mut Self {
        let salt = self.strokes.len() as u64 + 1;
        if !self.strokes.is_empty() {
            self.t += 0.032 + 0.024 * unit(self.pen.seed, SALT_GAP ^ salt);
        }
        let (stroke, end) = self.pen.stroke(centerline, self.t, salt);
        if !stroke.is_empty() {
            self.t = end;
            self.strokes.push(stroke);
        }
        self
    }

    pub fn finish(self) -> Vec<InkStroke> {
        self.strokes
    }
}

/// Uniformly resample a polyline every `ds`, always keeping the last point.
fn resample(points: &[Point], ds: f64) -> (Vec<(f64, f64)>, f64) {
    let mut out = Vec::new();
    let Some(first) = points.first() else {
        return (out, 0.0);
    };
    let mut prev = (f64::from(first.x), f64::from(first.y));
    out.push(prev);
    let mut carry = 0.0;
    let mut total = 0.0;
    for p in &points[1..] {
        let cur = (f64::from(p.x), f64::from(p.y));
        let seg = (cur.0 - prev.0).hypot(cur.1 - prev.1);
        if seg <= 1e-9 {
            continue;
        }
        let mut s = ds - carry;
        while s <= seg {
            let u = s / seg;
            out.push((prev.0 + (cur.0 - prev.0) * u, prev.1 + (cur.1 - prev.1) * u));
            s += ds;
        }
        carry = seg - (s - ds);
        total += seg;
        prev = cur;
    }
    let last = *out.last().unwrap_or(&prev);
    if (last.0 - prev.0).hypot(last.1 - prev.1) > 1e-6 {
        out.push(prev);
    }
    (out, total)
}

fn box_filter(values: &[f64], radius: usize) -> Vec<f64> {
    let n = values.len();
    let mut prefix = vec![0.0; n + 1];
    for i in 0..n {
        prefix[i + 1] = prefix[i] + values[i];
    }
    (0..n)
        .map(|i| {
            let a = i.saturating_sub(radius);
            let b = (i + radius + 1).min(n);
            (prefix[b] - prefix[a]) / (b - a) as f64
        })
        .collect()
}

fn pt(x: f64, y: f64) -> Point {
    Point {
        x: x as f32,
        y: y as f32,
    }
}

/// A hand-drawn loop around `b`: starts near ten o'clock, travels clockwise,
/// spirals slightly outward and overshoots its start.
pub fn hand_ellipse(b: Bounds, seed: u64, scale: f64) -> Vec<Point> {
    let cx = f64::from(b.x) + f64::from(b.width) / 2.0;
    let cy = f64::from(b.y) + f64::from(b.height) / 2.0;
    let rx = (f64::from(b.width) / 2.0).max(4.0 * scale) * 1.06 + 3.0 * scale;
    let ry = (f64::from(b.height) / 2.0).max(4.0 * scale) * 1.08 + 3.0 * scale;
    let start = -0.62 * PI + 0.3 * noise(0.1, 1.0, seed, SALT_SHAPE);
    let overshoot = 0.32 + 0.22 * unit(seed, SALT_SHAPE ^ 1);
    let sweep = TAU + overshoot;
    let tilt = 0.07 * noise(0.2, 1.0, seed, SALT_SHAPE ^ 2);
    let (st, ct) = tilt.sin_cos();
    let perimeter = PI * (3.0 * (rx + ry) - ((3.0 * rx + ry) * (rx + 3.0 * ry)).sqrt());
    let steps = ((perimeter * sweep / TAU) / (3.0 * scale))
        .ceil()
        .clamp(24.0, 720.0) as usize;
    (0..=steps)
        .map(|k| {
            let f = k as f64 / steps as f64;
            let phi = start + sweep * f;
            let drift = -0.03 + 0.085 * f;
            let wobble = 0.028 * noise(phi, 1.4, seed, SALT_SHAPE ^ 3);
            let rr = 1.0 + drift + wobble;
            let (lx, ly) = (rx * rr * phi.cos(), ry * rr * phi.sin());
            pt(cx + lx * ct - ly * st, cy + lx * st + ly * ct)
        })
        .collect()
}

/// A slightly bowed, slightly wavering line from `a` to `b`, optionally
/// overshooting `b` by `overshoot` logical pixels.
pub fn hand_line(
    a: Point,
    b: Point,
    seed: u64,
    scale: f64,
    bow: f64,
    overshoot: f64,
) -> Vec<Point> {
    let (ax, ay) = (f64::from(a.x), f64::from(a.y));
    let (bx, by) = (f64::from(b.x), f64::from(b.y));
    let len = (bx - ax).hypot(by - ay);
    if len < 1e-6 {
        return vec![a];
    }
    let (dx, dy) = ((bx - ax) / len, (by - ay) / len);
    let (nx, ny) = (-dy, dx);
    let sign = if noise(0.3, 1.0, seed, SALT_SHAPE ^ 4) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let bow_px = sign * bow * len;
    let total = len + overshoot.max(0.0);
    let steps = (total / (4.0 * scale)).ceil().clamp(2.0, 400.0) as usize;
    (0..=steps)
        .map(|k| {
            let s = total * k as f64 / steps as f64;
            let u = (s / len).min(1.0);
            let off = bow_px * (PI * u).sin()
                + 0.55 * scale * noise(s, 46.0 * scale, seed, SALT_SHAPE ^ 5);
            pt(ax + dx * s + nx * off, ay + dy * s + ny * off)
        })
        .collect()
}

fn jitter(p: (f64, f64), amount: f64, seed: u64, salt: u64) -> Point {
    pt(
        p.0 + amount * noise(0.4, 1.0, seed, salt),
        p.1 + amount * noise(0.6, 1.0, seed, salt ^ 0xA5),
    )
}

fn join(mut first: Vec<Point>, second: Vec<Point>) -> Vec<Point> {
    first.extend(second.into_iter().skip(1));
    first
}

/// Two L-shaped strokes around `b`: top then right, and left then bottom.
pub fn hand_rect(b: Bounds, seed: u64, scale: f64) -> Vec<Vec<Point>> {
    let (l, t) = (f64::from(b.x), f64::from(b.y));
    let (r, bt) = (l + f64::from(b.width), t + f64::from(b.height));
    let j = 1.4 * scale;
    let o = 5.0 * scale;
    let tl = jitter((l, t), j, seed, 11);
    let tr = jitter((r, t), j, seed, 12);
    let br = jitter((r, bt), j, seed, 13);
    let bl = jitter((l, bt), j, seed, 14);
    let tl2 = jitter((l - 0.4 * o, t + 0.2 * o), j, seed, 15);
    let first = join(
        hand_line(tl, tr, seed ^ 21, scale, 0.012, 0.0),
        hand_line(tr, br, seed ^ 22, scale, 0.012, o),
    );
    let second = join(
        hand_line(tl2, bl, seed ^ 23, scale, 0.012, 0.0),
        hand_line(bl, br, seed ^ 24, scale, 0.012, o),
    );
    vec![first, second]
}

/// A hand-drawn loop around `b` with optional 3D perspective ground-plane tilt
/// (`tilt` in `0.0..=0.80`): foreshortens the vertical axis and shifts slightly
/// downward like an orbit ring hovering in 3D space.
pub fn hand_perspective_ellipse(b: Bounds, tilt: f64, seed: u64, scale: f64) -> Vec<Point> {
    let tilt = tilt.clamp(0.0, 0.80);
    if tilt <= 1e-4 {
        return hand_ellipse(b, seed, scale);
    }
    let cy = f64::from(b.y) + f64::from(b.height) * (0.5 + 0.22 * tilt);
    let ry_scaled = f64::from(b.height) * (1.0 - 0.62 * tilt);
    let tilted = Bounds {
        x: b.x - b.width * (0.06 * tilt as f32),
        y: (cy - ry_scaled * 0.5) as f32,
        width: b.width * (1.0 + 0.12 * tilt as f32),
        height: ry_scaled.max(12.0 * scale) as f32,
    };
    hand_ellipse(tilted, seed, scale)
}

/// A bowed shaft plus two bold, expressive open-V marker barbs drawn from the tip.
pub fn hand_arrow(from: Point, to: Point, seed: u64, scale: f64) -> Vec<Vec<Point>> {
    hand_arrow_elevated(from, to, seed, scale, 0.0)
}

/// A hand-drawn arrow with optional 3D soaring arc `elevation` (upward lift in logical px).
pub fn hand_arrow_elevated(
    from: Point,
    to: Point,
    seed: u64,
    scale: f64,
    elevation: f64,
) -> Vec<Vec<Point>> {
    let (fx, fy) = (f64::from(from.x), f64::from(from.y));
    let (tx, ty) = (f64::from(to.x), f64::from(to.y));
    let len = (tx - fx).hypot(ty - fy);
    let shaft = if elevation > 0.5 && len >= 1.0 {
        let steps = (len / (4.0 * scale)).ceil().clamp(12.0, 400.0) as usize;
        let mx = (fx + tx) * 0.5;
        let my = (fy + ty) * 0.5 - elevation;
        (0..=steps)
            .map(|k| {
                let u = k as f64 / steps as f64;
                let inv = 1.0 - u;
                let bx = inv * inv * fx + 2.0 * inv * u * mx + u * u * tx;
                let by = inv * inv * fy + 2.0 * inv * u * my + u * u * ty;
                let wobble = 0.48 * scale * noise(u * len, 48.0 * scale, seed, SALT_SHAPE ^ 5);
                pt(bx, by + wobble)
            })
            .collect()
    } else {
        hand_line(from, to, seed, scale, 0.032, 0.0)
    };
    if len < 1e-6 {
        return vec![shaft];
    }
    // Aim the head along the shaft's final tangent so it rides cleanly on the arc.
    let tail = shaft[shaft.len().saturating_sub(5).min(shaft.len() - 1)];
    let (ex, ey) = (tx - f64::from(tail.x), ty - f64::from(tail.y));
    let el = ex.hypot(ey).max(1e-6);
    let (dx, dy) = (ex / el, ey / el);
    // Bold, expressive open-V barbs (larger & more confident than timid thin ticks).
    let head = (0.17 * len).clamp(18.0 * scale, 34.0 * scale);
    let mut strokes = vec![shaft];
    for (i, side) in [1.0_f64, -1.0].iter().enumerate() {
        let ang = side * (0.50 + 0.055 * noise(0.5, 1.0, seed, SALT_SHAPE ^ (6 + i as u64)));
        let (s, c) = ang.sin_cos();
        let (bx, by) = (-(dx * c - dy * s), -(dx * s + dy * c));
        let start = pt(tx - dx * 1.0 * scale, ty - dy * 1.0 * scale);
        let end = pt(tx + bx * head, ty + by * head);
        strokes.push(hand_line(
            start,
            end,
            seed ^ (31 + i as u64),
            scale,
            0.025,
            0.0,
        ));
    }
    strokes
}

/// Hand-drawn visible silhouette edges of a projected 3D perspective prism (`front` & `back` quads).
pub fn hand_box3d_edges(
    front: [Point; 4],
    back: [Point; 4],
    seed: u64,
    scale: f64,
) -> Vec<Vec<Point>> {
    // Draw the bold front face in two organic L-strokes + the visible extruded connecting edges.
    let l1 = join(
        hand_line(front[0], front[1], seed ^ 101, scale, 0.010, 0.0),
        hand_line(front[1], front[2], seed ^ 102, scale, 0.010, 3.0 * scale),
    );
    let l2 = join(
        hand_line(front[0], front[3], seed ^ 103, scale, 0.010, 0.0),
        hand_line(front[3], front[2], seed ^ 104, scale, 0.010, 3.0 * scale),
    );
    let mut strokes = vec![l1, l2];
    let shift_right = back[0].x >= front[0].x;
    let shift_up = back[0].y <= front[0].y;
    // Top visible extrusion edges
    if shift_up {
        strokes.push(join(
            hand_line(front[0], back[0], seed ^ 105, scale, 0.008, 0.0),
            hand_line(back[0], back[1], seed ^ 106, scale, 0.008, 0.0),
        ));
    } else {
        strokes.push(join(
            hand_line(front[3], back[3], seed ^ 105, scale, 0.008, 0.0),
            hand_line(back[3], back[2], seed ^ 106, scale, 0.008, 0.0),
        ));
    }
    // Side visible extrusion edges
    if shift_right {
        strokes.push(join(
            hand_line(front[1], back[1], seed ^ 107, scale, 0.008, 0.0),
            hand_line(back[1], back[2], seed ^ 108, scale, 0.008, 0.0),
        ));
        strokes.push(hand_line(front[2], back[2], seed ^ 109, scale, 0.008, 0.0));
    } else {
        strokes.push(join(
            hand_line(front[0], back[0], seed ^ 107, scale, 0.008, 0.0),
            hand_line(back[0], back[3], seed ^ 108, scale, 0.008, 0.0),
        ));
        strokes.push(hand_line(front[3], back[3], seed ^ 109, scale, 0.008, 0.0));
    }
    strokes
}

/// A quick underline: starts a little before `a`, ends a little past `b` and
/// drifts slightly upward like a right-handed flick.
pub fn hand_underline(a: Point, b: Point, seed: u64, scale: f64) -> Vec<Point> {
    let a2 = pt(f64::from(a.x) - 3.0 * scale, f64::from(a.y) + 1.0 * scale);
    let b2 = pt(f64::from(b.x) + 5.0 * scale, f64::from(b.y) - 1.5 * scale);
    hand_line(a2, b2, seed, scale, 0.012, 0.0)
}

/// A hand-drawn arc with a gently wavering radius.
pub fn hand_arc(
    center: Point,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    seed: u64,
    scale: f64,
) -> Vec<Point> {
    let (cx, cy) = (f64::from(center.x), f64::from(center.y));
    let a0 = start_deg.to_radians();
    let a1 = end_deg.to_radians();
    let sweep = a1 - a0;
    let steps = ((radius * sweep.abs()) / (3.0 * scale))
        .ceil()
        .clamp(8.0, 720.0) as usize;
    (0..=steps)
        .map(|k| {
            let f = k as f64 / steps as f64;
            let a = a0 + sweep * f;
            let rr = radius * (1.0 + 0.018 * noise(a, 1.2, seed, SALT_SHAPE ^ 8) + 0.012 * f);
            pt(cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect()
}

/// Add subtle human wrist arc and micro-tremor to a chisel-highlighter polyline
/// so even flat 2-point agent coordinates sweep like a real felt marker rather
/// than a rigid CSS rectangle.
pub fn hand_chisel_path(points: &[Point], seed: u64, scale: f64) -> Vec<Point> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let scale = scale.max(0.5);
    let mut out = Vec::with_capacity(points.len() * 12);
    let mut total_arc = 0.0_f64;
    for (seg_idx, pair) in points.windows(2).enumerate() {
        let a = pair[0];
        let b = pair[1];
        let dx = f64::from(b.x - a.x);
        let dy = f64::from(b.y - a.y);
        let len = dx.hypot(dy);
        if len < 1e-3 {
            continue;
        }
        let nx = -dy / len;
        let ny = dx / len;
        let seg_seed = seed ^ ((seg_idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // Gentle deterministic wrist bow (±1.4..2.4 px over a typical highlight bar)
        let bow_dir = if unit(seg_seed, SALT_SHAPE ^ 0x11) >= 0.5 {
            1.0
        } else {
            -1.0
        };
        let bow_amp = (len * 0.0065).clamp(0.8 * scale, 2.3 * scale) * bow_dir;
        // Slight start/end hand slant drift (±1.1 px)
        let end_drift = (unit(seg_seed, SALT_SHAPE ^ 0x22) - 0.5) * 2.2 * scale;
        let steps = (len / (12.0 * scale)).ceil().clamp(4.0, 48.0) as usize;
        let start_k = usize::from(!out.is_empty());
        for k in start_k..=steps {
            let f = k as f64 / steps as f64;
            let s = total_arc + len * f;
            let bow = (PI * f).sin() * bow_amp;
            let tremor = noise(s, 78.0 * scale, seg_seed, SALT_SHAPE ^ 0x33) * 0.95 * scale
                + noise(s, 28.0 * scale, seg_seed, SALT_SHAPE ^ 0x44) * 0.35 * scale;
            let drift = (f - 0.5) * end_drift;
            let off = bow + tremor + drift;
            out.push(pt(
                f64::from(a.x) + dx * f + nx * off,
                f64::from(a.y) + dy * f + ny * off,
            ));
        }
        total_arc += len;
    }
    if out.len() < 2 {
        points.to_vec()
    } else {
        out
    }
}

// ---------------------------------------------------------------------------
// Selection handles (8-point corners + edge midpoints with adaptive grab hit-testing)
// ---------------------------------------------------------------------------

/// One of the 8 resize handles around a rectangular or lasso selection box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarqueeHandle {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
    Top,
    Right,
    Bottom,
    Left,
}

pub const ALL_MARQUEE_HANDLES: [MarqueeHandle; 8] = [
    MarqueeHandle::TopLeft,
    MarqueeHandle::TopRight,
    MarqueeHandle::BottomRight,
    MarqueeHandle::BottomLeft,
    MarqueeHandle::Top,
    MarqueeHandle::Right,
    MarqueeHandle::Bottom,
    MarqueeHandle::Left,
];

/// Compute the 8 square handle rectangles around `b` (4 corners + 4 edge midpoints).
pub fn selection_handle_rects(b: Bounds, scale: f32) -> [(MarqueeHandle, Bounds); 8] {
    let size = (7.0 * scale.max(0.5)).round();
    let half = size * 0.5;
    let mx = b.x + b.width * 0.5;
    let my = b.y + b.height * 0.5;
    let rx = b.x + b.width;
    let by = b.y + b.height;
    let make = |cx: f32, cy: f32| Bounds {
        x: cx - half,
        y: cy - half,
        width: size,
        height: size,
    };
    [
        (MarqueeHandle::TopLeft, make(b.x, b.y)),
        (MarqueeHandle::TopRight, make(rx, b.y)),
        (MarqueeHandle::BottomRight, make(rx, by)),
        (MarqueeHandle::BottomLeft, make(b.x, by)),
        (MarqueeHandle::Top, make(mx, b.y)),
        (MarqueeHandle::Right, make(rx, my)),
        (MarqueeHandle::Bottom, make(mx, by)),
        (MarqueeHandle::Left, make(b.x, my)),
    ]
}

/// Hit-test a pointer against the 8 selection handles first, then the 4 box edges
/// with adaptive grab margin `min(min(w, h) / 6.0, 4.0 * scale)`.
pub fn hit_test_selection_handle(p: Point, b: Bounds, scale: f32) -> Option<MarqueeHandle> {
    for (handle, rect) in selection_handle_rects(b, scale) {
        if p.x >= rect.x
            && p.x <= rect.x + rect.width
            && p.y >= rect.y
            && p.y <= rect.y + rect.height
        {
            return Some(handle);
        }
    }
    let margin = (b.width.min(b.height) / 6.0).min(4.0 * scale.max(0.5));
    let rx = b.x + b.width;
    let by = b.y + b.height;
    if p.x >= b.x && p.x <= rx {
        if (p.y - b.y).abs() <= margin {
            return Some(MarqueeHandle::Top);
        }
        if (p.y - by).abs() <= margin {
            return Some(MarqueeHandle::Bottom);
        }
    }
    if p.y >= b.y && p.y <= by {
        if (p.x - b.x).abs() <= margin {
            return Some(MarqueeHandle::Left);
        }
        if (p.x - rx).abs() <= margin {
            return Some(MarqueeHandle::Right);
        }
    }
    None
}
