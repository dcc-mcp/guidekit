//! Deterministic, side-effect-free motion, ink, color, typography and platter
//! layout primitives modeled 1:1 after native desktop companion overlays.
//!
//! Every evaluator here is pure math: GuideKit never reads a wall clock, moves
//! a pointer, allocates pixels or installs global hooks. Hosts advance time
//! and feed `t` / `dt` into these evaluators (or mirror the declared curves
//! emitted on a `RenderFrame`).
use crate::presentation::{Bounds, Point, Theme};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

// ---------------------------------------------------------------------------
// 1. Analytic 2D underdamped spring (response = 0.34 s, damping = 0.74)
// ---------------------------------------------------------------------------

pub const SKYDIVE_SPRING_RESPONSE_S: f64 = 0.34;
pub const SKYDIVE_SPRING_DAMPING: f64 = 0.74;
/// Analytic decay rate `zeta * 2*pi / response` for (0.34 s, 0.74).
pub const SKYDIVE_SPRING_ALPHA: f64 =
    SKYDIVE_SPRING_DAMPING * std::f64::consts::TAU / SKYDIVE_SPRING_RESPONSE_S;
/// Analytic damped frequency `omega0 * sqrt(1 - zeta^2)` for (0.34 s, 0.74).
pub const SKYDIVE_SPRING_OMEGA_D: f64 = 12.429_745_869_862_79;
/// Analytic settle horizon where envelope `exp(-alpha * t) <= 1e-3` (~0.50513 s).
pub const SKYDIVE_SPRING_SETTLE_S: f64 = 0.505_131_291_517_863_7;

/// 2D velocity vector in logical units per second.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize, Serialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

/// Parameters of an analytic SwiftUI-style spring (`response`, `damping`).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct SpringParams {
    pub response: f64,
    pub damping: f64,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            response: SKYDIVE_SPRING_RESPONSE_S,
            damping: SKYDIVE_SPRING_DAMPING,
        }
    }
}

impl SpringParams {
    pub fn omega0(self) -> f64 {
        std::f64::consts::TAU / self.response
    }

    pub fn alpha(self) -> f64 {
        self.damping * self.omega0()
    }

    pub fn omega_d(self) -> f64 {
        let z = self.damping.clamp(0.0, 1.0);
        self.omega0() * (1.0 - z * z).max(0.0).sqrt()
    }

    /// Time in seconds until the exponential envelope decays below `1e-3`.
    pub fn settle_s(self) -> f64 {
        let a = self.alpha();
        if a <= 0.0 {
            return f64::INFINITY;
        }
        if self.damping >= 0.999_999 {
            // Critically damped `(1 + w*t) e^(-w*t) = 1e-3` -> `w*t ~= 9.23348`.
            9.233_48 / a
        } else {
            1000.0_f64.ln() / a
        }
    }

    /// Evaluate 1D displacement `x(t)` and velocity `x'(t)` relative to zero
    /// equilibrium, starting from displacement `x0` and velocity `v0`.
    pub fn eval_1d(self, x0: f64, v0: f64, t: f64) -> (f64, f64) {
        if t <= 0.0 {
            return (x0, v0);
        }
        if t >= self.settle_s() {
            return (0.0, 0.0);
        }
        let a = self.alpha();
        let decay = (-a * t).exp();
        if self.damping >= 0.999_999 {
            let c1 = x0;
            let c2 = v0 + a * x0;
            let pos = decay * (c1 + c2 * t);
            let vel = decay * (c2 - a * (c1 + c2 * t));
            return (pos, vel);
        }
        let wd = self.omega_d();
        let (sin_wt, cos_wt) = (wd * t).sin_cos();
        let c1 = x0;
        let c2 = (a * x0 + v0) / wd;
        let pos = decay * (c1 * cos_wt + c2 * sin_wt);
        // Exact analytical derivative:
        // d/dt [e^(-a t) (c1 cos(wd t) + c2 sin(wd t))]
        // = e^(-a t) [ (c2*wd - a*c1) cos(wd t) - (c1*wd + a*c2) sin(wd t) ]
        let vel = decay * ((c2 * wd - a * c1) * cos_wt - (c1 * wd + a * c2) * sin_wt);
        (pos, vel)
    }
}

/// Stateful 2D spring supporting smooth $C^1$ retargeting mid-flight.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spring2D {
    pub params: SpringParams,
    pub start_time: f64,
    pub target: Point,
    pub initial_offset: Vec2,
    pub initial_velocity: Vec2,
}

impl Spring2D {
    pub fn settled(at: Point, params: SpringParams) -> Self {
        Self {
            params,
            start_time: 0.0,
            target: at,
            initial_offset: Vec2::default(),
            initial_velocity: Vec2::default(),
        }
    }

    /// Evaluate position and analytical velocity at `now` seconds.
    pub fn sample(&self, now: f64) -> (Point, Vec2) {
        let dt = (now - self.start_time).max(0.0);
        let (ox, vx) = self
            .params
            .eval_1d(self.initial_offset.x, self.initial_velocity.x, dt);
        let (oy, vy) = self
            .params
            .eval_1d(self.initial_offset.y, self.initial_velocity.y, dt);
        (
            Point {
                x: (f64::from(self.target.x) + ox) as f32,
                y: (f64::from(self.target.y) + oy) as f32,
            },
            Vec2 { x: vx, y: vy },
        )
    }

    pub fn is_settled(&self, now: f64) -> bool {
        (self.initial_offset.x == 0.0
            && self.initial_offset.y == 0.0
            && self.initial_velocity.x == 0.0
            && self.initial_velocity.y == 0.0)
            || (now - self.start_time) >= self.params.settle_s()
    }

    /// Redirect the spring to `new_target` at time `now`, carrying current
    /// position and velocity seamlessly with zero jump or velocity kink.
    pub fn retarget(&mut self, now: f64, new_target: Point) {
        let (pos, vel) = self.sample(now);
        self.start_time = now;
        self.target = new_target;
        self.initial_offset = Vec2 {
            x: f64::from(pos.x) - f64::from(new_target.x),
            y: f64::from(pos.y) - f64::from(new_target.y),
        };
        self.initial_velocity = vel;
    }
}

// ---------------------------------------------------------------------------
// 2. Logarithmic pointer timing, critically-damped easing & 4-mode flight
// ---------------------------------------------------------------------------

/// Pointer travel speed presets matching Skydive's `DesktopPointer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PointerSpeedPreset {
    /// Deliberate teaching pace (2600 logical pt/s at the 600 pt reference).
    Deliberate,
    /// Default companion pace (5200 logical pt/s at the 600 pt reference).
    #[default]
    Balanced,
    /// Immediate jump (0 s).
    Fast,
}

impl PointerSpeedPreset {
    pub fn reference_rate_pt_per_s(self) -> Option<f64> {
        match self {
            Self::Deliberate => Some(2600.0),
            Self::Balanced => Some(5200.0),
            Self::Fast => None,
        }
    }
}

/// Logarithmic effective travel distance calibrated so `d = 600 pt -> d_eff = 600 pt`.
///
/// Formula: `600 * ln(1 + d / 100) / ln(7)`.
pub fn effective_pointer_distance(distance_px: f64, scale: f64) -> f64 {
    let d = (distance_px.max(0.0)) / scale.max(1e-6);
    600.0 * (1.0 + d / 100.0).ln() / 7.0_f64.ln()
}

/// Travel duration in seconds for a preset (`balanced = 5200`, `deliberate = 2600`, `fast = 0`).
pub fn pointer_move_duration_preset(
    distance_px: f64,
    scale: f64,
    preset: PointerSpeedPreset,
) -> f64 {
    match preset.reference_rate_pt_per_s() {
        Some(rate) => effective_pointer_distance(distance_px, scale) / rate,
        None => 0.0,
    }
}

/// Travel duration in seconds for an explicit speed in logical pt/s.
/// Rates above 5200 pt/s snap immediately, matching Skydive.
pub fn pointer_move_duration_speed(distance_px: f64, scale: f64, speed_pt_per_s: f64) -> f64 {
    if !speed_pt_per_s.is_finite() || speed_pt_per_s <= 0.0 || speed_pt_per_s > 5200.0 {
        return 0.0;
    }
    (distance_px.max(0.0) / scale.max(1e-6)) / speed_pt_per_s
}

/// Normalized critically-damped easing curve `e(u)` on `[0, 1]`.
///
/// For `omega = 7.0`, denominator is `1 - 8 * e^-7 = 0.9927049442755639`.
pub fn critically_damped_ease(u: f64, omega: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    let w = omega.max(1e-6);
    let num = 1.0 - (1.0 + w * u) * (-w * u).exp();
    let den = 1.0 - (1.0 + w) * (-w).exp();
    (num / den).clamp(0.0, 1.0)
}

/// Standard cubic Hermite smoothstep `u^2 * (3 - 2u)` clamped to `[0, 1]`.
pub fn smoothstep(u: f64) -> f64 {
    let c = u.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

/// Underdamped half-cycle spring-pop curve used for platter/pill entrance.
///
/// Piecewise time warp `v = 1.4*u; u' = v <= 1.2 ? v/1.5 : v - 0.4`, followed
/// by `(1 - e^(-2.2*u') * (cos(pi*u') + (2.2/pi)*sin(pi*u'))) / (1 + e^(-2.2))`.
/// Radius interpolates from `0.72 * target` to `target` with slight crisp overshoot.
pub fn spring_pop(u: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    let warped = if u >= 1.0 {
        1.0
    } else {
        let v = 1.4 * u;
        if v <= 1.2 {
            v / 1.5
        } else {
            v - 0.4
        }
    };
    let a = 2.2_f64;
    let pi = std::f64::consts::PI;
    let num = 1.0 - (-a * warped).exp() * ((pi * warped).cos() + (a / pi) * (pi * warped).sin());
    let den = 1.0 + (-a).exp(); // 1.110803158362334
    num / den
}

/// Scale factor for a spring-popping platter/circle starting at 72% of target size.
pub fn spring_pop_scale(u: f64) -> f64 {
    0.72 + (1.0 - 0.72) * spring_pop(u)
}

/// Four cursor flight kinematics modes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CursorFlightMode {
    /// Mode 0: critically-damped `omega = 7` over `duration_s`.
    TimedCritical { duration_s: f64 },
    /// Mode 1: critically-damped 2D spring with initial velocity `v0`, snapping when `omega*t >= 16`.
    VelocitySpring { omega: f64, v0: Vec2 },
    /// Mode 2: cubic smoothstep `u^2(3-2u)` over `duration_s`.
    Smoothstep { duration_s: f64 },
    /// Mode 3: critically-damped `omega = 7` over fixed `0.16 s`.
    FastSnap,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorSegment {
    pub start_time: f64,
    pub from: Point,
    pub to: Point,
    pub mode: CursorFlightMode,
}

impl CursorSegment {
    pub fn sample(&self, now: f64) -> Point {
        let dt = (now - self.start_time).max(0.0);
        match self.mode {
            CursorFlightMode::TimedCritical { duration_s } => {
                let u = if duration_s <= 0.0 {
                    1.0
                } else {
                    dt / duration_s
                };
                let e = critically_damped_ease(u, 7.0);
                lerp_point_f64(self.from, self.to, e)
            }
            CursorFlightMode::VelocitySpring { omega, v0 } => {
                let w = omega.max(1e-6);
                if w * dt >= 16.0 {
                    return self.to;
                }
                let decay = (-w * dt).exp();
                let dx = f64::from(self.from.x) - f64::from(self.to.x);
                let dy = f64::from(self.from.y) - f64::from(self.to.y);
                let x = f64::from(self.to.x) + (dx + (v0.x + w * dx) * dt) * decay;
                let y = f64::from(self.to.y) + (dy + (v0.y + w * dy) * dt) * decay;
                Point {
                    x: x as f32,
                    y: y as f32,
                }
            }
            CursorFlightMode::Smoothstep { duration_s } => {
                let u = if duration_s <= 0.0 {
                    1.0
                } else {
                    dt / duration_s
                };
                let e = smoothstep(u);
                lerp_point_f64(self.from, self.to, e)
            }
            CursorFlightMode::FastSnap => {
                let e = critically_damped_ease(dt / 0.16, 7.0);
                lerp_point_f64(self.from, self.to, e)
            }
        }
    }

    /// Finite-difference velocity estimate in logical units/sec.
    pub fn velocity(&self, now: f64) -> Vec2 {
        let eps = 0.0005;
        let p0 = self.sample((now - eps).max(self.start_time));
        let p1 = self.sample(now + eps);
        let span = (now + eps) - (now - eps).max(self.start_time);
        if span <= 1e-9 {
            return Vec2::default();
        }
        Vec2 {
            x: (f64::from(p1.x) - f64::from(p0.x)) / span,
            y: (f64::from(p1.y) - f64::from(p0.y)) / span,
        }
    }
}

fn lerp_point_f64(a: Point, b: Point, t: f64) -> Point {
    Point {
        x: (f64::from(a.x) + (f64::from(b.x) - f64::from(a.x)) * t) as f32,
        y: (f64::from(a.y) + (f64::from(b.y) - f64::from(a.y)) * t) as f32,
    }
}

// ---------------------------------------------------------------------------
// 3. SkydiveCursorMotion: trail, velocity smear, press scale & TapBurst
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrailSample {
    pub position: Point,
    pub radius: f32,
    pub opacity: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CursorFrameState {
    pub position: Point,
    pub velocity: Vec2,
    /// Click press scale: `(1 - 0.125 * press) * 1.04` during active press.
    pub scale: f32,
    /// Velocity smear stretch magnitude in `[0, 0.13]`.
    pub stretch: f32,
    /// Normalized direction of velocity stretch (`(0, 0)` when stationary).
    pub stretch_axis: Vec2,
    /// Overall trail opacity in `[0, 1]`.
    pub trail_opacity: f32,
    /// Tapered trailing circles ordered from head to tail.
    pub trail: Vec<TrailSample>,
    /// Arrow shape recovery factor in `[0, 1]`.
    pub arrow_recovery: f32,
}

/// Evaluate cursor trail, velocity smear and click scale from a flight
/// segment and press state.
pub fn evaluate_cursor_motion(
    segment: &CursorSegment,
    now: f64,
    scale: f64,
    press_started_at: Option<f64>,
    press_released_at: Option<f64>,
) -> CursorFrameState {
    let scale = scale.max(0.25);
    let pos = segment.sample(now);
    let vel = segment.velocity(now);
    let speed = vel.x.hypot(vel.y);

    // Press ramp-in (22 ms) and release fade-out (105 ms).
    let (press_in, press_fade) = match (press_started_at, press_released_at) {
        (Some(t_down), None) => (smoothstep((now - t_down) / 0.022), 1.0),
        (Some(t_down), Some(t_up)) => {
            let fade = 1.0 - smoothstep((now - t_up) / 0.105);
            let pin = if fade > 0.0 {
                smoothstep((now - t_down) / 0.022)
            } else {
                0.0
            };
            (pin, fade)
        }
        _ => (0.0, 0.0),
    };
    let press = press_in * press_fade;
    let cursor_scale = if press > 0.0 {
        (1.0 - 0.125 * press) * 1.04
    } else {
        1.0
    };

    // Velocity smear / stretch: `0.13 * tanh((4.6 * 0.6 / 10.75) * speed_norm)`.
    let speed_pt = speed / scale;
    let stretch_k = (4.6 * 0.6) / 10.75; // 0.256744...
    let stretch = 0.13 * (stretch_k * (speed_pt / 100.0)).tanh() * (1.0 - 0.5 * press);
    let stretch_axis = if speed > 1e-8 {
        Vec2 {
            x: vel.x / speed,
            y: vel.y / speed,
        }
    } else {
        Vec2::default()
    };

    // Backward trail sampling in 1 ms steps (3 ms while pressing), max 160 ms or 160 pt.
    let step_dt = if press_fade > 0.0 { 0.003 } else { 0.001 };
    let max_window = 0.16;
    let max_arc = if press_fade > 0.0 {
        (76.0 * press_fade).max(12.0) * scale
    } else {
        160.0 * scale
    };
    let min_step_dist = 0.05 * scale;

    let mut raw_points: Vec<(Point, f64)> = Vec::new();
    let mut prev = pos;
    let mut arc = 0.0;
    let mut back = step_dt;
    while back <= max_window && arc < max_arc {
        let t = now - back;
        if t < segment.start_time {
            break;
        }
        let sample = segment.sample(t);
        let d = (f64::from(sample.x) - f64::from(prev.x))
            .hypot(f64::from(sample.y) - f64::from(prev.y));
        if d >= min_step_dist {
            arc += d;
            raw_points.push((sample, arc));
            prev = sample;
        }
        back += step_dt;
    }

    let trail_len = arc;
    let trail_opacity = (1.0 - 0.84 * press_in) * smoothstep(trail_len / (5.0 * scale));
    let arrow_recovery = 1.0 - (-trail_len / (14.0 * scale)).exp();
    let base_tail_r = 4.8668 * scale;

    let mut trail = Vec::with_capacity(raw_points.len());
    if trail_len > 1e-6 && trail_opacity > 1e-4 {
        for (p, s_arc) in raw_points {
            let s = (s_arc / trail_len).clamp(0.0, 1.0);
            let spatial = (-s_arc / (38.0 * scale)).exp();
            let pinch = (1.0 - s * s).max(0.0);
            let fade = 1.0 - smoothstep(s.powf(1.25));
            let r = base_tail_r * spatial * pinch;
            let op = trail_opacity * spatial * fade;
            if r > 0.1 && op > 1e-3 {
                trail.push(TrailSample {
                    position: p,
                    radius: r as f32,
                    opacity: op as f32,
                });
            }
        }
    }

    CursorFrameState {
        position: pos,
        velocity: vel,
        scale: cursor_scale as f32,
        stretch: stretch as f32,
        stretch_axis,
        trail_opacity: trail_opacity as f32,
        trail,
        arrow_recovery: arrow_recovery as f32,
    }
}

/// Click ring burst tracker (400 ms ring lifetime).
pub const TAP_BURST_DURATION_S: f64 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TapRing {
    pub position: Point,
    pub progress: f32,
}

#[derive(Debug, Clone, Default)]
pub struct TapBurst {
    rings: Vec<(Point, f64)>,
}

impl TapBurst {
    pub fn trigger(&mut self, position: Point, now: f64) {
        self.rings.push((position, now));
    }

    /// Prune expired rings (`>= 0.4 s`) and return active rings with progress in `[0, 1)`.
    pub fn sample(&mut self, now: f64) -> Vec<TapRing> {
        self.rings
            .retain(|&(_, t0)| now < t0 + TAP_BURST_DURATION_S);
        self.rings
            .iter()
            .filter(|&&(_, t0)| now >= t0)
            .map(|&(position, t0)| TapRing {
                position,
                progress: ((now - t0) / TAP_BURST_DURATION_S).clamp(0.0, 1.0) as f32,
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// 4. Physical RasterInkPen, splitmix64 value noise, Hermite smoothing & pacing
// ---------------------------------------------------------------------------

const SALT_LIFTOFF_LEN: u64 = 0xA076_1D64_78BD_642F;
const SALT_LIFTOFF_STRENGTH: u64 = 0xE703_7ED1_A0B4_28DB;
const SALT_LIFTOFF_CURVE: u64 = 0x8EBC_6AF0_9C88_C6E3;
const SALT_DAB_DETAIL: u64 = 0x5899_65CC_7537_4CC3;
const SALT_DAB_ABSORB: u64 = 0xD1B5_4A32_D192_ED03;

/// Deterministic 1D smooth value noise in `[-1, 1]` using splitmix64.
pub fn ink_noise(distance: f64, width: f64, seed: u64, salt: u64) -> f64 {
    let period = (width * 4.0).max(12.0);
    let u = (distance / period).max(0.0);
    let fl = u.floor();
    let i = fl as u64;
    let f = u - fl;
    let s = f * f * (3.0 - 2.0 * f);

    let hash_to_unit = |x: u64| -> f64 {
        let mut z = x;
        z ^= z >> 30;
        z = z.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z ^= z >> 27;
        z = z.wrapping_mul(0x94D0_49BB_1331_11EB);
        let h = (z >> 11) ^ (z >> 42);
        ((h as f64) / 9_007_199_254_740_991.0) * 2.0 - 1.0
    };

    let step: u64 = 0x9E37_79B9_7F4A_7C15;
    let base = i.wrapping_mul(step).wrapping_add(salt).wrapping_add(seed);
    let v0 = hash_to_unit(base);
    let v1 = hash_to_unit(base.wrapping_add(step));
    v0 * (1.0 - s) + v1 * s
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InkDab {
    pub x: f32,
    pub y: f32,
    /// Visual radius in logical pixels (including organic nib jitter & lift-off taper).
    pub radius: f32,
    /// Ink deposition opacity in `[0, 1]`: `1 - exp(-flow * concentration * jitter)`.
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LiftOffParams {
    length: f64,
    strength: f64,
    curve: f64,
}

/// Physical speed/pressure-responsive ink pen with seeded lift-off taper.
#[derive(Debug, Clone)]
pub struct RasterInkPen {
    pub width: f64,
    pub concentration: f64,
    pub position: Point,
    pub speed: f64,
    pub pressure: f64,
    pub carry: f64,
    pub distance_travelled: f64,
    pub seed: u64,
    lift_off: Option<LiftOffParams>,
}

impl RasterInkPen {
    pub fn new(start: Point, width: f64, seed: u64) -> Self {
        Self {
            width: width.max(0.5),
            concentration: 1.0,
            position: start,
            speed: 0.0,
            pressure: 0.85,
            carry: 0.0,
            distance_travelled: 0.0,
            seed,
            lift_off: None,
        }
    }

    fn emit_dab(&self, pos: Point, dist: f64, nib_radius: f64, flow: f64) -> InkDab {
        let n0 = ink_noise(dist, self.width, self.seed, 0);
        let n1 = ink_noise(dist * 3.7, self.width, self.seed, SALT_DAB_DETAIL);
        let dab_r = (nib_radius * 1.4) * (1.0 + 0.12 * n0 + 0.025 * n1);
        let n_abs = ink_noise(dist, self.width, self.seed, SALT_DAB_ABSORB);
        let transmittance = (-flow * self.concentration * (1.0 + 0.1 * n_abs)).exp();
        let opacity = (1.0 - transmittance).clamp(0.0, 1.0);
        InkDab {
            x: pos.x,
            y: pos.y,
            radius: dab_r.max(0.25) as f32,
            opacity: opacity as f32,
        }
    }

    /// Advance the pen through `points` over `raw_dt` seconds, returning rasterizable dabs.
    ///
    /// Pass `remaining_after_batch = 0.0` and `allow_lift_off = true` on the final
    /// segment to engage Skydive's deterministic seeded lift-off taper.
    pub fn step(
        &mut self,
        points: &[Point],
        raw_dt: f64,
        scale: f64,
        remaining_after_batch: f64,
        allow_lift_off: bool,
    ) -> Vec<InkDab> {
        if raw_dt <= 0.0 {
            return Vec::new();
        }
        let valid: Vec<Point> = points
            .iter()
            .copied()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .collect();
        let mut batch_arc = 0.0;
        let mut cur = self.position;
        for &p in &valid {
            batch_arc +=
                (f64::from(p.x) - f64::from(cur.x)).hypot(f64::from(p.y) - f64::from(cur.y));
            cur = p;
        }

        let dt = raw_dt.min(0.05);
        let norm_scale = scale.max(1.0);
        // Normalized speed: filtered with tau = 0.10 s (`exp(-10*dt)`).
        // Denominator uses the display scale / reference stride (`norm_scale`).
        let inst_speed = (batch_arc / norm_scale) / dt;
        self.speed += (inst_speed - self.speed) * (1.0 - (-10.0 * dt).exp());

        // Speed-driven virtual pressure: filtered with tau = 1/6 s (`exp(-6*dt)`).
        let target_pressure = (-0.95 * self.speed + 1.18).clamp(0.12, 1.0);
        self.pressure += (target_pressure - self.pressure) * (1.0 - (-6.0 * dt).exp());

        // Dynamic nib radius:
        let speed_width_factor = (-0.3 * self.speed + 1.12).clamp(0.55, 1.12) / 1.12;
        let pressure_width_factor = (0.0042 * self.pressure + 0.0016) / 0.0058;
        let nib_radius = 0.25 * self.width * pressure_width_factor * speed_width_factor;

        // Ink flow rate:
        let speed_flow_factor = (-0.45 * self.speed + 1.25).clamp(0.6, 1.25);
        let flow = (1.05 * self.pressure + 0.55) * 1.9 * speed_flow_factor;

        // Stationary pooling dab (`arc < 0.0001`).
        if batch_arc < 0.0001 {
            return vec![self.emit_dab(
                self.position,
                self.distance_travelled,
                nib_radius * 1.15,
                flow * dt * 4.0,
            )];
        }

        // Initialize deterministic seeded lift-off taper once near the end of the stroke.
        let total_remaining = batch_arc + remaining_after_batch.max(0.0);
        if allow_lift_off && self.lift_off.is_none() {
            let r0 = 0.5 * (ink_noise(0.0, self.width, self.seed, SALT_LIFTOFF_LEN) + 1.0);
            let r1 = 0.5 * (ink_noise(0.0, self.width, self.seed, SALT_LIFTOFF_STRENGTH) + 1.0);
            let raw_len = (0.18 * (self.distance_travelled + total_remaining))
                .min((0.35 + 1.45 * r0) * self.width)
                * 0.5;
            if raw_len > 0.0 && batch_arc + raw_len >= total_remaining {
                let speed_gate = ((self.speed - 0.04) * 2.0).clamp(0.0, 1.0);
                let rand_gate = ((r1 - 0.2) / 0.8).max(0.0).powf(0.65);
                let strength = speed_gate * 0.9 * rand_gate;
                let r2 = ink_noise(0.0, self.width, self.seed, SALT_LIFTOFF_CURVE);
                let curve = 1.3 + 0.65 * r2;
                self.lift_off = Some(LiftOffParams {
                    length: raw_len.min(total_remaining),
                    strength,
                    curve,
                });
            }
        }

        let step_spacing = (0.6 * nib_radius).max(0.15);
        let mut dabs = Vec::new();
        let mut batch_prog = 0.0;
        for &target in &valid {
            let dx = f64::from(target.x) - f64::from(self.position.x);
            let dy = f64::from(target.y) - f64::from(self.position.y);
            let seg_len = dx.hypot(dy);
            if seg_len <= 0.0 {
                continue;
            }
            let mut s = self.carry;
            let rem_at_seg_start = total_remaining - batch_prog;
            while s <= seg_len {
                let t = s / seg_len;
                let p = Point {
                    x: (f64::from(self.position.x) + dx * t) as f32,
                    y: (f64::from(self.position.y) + dy * t) as f32,
                };
                let taper = if allow_lift_off {
                    if let Some(lo) = self.lift_off {
                        let rem_here = (rem_at_seg_start - s).max(0.0);
                        let u = (rem_here / lo.length.max(1e-6)).min(1.0);
                        let eased = smoothstep(u.powf(lo.curve));
                        1.0 - lo.strength * (1.0 - eased)
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                dabs.push(self.emit_dab(
                    p,
                    self.distance_travelled + s,
                    nib_radius * taper,
                    flow * taper,
                ));
                s += step_spacing;
            }
            self.carry = s - seg_len;
            self.distance_travelled += seg_len;
            batch_prog += seg_len;
            self.position = target;
        }
        dabs
    }

    /// Synthesize a full stroke's physical nib dabs from a polyline at constant
    /// playback speed (useful for non-streaming `brush` marks with `width_model: "physical_nib"`).
    pub fn trace_polyline(
        points: &[Point],
        width: f64,
        scale: f64,
        seed: u64,
        playback_speed_px_per_s: f64,
    ) -> Vec<InkDab> {
        if points.is_empty() {
            return Vec::new();
        }
        let smoothed = smooth_ink_polyline(points, 0.75);
        let mut pen = Self::new(smoothed[0], width, seed);
        if smoothed.len() == 1 {
            return pen.step(&smoothed, 1.0 / 60.0, scale, 0.0, false);
        }
        let speed = playback_speed_px_per_s.clamp(60.0, 10_000.0);
        // Compute cumulative remaining arc lengths for accurate lift-off timing.
        let mut seg_lens = Vec::with_capacity(smoothed.len() - 1);
        let mut total_len = 0.0;
        for w in smoothed.windows(2) {
            let l = (f64::from(w[1].x) - f64::from(w[0].x))
                .hypot(f64::from(w[1].y) - f64::from(w[0].y));
            seg_lens.push(l);
            total_len += l;
        }
        // Normalize virtual speed so a 1000 px/s stroke maps to natural nib speed ~0.5.
        let speed_scale = (scale.max(1.0)) * 1800.0;
        let mut dabs = Vec::new();
        let mut done = 0.0;
        for (i, &seg_len) in seg_lens.iter().enumerate() {
            done += seg_len;
            let rem = (total_len - done).max(0.0);
            let dt = (seg_len / speed).clamp(1.0 / 240.0, 0.05);
            dabs.extend(pen.step(&[smoothed[i + 1]], dt, speed_scale, rem, true));
        }
        dabs
    }
}

/// Clamped Catmull-Rom / cubic Hermite polyline subdivision.
///
/// Subdivides curved spans at `<= 3 px` (clamped to `1..=256` steps per span),
/// preserving straight chords when cross product `<= 0.001`.
pub fn smooth_ink_polyline(points: &[Point], corner_blend: f64) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let blend = corner_blend.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(points.len() * 4);
    out.push(points[0]);

    let mut prev_tangent: Option<(f64, f64)> = None;
    for i in 0..(points.len() - 1) {
        let p0 = points[i];
        let p1 = points[i + 1];
        let p2 = points.get(i + 2).copied().unwrap_or(p1);
        let dx = f64::from(p1.x) - f64::from(p0.x);
        let dy = f64::from(p1.y) - f64::from(p0.y);
        let len = dx.hypot(dy);
        if len <= 1e-6 {
            continue;
        }
        let cross_next = (dx * (f64::from(p2.y) - f64::from(p1.y))
            - dy * (f64::from(p2.x) - f64::from(p1.x)))
        .abs();
        let cross_prev = prev_tangent
            .map(|(tx, ty)| (dx * ty - dy * tx).abs())
            .unwrap_or(0.0);

        let steps = if blend > 0.0 && (cross_next > 0.001 || cross_prev > 0.001) {
            ((len / 3.0).ceil() as usize).clamp(1, 256)
        } else {
            1
        };

        let raw_t0 = prev_tangent.unwrap_or((dx, dy));
        let t0_len = raw_t0.0.hypot(raw_t0.1).max(0.001);
        let t0_scale = (len / t0_len).min(1.0);
        let t0 = (raw_t0.0 * t0_scale, raw_t0.1 * t0_scale);

        let raw_t1 = (
            0.5 * (f64::from(p2.x) - f64::from(p0.x)),
            0.5 * (f64::from(p2.y) - f64::from(p0.y)),
        );
        let t1_len = raw_t1.0.hypot(raw_t1.1).max(0.001);
        let t1_scale = (len / t1_len).min(1.0);
        let t1 = (raw_t1.0 * t1_scale, raw_t1.1 * t1_scale);

        for k in 1..=steps {
            let u = k as f64 / steps as f64;
            let lx = f64::from(p0.x) + dx * u;
            let ly = f64::from(p0.y) + dy * u;
            if blend > 0.0 && steps > 1 {
                let u2 = u * u;
                let u3 = u2 * u;
                let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
                let h10 = u3 - 2.0 * u2 + u;
                let h01 = -2.0 * u3 + 3.0 * u2;
                let h11 = u3 - u2;
                let hx = h00 * f64::from(p0.x) + h10 * t0.0 + h01 * f64::from(p1.x) + h11 * t1.0;
                let hy = h00 * f64::from(p0.y) + h10 * t0.1 + h01 * f64::from(p1.y) + h11 * t1.1;
                out.push(Point {
                    x: (lx + (hx - lx) * blend) as f32,
                    y: (ly + (hy - ly) * blend) as f32,
                });
            } else {
                out.push(Point {
                    x: lx as f32,
                    y: ly as f32,
                });
            }
        }
        prev_tangent = Some(t1);
    }
    out
}

/// 35 ms exponential ink playback rate smoother.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkPacer {
    pub last_time: Option<f64>,
    pub rate: f64,
    pub advance: f64,
}

impl Default for InkPacer {
    fn default() -> Self {
        Self {
            last_time: None,
            rate: 1.0,
            advance: 0.0,
        }
    }
}

impl InkPacer {
    /// Advance playback by `dt <= 0.05 s`, exponentially smoothing `rate`
    /// toward `target_rate` with `tau = 0.035 s` and integrating trapezoidally.
    pub fn tick(&mut self, now: f64, target_rate: f64) -> f64 {
        let prev = self.last_time.unwrap_or(now);
        self.last_time = Some(now.max(prev));
        if now <= prev {
            self.advance = 0.0;
            return 0.0;
        }
        let dt = (now - prev).min(0.05);
        let target = target_rate.max(1.0);
        let next_rate = self.rate + (target - self.rate) * (1.0 - (-dt / 0.035).exp());
        let avg_rate = 0.5 * (self.rate + next_rate);
        self.rate = next_rate;
        self.advance = avg_rate * dt;
        self.advance
    }
}

// ---------------------------------------------------------------------------
// 5. PlatterPlacement collision-avoidance solver
// ---------------------------------------------------------------------------

/// Scale-aware layout metrics for overlay chrome and obstacle clearances.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayoutMetrics {
    pub horizontal_padding_min: f32,
    pub horizontal_padding_max: f32,
    pub vertical_padding_min: f32,
    pub vertical_padding_max: f32,
    pub obstacle_gap: f32,
    pub default_stroke_width: f32,
}

impl LayoutMetrics {
    pub fn for_scale(scale: f32) -> Self {
        Self {
            horizontal_padding_min: 12.0 * scale,
            horizontal_padding_max: 16.0 * scale,
            vertical_padding_min: 6.0 * scale,
            vertical_padding_max: 8.0 * scale,
            obstacle_gap: 12.0 * scale,
            default_stroke_width: 2.0 * scale,
        }
    }
}

fn rect_integral(r: Bounds) -> Bounds {
    let left = r.x.floor();
    let top = r.y.floor();
    let right = (r.x + r.width).ceil();
    let bottom = (r.y + r.height).ceil();
    Bounds {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

fn rect_inflate(r: Bounds, d: f32) -> Bounds {
    Bounds {
        x: r.x - d,
        y: r.y - d,
        width: (r.width + 2.0 * d).max(0.0),
        height: (r.height + 2.0 * d).max(0.0),
    }
}

fn rect_intersects(a: Bounds, b: Bounds) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && a.x < b.x + b.width
        && a.x + a.width > b.x
        && a.y < b.y + b.height
        && a.y + a.height > b.y
}

fn rect_contains(outer: Bounds, inner: Bounds) -> bool {
    inner.x >= outer.x - 1e-4
        && inner.y >= outer.y - 1e-4
        && inner.x + inner.width <= outer.x + outer.width + 1e-4
        && inner.y + inner.height <= outer.y + outer.height + 1e-4
}

fn rect_union(a: Bounds, b: Bounds) -> Bounds {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    Bounds {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

/// Exact 2D candidate grid search minimizing Euclidean displacement
/// from `desired` while staying inside `viewport` and clear of every `obstacle`.
fn search_free_rect_2d(desired: Bounds, obstacles: &[Bounds], viewport: Bounds) -> Option<Bounds> {
    if desired.width > viewport.width || desired.height > viewport.height {
        return None;
    }
    let obs: Vec<Bounds> = obstacles
        .iter()
        .copied()
        .filter(|o| o.width > 0.0 && o.height > 0.0)
        .map(rect_integral)
        .collect();

    let clamped_x = desired
        .x
        .max(viewport.x)
        .min(viewport.x + viewport.width - desired.width);
    let clamped_y = desired
        .y
        .max(viewport.y)
        .min(viewport.y + viewport.height - desired.height);
    let clamped = Bounds {
        x: clamped_x,
        y: clamped_y,
        width: desired.width,
        height: desired.height,
    };
    if !obs.iter().any(|&o| rect_intersects(clamped, o)) {
        return Some(clamped);
    }

    let mut xs = Vec::with_capacity(1 + obs.len() * 2);
    xs.push(clamped_x);
    let mut ys = Vec::with_capacity(1 + obs.len() * 2);
    ys.push(clamped_y);
    for &o in &obs {
        xs.push(o.x - desired.width);
        xs.push(o.x + o.width);
        ys.push(o.y - desired.height);
        ys.push(o.y + o.height);
    }

    let mut best: Option<(f64, Bounds)> = None;
    for &x in &xs {
        for &y in &ys {
            let cand = Bounds {
                x,
                y,
                width: desired.width,
                height: desired.height,
            };
            let dist =
                (f64::from(x) - f64::from(desired.x)).hypot(f64::from(y) - f64::from(desired.y));
            if best.is_some_and(|(best_d, _)| dist >= best_d) {
                continue;
            }
            if !rect_contains(viewport, cand) {
                continue;
            }
            if obs.iter().any(|&o| rect_intersects(cand, o)) {
                continue;
            }
            best = Some((dist, cand));
        }
    }
    best.map(|(_, rect)| rect)
}

/// Resolve non-overlapping platter positions clear of reserved host `obstacles`
/// (such as composer bars or toolbars) by `gap`.
///
/// Returns per-platter offsets `(dx, dy)` in top-left screen coordinates.
pub fn resolve_platter_offsets(
    platters: &[Bounds],
    obstacles: &[Bounds],
    viewport: Bounds,
    gap: f32,
) -> Vec<Point> {
    let mut offsets = vec![Point { x: 0.0, y: 0.0 }; platters.len()];
    if platters.is_empty() || obstacles.is_empty() {
        return offsets;
    }
    let gap = gap.max(0.0);
    let mut current: Vec<Bounds> = platters.to_vec();
    let inflated_obs: Vec<Bounds> = obstacles
        .iter()
        .copied()
        .filter(|o| o.width > 0.0 && o.height > 0.0)
        .map(|o| rect_integral(rect_inflate(o, gap)))
        .collect();
    if inflated_obs.is_empty() {
        return offsets;
    }

    for i in 0..current.len() {
        if offsets[i].x != 0.0 || offsets[i].y != 0.0 {
            continue;
        }
        let rect_i = current[i];
        if rect_i.width <= 0.0 || rect_i.height <= 0.0 {
            continue;
        }
        if !inflated_obs.iter().any(|&o| rect_intersects(rect_i, o)) {
            continue;
        }

        // Build connected cluster within `2 * gap`.
        let mut group = HashSet::new();
        let mut queue = VecDeque::new();
        group.insert(i);
        queue.push_back(i);
        let mut group_rect = rect_integral(rect_i);
        while let Some(u) = queue.pop_front() {
            let expanded = rect_inflate(current[u], 2.0 * gap);
            for (v, &rv) in current.iter().enumerate() {
                if group.contains(&v) || (offsets[v].x != 0.0 || offsets[v].y != 0.0) {
                    continue;
                }
                if rect_intersects(expanded, rv) {
                    group.insert(v);
                    queue.push_back(v);
                    group_rect = rect_union(group_rect, rect_integral(rv));
                }
            }
        }

        // Collect inflated non-group platters as secondary obstacles.
        let mut others: Vec<Bounds> = current
            .iter()
            .enumerate()
            .filter(|(idx, r)| !group.contains(idx) && r.width > 0.0 && r.height > 0.0)
            .map(|(_, &r)| rect_inflate(r, gap))
            .collect();

        // Step A: fast upward push above every intersecting obstacle sorted by bottom edge.
        let mut sorted_obs = inflated_obs.clone();
        sorted_obs.extend(others.iter().copied());
        sorted_obs.sort_by(|a, b| {
            (b.y + b.height)
                .partial_cmp(&(a.y + a.height))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut pushed = group_rect;
        for &o in &sorted_obs {
            if rect_intersects(pushed, o) {
                pushed.y = (o.y - pushed.height).floor();
            }
        }

        let placed = if rect_contains(viewport, pushed) {
            Some(pushed)
        } else {
            // Step B: 2D candidate grid search against inflated obstacles, then raw obstacles.
            let base = search_free_rect_2d(group_rect, &inflated_obs, viewport)
                .or_else(|| search_free_rect_2d(group_rect, obstacles, viewport));
            match base {
                Some(cand) if others.iter().any(|&o| rect_intersects(cand, o)) => {
                    // Take up to 12 nearest non-group platters.
                    let cx = f64::from(cand.x + cand.width * 0.5);
                    let cy = f64::from(cand.y + cand.height * 0.5);
                    others.sort_by(|a, b| {
                        let da = (f64::from(a.x + a.width * 0.5) - cx)
                            .hypot(f64::from(a.y + a.height * 0.5) - cy);
                        let db = (f64::from(b.x + b.width * 0.5) - cx)
                            .hypot(f64::from(b.y + b.height * 0.5) - cy);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let mut combined = inflated_obs.clone();
                    combined.extend(others.into_iter().take(12));
                    search_free_rect_2d(group_rect, &combined, viewport).or(Some(cand))
                }
                other => other,
            }
        };

        if let Some(target_rect) = placed {
            let dx = target_rect.x - group_rect.x;
            let dy = target_rect.y - group_rect.y;
            for &idx in &group {
                offsets[idx] = Point { x: dx, y: dy };
                current[idx].x += dx;
                current[idx].y += dy;
            }
        }
    }
    offsets
}

// ---------------------------------------------------------------------------
// 6. Semantic Desktop Typography Scale & 25-Color Light/Dark Palette
// ---------------------------------------------------------------------------

/// 11-level semantic desktop typography scale matching `DesktopDrawingTextStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    LargeTitle,
    Title1,
    Title2,
    Title3,
    Headline,
    #[default]
    Body,
    Callout,
    Subheadline,
    Footnote,
    Caption1,
    Caption2,
}

impl TextStyle {
    /// Exact `(font_size, line_height)` in logical pixels at `scale = 1.0`.
    pub const fn metrics_1x(self) -> (f32, f32) {
        match self {
            Self::LargeTitle => (26.0, 32.0),
            Self::Title1 => (22.0, 26.0),
            Self::Title2 => (17.0, 22.0),
            Self::Title3 => (15.0, 20.0),
            Self::Headline => (13.0, 16.0),
            Self::Body => (13.0, 16.0),
            Self::Callout => (12.0, 15.0),
            Self::Subheadline => (11.0, 14.0),
            Self::Footnote => (10.0, 13.0),
            Self::Caption1 => (10.0, 13.0),
            Self::Caption2 => (10.0, 13.0),
        }
    }

    pub fn scaled(self, scale: f32) -> (f32, f32) {
        let (fs, lh) = self.metrics_1x();
        (fs * scale, lh * scale)
    }

    pub const fn default_emphasized(self) -> bool {
        matches!(self, Self::Headline | Self::LargeTitle | Self::Title1)
    }
}

/// Resolve one of the 24 semantic/named desktop palette colors to `#RRGGBBAA`
/// (`accent` stays on `ThemeTokens` for backward compatibility, while `link`
/// carries the Fluent link accent `#60CDFFFF`/`#0067C0FF`).
pub fn resolve_skydive_color(name: &str, theme: Theme) -> Option<&'static str> {
    let dark = matches!(theme, Theme::Dark);
    Some(match name {
        "red" => "#FF3B30FF",
        "orange" => "#FF9500FF",
        "yellow" => "#FFCC00FF",
        "green" => "#34C759FF",
        "cyan" => "#32ADE6FF",
        "blue" => "#007AFFFF",
        "purple" => "#AF52DEFF",
        "pink" => "#FF2D55FF",
        "white" => "#FFFFFFFF",
        "black" => "#000000FF",
        "gray" => "#8E8E93FF",
        "primary" => {
            if dark {
                "#FFFFFFE6"
            } else {
                "#000000E4"
            }
        }
        "secondary" => {
            if dark {
                "#FFFFFFC5"
            } else {
                "#0000009E"
            }
        }
        "tertiary" => {
            if dark {
                "#FFFFFF8B"
            } else {
                "#00000072"
            }
        }
        "quaternary" => {
            if dark {
                "#FFFFFF5D"
            } else {
                "#0000005C"
            }
        }
        "primary_fill" => {
            if dark {
                "#FFFFFF33"
            } else {
                "#00000026"
            }
        }
        "secondary_fill" => {
            if dark {
                "#FFFFFF29"
            } else {
                "#0000001F"
            }
        }
        "tertiary_fill" => {
            if dark {
                "#FFFFFF1F"
            } else {
                "#00000017"
            }
        }
        "quaternary_fill" => {
            if dark {
                "#FFFFFF14"
            } else {
                "#0000000D"
            }
        }
        "link" => {
            if dark {
                "#60CDFFFF"
            } else {
                "#0067C0FF"
            }
        }
        "separator" => {
            if dark {
                "#FFFFFF1F"
            } else {
                "#00000017"
            }
        }
        "placeholder" => {
            if dark {
                "#FFFFFF8B"
            } else {
                "#00000072"
            }
        }
        "window_background" => {
            if dark {
                "#242424FF"
            } else {
                "#FAFAFAFF"
            }
        }
        "clear" => "#00000000",
        _ => return None,
    })
}
