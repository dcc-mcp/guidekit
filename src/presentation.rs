use crate::key;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const PRESENTATION_VERSION: u32 = 1;
pub const PRESENTATION_PROFILE_VERSION: u32 = 1;
pub const HANDWRITING_FONT_STACK: &str =
    "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif";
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

    pub(crate) fn contains_point(&self, p: Point) -> bool {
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

fn default_opacity() -> f32 {
    1.0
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StrokeCap {
    Butt,
    #[default]
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StrokeJoin {
    Bevel,
    Miter,
    #[default]
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextFont {
    Handwriting,
    #[default]
    System,
}

impl TextFont {
    fn family(self, tokens: &ThemeTokens) -> &str {
        match self {
            Self::Handwriting => &tokens.heading_font,
            Self::System => &tokens.body_font,
        }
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
    /// A screen-space drawing polyline. Points are in `surface.clip` coordinates
    /// and are clipped before they reach a host overlay.
    Polyline { id: String, points: Vec<Point> },
    /// A screen-space brush stroke with optional visual style.
    Brush {
        id: String,
        points: Vec<Point>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_opacity")]
        opacity: f32,
        #[serde(default)]
        cap: StrokeCap,
        #[serde(default)]
        join: StrokeJoin,
    },
    /// Text placed at a screen-space point. `handwriting` is useful for short notes.
    Text {
        id: String,
        position: Point,
        text: String,
        #[serde(default)]
        font: TextFont,
        #[serde(default)]
        font_size: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        max_width: Option<f32>,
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
            | Mark::Polyline { id, .. }
            | Mark::Brush { id, .. }
            | Mark::Text { id, .. }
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

/// Optional, versioned semantic styling profile supplied by a product adapter.
/// Only plain font family lists and `#RRGGBB` / `#RRGGBBAA` hex colors are accepted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationProfile {
    #[serde(default = "default_profile_version")]
    pub version: u32,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub note_bg: Option<String>,
    #[serde(default)]
    pub note_fg: Option<String>,
    #[serde(default)]
    pub ghost_pointer: Option<String>,
    #[serde(default)]
    pub heading_font: Option<String>,
    #[serde(default)]
    pub body_font: Option<String>,
}

fn default_profile_version() -> u32 {
    PRESENTATION_PROFILE_VERSION
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub id: String,
    pub clip: Bounds,
    pub scale: f32,
    pub theme: Theme,
    /// Logical surface coordinates are mapped to native pixels by the host
    /// with this display scale. Existing requests default to 1.0.
    #[serde(default = "default_device_pixel_ratio")]
    pub device_pixel_ratio: f32,
    /// Optional product styling profile overriding the neutral fallback tokens.
    #[serde(default)]
    pub profile: Option<PresentationProfile>,
}

fn default_device_pixel_ratio() -> f32 {
    1.0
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
    pub stroke: String,
    pub accent: String,
    pub note_bg: String,
    pub note_fg: String,
    pub ghost_pointer: String,
    pub heading_font: String,
    pub body_font: String,
}

impl ThemeTokens {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self {
                theme,
                stroke: "#1F2937".into(),
                accent: "#2563EB".into(),
                note_bg: "#FFFFFF".into(),
                note_fg: "#1F2937".into(),
                ghost_pointer: "#0284C7".into(),
                heading_font: HANDWRITING_FONT_STACK.into(),
                body_font: SYSTEM_FONT_STACK.into(),
            },
            Theme::Dark => Self {
                theme,
                stroke: "#F3F4F6".into(),
                accent: "#60A5FA".into(),
                note_bg: "#111827".into(),
                note_fg: "#F3F4F6".into(),
                ghost_pointer: "#38BDF8".into(),
                heading_font: HANDWRITING_FONT_STACK.into(),
                body_font: SYSTEM_FONT_STACK.into(),
            },
        }
    }

    pub fn with_profile(theme: Theme, profile: Option<&PresentationProfile>) -> Self {
        let mut tokens = Self::for_theme(theme);
        if let Some(profile) = profile {
            if let Some(value) = &profile.stroke {
                tokens.stroke = value.clone();
            }
            if let Some(value) = &profile.accent {
                tokens.accent = value.clone();
            }
            if let Some(value) = &profile.note_bg {
                tokens.note_bg = value.clone();
            }
            if let Some(value) = &profile.note_fg {
                tokens.note_fg = value.clone();
            }
            if let Some(value) = &profile.ghost_pointer {
                tokens.ghost_pointer = value.clone();
            }
            if let Some(value) = &profile.heading_font {
                tokens.heading_font = value.clone();
            }
            if let Some(value) = &profile.body_font {
                tokens.body_font = value.clone();
            }
        }
        tokens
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
        heading_font: String,
        body: String,
        body_font: String,
    },
    Freehand {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
    },
    Polyline {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
    },
    Brush {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
        stroke_color: String,
        opacity: f32,
        cap: StrokeCap,
        join: StrokeJoin,
    },
    Text {
        id: String,
        position: Point,
        text: String,
        font: TextFont,
        font_family: String,
        font_size: f32,
        color: String,
        max_width: Option<f32>,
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
    #[serde(skip_serializing_if = "is_one")]
    pub device_pixel_ratio: f32,
    pub input_passthrough: bool,
    pub generation: u64,
    pub cancel_reason: Option<CancelReason>,
    pub tokens: ThemeTokens,
    pub items: Vec<RenderedMark>,
    pub hidden_anchors: Vec<String>,
}

fn is_one(value: &f32) -> bool {
    (*value - 1.0).abs() < f32::EPSILON
}

fn is_finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn valid_hex_color(value: &str) -> bool {
    (value.len() == 7 || value.len() == 9)
        && value.starts_with('#')
        && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_color(value: &str) -> bool {
    matches!(
        value,
        "stroke" | "accent" | "note_bg" | "note_fg" | "ghost_pointer"
    ) || valid_hex_color(value)
}

fn valid_font_family_list(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return false;
    }
    for raw_entry in trimmed.split(',') {
        let entry = raw_entry.trim();
        if entry.is_empty() {
            return false;
        }
        let inner = if let Some(rest) = entry.strip_prefix('"') {
            match rest.strip_suffix('"') {
                Some(unquoted) if !unquoted.is_empty() => unquoted,
                _ => return false,
            }
        } else {
            entry
        };
        if inner
            .chars()
            .any(|c| c.is_control() || !(c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')))
        {
            return false;
        }
    }
    true
}

fn validate_profile(profile: &PresentationProfile) -> Result<(), String> {
    if profile.version != PRESENTATION_PROFILE_VERSION {
        return Err(format!(
            "unsupported presentation profile version: {}",
            profile.version
        ));
    }
    for (name, color) in [
        ("stroke", &profile.stroke),
        ("accent", &profile.accent),
        ("note_bg", &profile.note_bg),
        ("note_fg", &profile.note_fg),
        ("ghost_pointer", &profile.ghost_pointer),
    ] {
        if let Some(value) = color {
            if !valid_hex_color(value) {
                return Err(format!(
                    "invalid profile color {name}: expected #RRGGBB or #RRGGBBAA"
                ));
            }
        }
    }
    for (name, font) in [
        ("heading_font", &profile.heading_font),
        ("body_font", &profile.body_font),
    ] {
        if let Some(value) = font {
            if !valid_font_family_list(value) {
                return Err(format!(
                    "invalid profile font {name}: expected plain font family names"
                ));
            }
        }
    }
    Ok(())
}

fn resolve_color(value: Option<&str>, tokens: &ThemeTokens) -> String {
    match value {
        Some("stroke") | None => tokens.stroke.to_string(),
        Some("accent") => tokens.accent.to_string(),
        Some("note_bg") => tokens.note_bg.to_string(),
        Some("note_fg") => tokens.note_fg.to_string(),
        Some("ghost_pointer") => tokens.ghost_pointer.to_string(),
        Some(value) => value.to_string(),
    }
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
        RenderedMark::Polyline {
            segments,
            stroke_width,
            ..
        } => stroke_width.is_finite() && segments.iter().flatten().all(|p| is_finite_point(*p)),
        RenderedMark::Brush {
            segments,
            stroke_width,
            opacity,
            ..
        } => {
            stroke_width.is_finite()
                && opacity.is_finite()
                && (0.0..=1.0).contains(opacity)
                && segments.iter().flatten().all(|p| is_finite_point(*p))
        }
        RenderedMark::Text {
            position,
            font_size,
            max_width,
            ..
        } => {
            is_finite_point(*position)
                && font_size.is_finite()
                && max_width.is_none_or(|width| width.is_finite())
        }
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

fn clip_polyline(points: &[Point], clip: Bounds) -> Vec<Vec<Point>> {
    if points.len() == 1 {
        if clip.contains_point(points[0]) {
            return vec![vec![points[0]]];
        }
        return Vec::new();
    }

    let mut segments: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for pair in points.windows(2) {
        if let Some((a, b)) = clip.clip_segment(pair[0], pair[1]) {
            if current.last().copied() == Some(a) {
                if current.last().copied() != Some(b) {
                    current.push(b);
                }
            } else {
                if !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
                current.push(a);
                if b != a {
                    current.push(b);
                }
            }
        } else if !current.is_empty() {
            segments.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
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
            Mark::Polyline { points, .. } => {
                if points.is_empty() || points.len() > 256 {
                    return Err(format!("invalid polyline points: {}", mark.id()));
                }
                if !points.iter().all(|p| is_finite_point(*p)) {
                    return Err(format!("non-finite polyline point: {}", mark.id()));
                }
            }
            Mark::Brush {
                points,
                width,
                color,
                opacity,
                ..
            } => {
                if points.is_empty() || points.len() > 256 {
                    return Err(format!("invalid brush points: {}", mark.id()));
                }
                if !points.iter().all(|p| is_finite_point(*p)) {
                    return Err(format!("non-finite brush point: {}", mark.id()));
                }
                if let Some(width) = width {
                    if !width.is_finite() || !(0.0..=256.0).contains(width) || *width == 0.0 {
                        return Err(format!("invalid brush width: {}", mark.id()));
                    }
                }
                if let Some(color) = color {
                    if !valid_color(color) {
                        return Err(format!("invalid brush color: {}", mark.id()));
                    }
                }
                if !opacity.is_finite() || !(0.0..=1.0).contains(opacity) {
                    return Err(format!("invalid brush opacity: {}", mark.id()));
                }
            }
            Mark::Text {
                position,
                text,
                font_size,
                color,
                max_width,
                ..
            } => {
                if !is_finite_point(*position) || text.trim().is_empty() || text.len() > 4096 {
                    return Err(format!("invalid screen text: {}", mark.id()));
                }
                if let Some(font_size) = font_size {
                    if !font_size.is_finite()
                        || !(1.0..=256.0).contains(font_size)
                        || *font_size == 0.0
                    {
                        return Err(format!("invalid text font size: {}", mark.id()));
                    }
                }
                if let Some(color) = color {
                    if !valid_color(color) {
                        return Err(format!("invalid text color: {}", mark.id()));
                    }
                }
                if let Some(max_width) = max_width {
                    if !max_width.is_finite()
                        || !(1.0..=4096.0).contains(max_width)
                        || *max_width == 0.0
                    {
                        return Err(format!("invalid text max_width: {}", mark.id()));
                    }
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

pub(crate) fn validate_surface(surface: &Surface) -> Result<(), String> {
    if !key(&surface.id)
        || !surface.clip.is_valid()
        || !validate_scale(surface.scale)
        || !surface.device_pixel_ratio.is_finite()
        || !(0.25..=8.0).contains(&surface.device_pixel_ratio)
    {
        return Err(
            "invalid surface id, clip bounds, scale or device_pixel_ratio (expected scale 1.0, 1.5 or 2.0 and device_pixel_ratio 0.25..=8.0)".into(),
        );
    }
    if let Some(profile) = &surface.profile {
        validate_profile(profile)?;
    }
    Ok(())
}

/// The old presentation API treats current_generation as an inclusive floor.
/// The agent API treats it as the last applied revision, including a clear.
#[derive(Clone, Copy)]
pub(crate) enum GenerationPolicy {
    PresentationV1,
    AgentMarkV1,
}

#[derive(Clone, Copy)]
pub(crate) enum FrameAction {
    Render,
    Stale(u64),
    Clear(u64, CancelReason),
}

impl GenerationPolicy {
    pub(crate) fn decide(
        self,
        generation: u64,
        current: Option<u64>,
        cancel: Option<CancelReason>,
    ) -> Result<FrameAction, String> {
        if let Some(reason) = cancel {
            if let Some(last) = current {
                if matches!(self, Self::PresentationV1) && generation < last {
                    return Ok(FrameAction::Stale(last));
                }
            }
            let next = generation
                .max(current.unwrap_or(generation))
                .saturating_add(1);
            return Ok(FrameAction::Clear(next, reason));
        }
        if generation == u64::MAX {
            return Err(
                "generation exhausted: u64::MAX is reserved for cancellation cleanup".into(),
            );
        }
        if let Some(last) = current {
            if generation < last || (generation == last && matches!(self, Self::AgentMarkV1)) {
                return Ok(FrameAction::Stale(last));
            }
        }
        Ok(FrameAction::Render)
    }
}

pub fn render_frame(req: &RenderRequest) -> Result<RenderFrame, String> {
    let action = GenerationPolicy::PresentationV1.decide(
        req.generation,
        req.current_generation,
        req.cancel_reason,
    )?;
    render_decided(req, action)
}

pub(crate) fn render_decided(
    req: &RenderRequest,
    action: FrameAction,
) -> Result<RenderFrame, String> {
    let tokens = ThemeTokens::with_profile(req.surface.theme, req.surface.profile.as_ref());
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
        device_pixel_ratio: req.surface.device_pixel_ratio,
        input_passthrough: true,
        generation,
        cancel_reason,
        tokens: tokens.clone(),
        items: Vec::new(),
        hidden_anchors: Vec::new(),
    };

    match action {
        FrameAction::Stale(last) => return Ok(empty_frame(FrameStatus::Stale, last, None)),
        FrameAction::Clear(next, reason) => {
            return Ok(empty_frame(FrameStatus::Cleared, next, Some(reason)))
        }
        FrameAction::Render => {}
    }

    validate_contract(&req.contract)?;
    validate_surface(&req.surface)?;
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
                        heading_font: tokens.heading_font.clone(),
                        body: body.clone(),
                        body_font: tokens.body_font.clone(),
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
                    let segments = clip_polyline(&abs_points, clip);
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
            Mark::Polyline { id, points } => {
                let segments = clip_polyline(points, clip);
                if !segments.is_empty() {
                    items.push(RenderedMark::Polyline {
                        id: id.clone(),
                        segments,
                        stroke_width: base_stroke,
                    });
                }
            }
            Mark::Brush {
                id,
                points,
                width,
                color,
                opacity,
                cap,
                join,
            } => {
                let segments = clip_polyline(points, clip);
                if !segments.is_empty() {
                    items.push(RenderedMark::Brush {
                        id: id.clone(),
                        segments,
                        stroke_width: width.unwrap_or(base_stroke),
                        stroke_color: resolve_color(color.as_deref(), &tokens),
                        opacity: *opacity,
                        cap: *cap,
                        join: *join,
                    });
                }
            }
            Mark::Text {
                id,
                position,
                text,
                font,
                font_size,
                color,
                max_width,
            } => {
                if clip.contains_point(*position) {
                    items.push(RenderedMark::Text {
                        id: id.clone(),
                        position: *position,
                        text: text.clone(),
                        font: *font,
                        font_family: font.family(&tokens).to_string(),
                        font_size: font_size.unwrap_or(16.0 * req.surface.scale),
                        color: resolve_color(color.as_deref(), &tokens),
                        max_width: *max_width,
                    });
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
        device_pixel_ratio: req.surface.device_pixel_ratio,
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
