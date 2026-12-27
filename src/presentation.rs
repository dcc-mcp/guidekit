use crate::key;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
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
        if !p0.x.is_finite() || !p0.y.is_finite() || !p1.x.is_finite() || !p1.y.is_finite() {
            return None;
        }
        let right_val = self.right();
        let bottom_val = self.bottom();
        if (p0.x < self.x && p1.x < self.x)
            || (p0.x > right_val && p1.x > right_val)
            || (p0.y < self.y && p1.y < self.y)
            || (p0.y > bottom_val && p1.y > bottom_val)
        {
            return None;
        }
        if self.contains_point(p0) && self.contains_point(p1) {
            return Some((p0, p1));
        }

        const EDGE_LEFT: u8 = 1 << 0;
        const EDGE_RIGHT: u8 = 1 << 1;
        const EDGE_TOP: u8 = 1 << 2;
        const EDGE_BOTTOM: u8 = 1 << 3;

        let p0x = Dyadic::from_f32(p0.x);
        let p0y = Dyadic::from_f32(p0.y);
        let dx = Dyadic::from_f32(p1.x).sub(&p0x);
        let dy = Dyadic::from_f32(p1.y).sub(&p0y);
        let left = Dyadic::from_f32(self.x);
        let top = Dyadic::from_f32(self.y);
        let right = Dyadic::from_f32(right_val);
        let bottom = Dyadic::from_f32(bottom_val);

        let mut t0_num = Dyadic::zero();
        let mut t0_den = Dyadic::one();
        let mut t1_num = Dyadic::one();
        let mut t1_den = Dyadic::one();
        let mut e0 = 0_u8;
        let mut e1 = 0_u8;

        let checks = [
            (dx.negated(), p0x.sub(&left), EDGE_LEFT),
            (dx.clone(), right.sub(&p0x), EDGE_RIGHT),
            (dy.negated(), p0y.sub(&top), EDGE_TOP),
            (dy.clone(), bottom.sub(&p0y), EDGE_BOTTOM),
        ];
        for (p, q, edge) in checks {
            if p.is_zero() {
                if q.is_neg() {
                    return None;
                }
            } else if p.is_neg() {
                let r_num = q.negated();
                let r_den = p.negated();
                if r_num.mul(&t1_den).cmp_val(&t1_num.mul(&r_den)) == Ordering::Greater {
                    return None;
                }
                match r_num.mul(&t0_den).cmp_val(&t0_num.mul(&r_den)) {
                    Ordering::Greater => {
                        t0_num = r_num;
                        t0_den = r_den;
                        e0 = edge;
                    }
                    Ordering::Equal => {
                        e0 |= edge;
                    }
                    Ordering::Less => {}
                }
            } else {
                let r_num = q;
                let r_den = p;
                if r_num.mul(&t0_den).cmp_val(&t0_num.mul(&r_den)) == Ordering::Less {
                    return None;
                }
                match r_num.mul(&t1_den).cmp_val(&t1_num.mul(&r_den)) {
                    Ordering::Less => {
                        t1_num = r_num;
                        t1_den = r_den;
                        e1 = edge;
                    }
                    Ordering::Equal => {
                        e1 |= edge;
                    }
                    Ordering::Greater => {}
                }
            }
        }

        let endpoint = |num: &Dyadic, den: &Dyadic, edges: u8| {
            if num.is_zero() {
                return p0;
            }
            if num.cmp_val(den) == Ordering::Equal {
                return p1;
            }
            let x = if edges & EDGE_LEFT != 0 {
                self.x
            } else if edges & EDGE_RIGHT != 0 {
                right_val
            } else {
                Dyadic::div_to_f32(&p0x.mul(den).add(&dx.mul(num)), den)
            };
            let y = if edges & EDGE_TOP != 0 {
                self.y
            } else if edges & EDGE_BOTTOM != 0 {
                bottom_val
            } else {
                Dyadic::div_to_f32(&p0y.mul(den).add(&dy.mul(num)), den)
            };
            self.clip_point(Point { x, y })
        };
        Some((
            endpoint(&t0_num, &t0_den, e0),
            endpoint(&t1_num, &t1_den, e1),
        ))
    }
}

/// Exact signed dyadic floating-point number: `(-1)^neg * mag * 2^exp`,
/// with little-endian `u64` limbs and no leading zero limbs.
#[derive(Debug, Clone)]
struct Dyadic {
    neg: bool,
    mag: Vec<u64>,
    exp: i32,
}

impl Dyadic {
    fn zero() -> Self {
        Self {
            neg: false,
            mag: Vec::new(),
            exp: 0,
        }
    }

    fn one() -> Self {
        Self {
            neg: false,
            mag: vec![1],
            exp: 0,
        }
    }

    fn from_f32(v: f32) -> Self {
        debug_assert!(v.is_finite());
        let bits = v.to_bits();
        let neg = (bits >> 31) != 0;
        let exp_bits = ((bits >> 23) & 0xff) as i32;
        let frac = bits & 0x7f_ffff;
        if exp_bits == 0 && frac == 0 {
            return Self::zero();
        }
        let (mant, exp) = if exp_bits == 0 {
            (u64::from(frac), -149)
        } else {
            (u64::from((1 << 23) | frac), exp_bits - 127 - 23)
        };
        Self {
            neg,
            mag: vec![mant],
            exp,
        }
    }

    fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }

    fn is_neg(&self) -> bool {
        self.neg && !self.is_zero()
    }

    fn negated(&self) -> Self {
        if self.is_zero() {
            Self::zero()
        } else {
            Self {
                neg: !self.neg,
                mag: self.mag.clone(),
                exp: self.exp,
            }
        }
    }

    fn normalize(mut self) -> Self {
        while self.mag.last() == Some(&0) {
            self.mag.pop();
        }
        if self.mag.is_empty() {
            self.neg = false;
            self.exp = 0;
        }
        self
    }

    fn add(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        let target_exp = self.exp.min(other.exp);
        let a = mag_shl(&self.mag, (self.exp - target_exp) as usize);
        let b = mag_shl(&other.mag, (other.exp - target_exp) as usize);
        let (neg, mag) = if self.neg == other.neg {
            (self.neg, mag_add(&a, &b))
        } else {
            match mag_cmp(&a, &b) {
                Ordering::Equal => return Self::zero(),
                Ordering::Greater => (self.neg, mag_sub(&a, &b)),
                Ordering::Less => (other.neg, mag_sub(&b, &a)),
            }
        };
        Self {
            neg,
            mag,
            exp: target_exp,
        }
        .normalize()
    }

    fn sub(&self, other: &Self) -> Self {
        self.add(&other.negated())
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![0_u64; self.mag.len() + other.mag.len()];
        for (i, &a) in self.mag.iter().enumerate() {
            let mut carry = 0_u128;
            for (j, &b) in other.mag.iter().enumerate() {
                let prod = u128::from(a) * u128::from(b) + u128::from(out[i + j]) + carry;
                out[i + j] = prod as u64;
                carry = prod >> 64;
            }
            if carry != 0 {
                out[i + other.mag.len()] = carry as u64;
            }
        }
        Self {
            neg: self.neg != other.neg,
            mag: out,
            exp: self.exp + other.exp,
        }
        .normalize()
    }

    fn cmp_val(&self, other: &Self) -> Ordering {
        match (self.is_neg(), other.is_neg()) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        if self.is_zero() && other.is_zero() {
            return Ordering::Equal;
        }
        if self.is_zero() {
            return if other.is_neg() {
                Ordering::Greater
            } else {
                Ordering::Less
            };
        }
        if other.is_zero() {
            return if self.is_neg() {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let target_exp = self.exp.min(other.exp);
        let a = mag_shl(&self.mag, (self.exp - target_exp) as usize);
        let b = mag_shl(&other.mag, (other.exp - target_exp) as usize);
        let ord = mag_cmp(&a, &b);
        if self.neg {
            ord.reverse()
        } else {
            ord
        }
    }

    fn to_f32(&self) -> f32 {
        Self::div_to_f32(self, &Self::one())
    }

    /// Exact IEEE 754 round-to-nearest-even `f32` quotient `num / den`.
    /// Caller guarantees `den` is non-zero.
    fn div_to_f32(num: &Self, den: &Self) -> f32 {
        debug_assert!(!den.is_zero());
        if num.is_zero() {
            return 0.0;
        }
        let neg = num.neg != den.neg;
        let sign = if neg { 1_u32 << 31 } else { 0 };
        let exp_diff = num.exp - den.exp;
        let n_bits = mag_bit_len(&num.mag) as i32;
        let d_bits = mag_bit_len(&den.mag) as i32;
        let mut e = n_bits - d_bits + exp_diff;
        let cmp = if n_bits >= d_bits {
            mag_cmp(&num.mag, &mag_shl(&den.mag, (n_bits - d_bits) as usize))
        } else {
            mag_cmp(&mag_shl(&num.mag, (d_bits - n_bits) as usize), &den.mag)
        };
        if cmp == Ordering::Less {
            e -= 1;
        }
        if e > 127 {
            return if neg {
                f32::NEG_INFINITY
            } else {
                f32::INFINITY
            };
        }
        if e < -150 {
            return if neg { -0.0 } else { 0.0 };
        }
        let mut lsb_exp = if e >= -126 { e - 23 } else { -149 };
        let q_exp = lsb_exp - exp_diff;
        let (a, b) = if q_exp <= 0 {
            (mag_shl(&num.mag, (-q_exp) as usize), den.mag.clone())
        } else {
            (num.mag.clone(), mag_shl(&den.mag, q_exp as usize))
        };
        let (mut quot, rem) = mag_div_small(&a, &b);
        let twice_rem = mag_shl(&rem, 1);
        match mag_cmp(&twice_rem, &b) {
            Ordering::Greater => quot += 1,
            Ordering::Equal if quot & 1 == 1 => quot += 1,
            _ => {}
        }
        if quot == 0 {
            return if neg { -0.0 } else { 0.0 };
        }
        if lsb_exp == -149 && quot < (1 << 23) {
            return f32::from_bits(sign | (quot as u32));
        }
        if lsb_exp == -149 && quot == (1 << 23) {
            return f32::from_bits(sign | (1 << 23));
        }
        if quot == (1 << 24) {
            quot >>= 1;
            lsb_exp += 1;
        }
        let biased_exp = lsb_exp + 23 + 127;
        if biased_exp >= 255 {
            return if neg {
                f32::NEG_INFINITY
            } else {
                f32::INFINITY
            };
        }
        f32::from_bits(sign | ((biased_exp as u32) << 23) | ((quot as u32) & 0x7f_ffff))
    }
}

fn mag_trim(mut v: Vec<u64>) -> Vec<u64> {
    while v.last() == Some(&0) {
        v.pop();
    }
    v
}

fn mag_bit_len(v: &[u64]) -> usize {
    match v.last() {
        Some(&top) if top != 0 => (v.len() - 1) * 64 + (64 - top.leading_zeros() as usize),
        _ => 0,
    }
}

fn mag_shl(v: &[u64], bits: usize) -> Vec<u64> {
    if v.is_empty() || bits == 0 {
        return v.to_vec();
    }
    let word_shift = bits / 64;
    let bit_shift = bits % 64;
    let mut out = vec![0_u64; word_shift + v.len() + usize::from(bit_shift != 0)];
    if bit_shift == 0 {
        out[word_shift..word_shift + v.len()].copy_from_slice(v);
    } else {
        let mut carry = 0_u64;
        for (i, &w) in v.iter().enumerate() {
            out[word_shift + i] = (w << bit_shift) | carry;
            carry = w >> (64 - bit_shift);
        }
        out[word_shift + v.len()] = carry;
    }
    mag_trim(out)
}

fn mag_cmp(a: &[u64], b: &[u64]) -> Ordering {
    match a.len().cmp(&b.len()) {
        Ordering::Equal => {
            for (x, y) in a.iter().rev().zip(b.iter().rev()) {
                match x.cmp(y) {
                    Ordering::Equal => continue,
                    non_eq => return non_eq,
                }
            }
            Ordering::Equal
        }
        non_eq => non_eq,
    }
}

fn mag_add(a: &[u64], b: &[u64]) -> Vec<u64> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n + 1);
    let mut carry = 0_u128;
    for i in 0..n {
        let av = u128::from(a.get(i).copied().unwrap_or(0));
        let bv = u128::from(b.get(i).copied().unwrap_or(0));
        let sum = av + bv + carry;
        out.push(sum as u64);
        carry = sum >> 64;
    }
    if carry != 0 {
        out.push(carry as u64);
    }
    mag_trim(out)
}

fn mag_sub(a: &[u64], b: &[u64]) -> Vec<u64> {
    debug_assert!(mag_cmp(a, b) != Ordering::Less);
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0_u128;
    for (i, &av_u64) in a.iter().enumerate() {
        let av = u128::from(av_u64);
        let bv = u128::from(b.get(i).copied().unwrap_or(0)) + borrow;
        if av >= bv {
            out.push((av - bv) as u64);
            borrow = 0;
        } else {
            out.push(((1_u128 << 64) + av - bv) as u64);
            borrow = 1;
        }
    }
    mag_trim(out)
}

/// Binary long division returning `(quotient, remainder)` where `a / b < 2^25`.
fn mag_div_small(a: &[u64], b: &[u64]) -> (u64, Vec<u64>) {
    let a_bits = mag_bit_len(a);
    let b_bits = mag_bit_len(b);
    if a_bits < b_bits {
        return (0, a.to_vec());
    }
    let mut rem = a.to_vec();
    let mut quot = 0_u64;
    for shift in (0..=(a_bits - b_bits)).rev() {
        let shifted = mag_shl(b, shift);
        if mag_cmp(&rem, &shifted) != Ordering::Less {
            rem = mag_sub(&rem, &shifted);
            quot |= 1_u64 << shift;
        }
    }
    (quot, rem)
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    if t == 0.0 || a == b {
        return a;
    }
    if t == 1.0 {
        return b;
    }
    if !a.is_finite() || !b.is_finite() || !t.is_finite() {
        return f32::NAN;
    }
    let td = Dyadic::from_f32(t);
    let one_minus_t = Dyadic::one().sub(&td);
    Dyadic::from_f32(a)
        .mul(&one_minus_t)
        .add(&Dyadic::from_f32(b).mul(&td))
        .to_f32()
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
                    let raw_ghost = Point {
                        x: lerp_f32(fp.x, tp.x, *progress),
                        y: lerp_f32(fp.y, tp.y, *progress),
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
