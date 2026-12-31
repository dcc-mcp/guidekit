use crate::catalog::{COLOR_TOKENS, LIMITS, SUPPORTED_SCALES};
use crate::ink::{self, InkPen, InkScribe, InkStroke, InkStyle};
use crate::key;
use crate::physics::{self, LayoutMetrics, PointerSpeedPreset, TextStyle};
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
        // Ordinary UI coordinates fit an exact 2^-32 fixed-point grid, so a
        // stack-only i128 Liang-Barsky gives the same bits as the bignum path.
        if let Some(result) = self.clip_segment_fixed(p0, p1) {
            return result;
        }
        self.clip_segment_exact(p0, p1)
    }

    /// Fixed-point twin of [`Bounds::clip_segment_exact`]. Returns `None` when an
    /// input is not exactly representable, so the caller can fall back.
    fn clip_segment_fixed(&self, p0: Point, p1: Point) -> Option<Option<(Point, Point)>> {
        let right_val = self.right();
        let bottom_val = self.bottom();
        let p0x = Fixed::from_f32(p0.x)?;
        let p0y = Fixed::from_f32(p0.y)?;
        let p1x = Fixed::from_f32(p1.x)?;
        let p1y = Fixed::from_f32(p1.y)?;
        let left = Fixed::from_f32(self.x)?;
        let top = Fixed::from_f32(self.y)?;
        let right = Fixed::from_f32(right_val)?;
        let bottom = Fixed::from_f32(bottom_val)?;
        // Every operand is below 2^62, so differences stay below 2^63 and each
        // product of two differences stays below 2^126: no i128 overflow.
        let dx = p1x - p0x;
        let dy = p1y - p0y;

        let (mut t0_num, mut t0_den, mut t1_num, mut t1_den) = (0_i128, 1_i128, 1_i128, 1_i128);
        let (mut e0, mut e1) = (0_u8, 0_u8);
        let checks = [
            (-dx, p0x - left, EDGE_LEFT),
            (dx, right - p0x, EDGE_RIGHT),
            (-dy, p0y - top, EDGE_TOP),
            (dy, bottom - p0y, EDGE_BOTTOM),
        ];
        for (p, q, edge) in checks {
            if p == 0 {
                if q < 0 {
                    return Some(None);
                }
                continue;
            }
            // Keep denominators positive so cross-multiplication preserves order.
            let (r_num, r_den) = if p < 0 { (-q, -p) } else { (q, p) };
            if p < 0 {
                if r_num * t1_den > t1_num * r_den {
                    return Some(None);
                }
                match (r_num * t0_den).cmp(&(t0_num * r_den)) {
                    Ordering::Greater => {
                        (t0_num, t0_den, e0) = (r_num, r_den, edge);
                    }
                    Ordering::Equal => e0 |= edge,
                    Ordering::Less => {}
                }
            } else {
                if r_num * t0_den < t0_num * r_den {
                    return Some(None);
                }
                match (r_num * t1_den).cmp(&(t1_num * r_den)) {
                    Ordering::Less => {
                        (t1_num, t1_den, e1) = (r_num, r_den, edge);
                    }
                    Ordering::Equal => e1 |= edge,
                    Ordering::Greater => {}
                }
            }
        }

        let endpoint = |num: i128, den: i128, edges: u8| {
            if num == 0 {
                return p0;
            }
            if num == den {
                return p1;
            }
            // |num| <= den < 2^63 and the origins are below 2^62, so each
            // numerator stays below 2^125 + 2^126.
            let x = if edges & EDGE_LEFT != 0 {
                self.x
            } else if edges & EDGE_RIGHT != 0 {
                right_val
            } else {
                Fixed::ratio_to_f32(p0x * den + dx * num, den, Fixed::FRAC_BITS)
            };
            let y = if edges & EDGE_TOP != 0 {
                self.y
            } else if edges & EDGE_BOTTOM != 0 {
                bottom_val
            } else {
                Fixed::ratio_to_f32(p0y * den + dy * num, den, Fixed::FRAC_BITS)
            };
            self.clip_point(Point { x, y })
        };
        Some(Some((
            endpoint(t0_num, t0_den, e0),
            endpoint(t1_num, t1_den, e1),
        )))
    }

    /// Arbitrary-precision Liang-Barsky for finite coordinates of any magnitude.
    fn clip_segment_exact(&self, p0: Point, p1: Point) -> Option<(Point, Point)> {
        let right_val = self.right();
        let bottom_val = self.bottom();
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

const EDGE_LEFT: u8 = 1 << 0;
const EDGE_RIGHT: u8 = 1 << 1;
const EDGE_TOP: u8 = 1 << 2;
const EDGE_BOTTOM: u8 = 1 << 3;

/// Exact fixed-point helpers on a `2^-FRAC_BITS` grid, stored in `i128`.
struct Fixed;

impl Fixed {
    const FRAC_BITS: i32 = 32;
    /// Exclusive magnitude bound of a converted operand.
    const LIMIT: f64 = (1_u64 << 62) as f64;

    /// Exact conversion, or `None` when the value is off-grid or too large.
    fn from_f32(v: f32) -> Option<i128> {
        // f32 -> f64 and power-of-two scaling are both exact in f64.
        let scaled = f64::from(v) * (1_u64 << Self::FRAC_BITS) as f64;
        (scaled.is_finite() && scaled.fract() == 0.0 && scaled.abs() < Self::LIMIT)
            .then_some(scaled as i128)
    }

    /// Round-to-nearest-even `f32` value of `num / (den * 2^shift)`. Requires
    /// `den > 0` and a normal, finite result, which holds for every caller:
    /// quotients of on-grid operands lie between 2^-95 and 2^62.
    fn ratio_to_f32(num: i128, den: i128, shift: i32) -> f32 {
        debug_assert!(den > 0);
        if num == 0 {
            return 0.0;
        }
        let sign = if num < 0 { 1_u32 << 31 } else { 0 };
        let a = num.unsigned_abs();
        let d = den as u128;
        // Choose e with 2^e <= a/d < 2^(e+1).
        let mut e = (128 - a.leading_zeros()) as i32 - (128 - d.leading_zeros()) as i32;
        let below = if e >= 0 { a < d << e } else { a << -e < d };
        if below {
            e -= 1;
        }
        // Scale so the integer quotient has exactly 24 significant bits.
        let (n, m) = if 23 - e >= 0 {
            (a << (23 - e), d)
        } else {
            (a, d << (e - 23))
        };
        let mut q = n / m;
        let twice_rem = (n % m) << 1;
        if twice_rem > m || (twice_rem == m && q & 1 == 1) {
            q += 1;
        }
        if q == 1 << 24 {
            q >>= 1;
            e += 1;
        }
        let biased = (e - shift + 127) as u32;
        debug_assert!((1..255).contains(&biased));
        f32::from_bits(sign | (biased << 23) | (q as u32 & 0x7f_ffff))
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
    if let (Some(fa), Some(fb), Some(ft)) =
        (Fixed::from_f32(a), Fixed::from_f32(b), Fixed::from_f32(t))
    {
        // |t| is at most 1 here, so each product stays below 2^62 * 2^32.
        let one = 1_i128 << Fixed::FRAC_BITS;
        let num = fa * (one - ft) + fb * ft;
        return Fixed::ratio_to_f32(num, 1, 2 * Fixed::FRAC_BITS);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Left)
    }
}

/// Presentation style for `Note`: floating frosted card or borderless Skydive reading margin note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoteAppearance {
    /// Traditional floating note card with leader pin and shadow.
    #[default]
    Card,
    /// Borderless color-matched webpage reading margin note (`⑩ 行动前先检查安全`).
    Margin,
}

impl NoteAppearance {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Card)
    }
}

/// Visual mode of a Skydive-style floating status/safety capsule (`StatusPill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StatusPillVariant {
    /// Skydive `TaskWorkingTitle` — 3.6 s sweeping specular shimmer working pill.
    #[default]
    Working,
    /// Skydive `ClickPausePill` — interactive countdown confirmation capsule.
    PauseConfirm,
    /// Skydive `NoticePill` — Guardian safety / intercept notice banner.
    Notice,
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
        #[serde(default)]
        perspective_tilt: f32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    Arrow {
        id: String,
        from: Anchor,
        to: Anchor,
        #[serde(default)]
        elevation: f32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    Underline {
        id: String,
        anchor: Anchor,
        #[serde(default)]
        offset_y: f32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    Note {
        id: String,
        anchor: Anchor,
        #[serde(default)]
        heading: Option<String>,
        body: String,
        #[serde(default)]
        placement: Option<Placement>,
        #[serde(default)]
        appearance: NoteAppearance,
        #[serde(default)]
        badge_number: Option<u32>,
        #[serde(default)]
        color: Option<String>,
    },
    Freehand {
        id: String,
        anchor: Anchor,
        points: Vec<Point>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// A screen-space drawing polyline. Points are in `surface.clip` coordinates
    /// and are clipped before they reach a host overlay.
    Polyline {
        id: String,
        points: Vec<Point>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// A screen-space brush stroke with optional visual style or physical nib dynamics.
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
        #[serde(default)]
        width_model: BrushWidthModel,
        #[serde(default)]
        nib: BrushNib,
        #[serde(default)]
        seed: Option<u32>,
        #[serde(default)]
        speed: Option<f32>,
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
        text_style: Option<TextStyle>,
        #[serde(default)]
        emphasized: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        max_width: Option<f32>,
        #[serde(default)]
        align: TextAlign,
    },
    Gesture {
        id: String,
        from: Anchor,
        to: Anchor,
        duration_ms: u32,
        #[serde(default)]
        progress: f32,
    },
    /// A presented agent pointer. It never moves the real cursor.
    Pointer {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        state: PointerState,
        #[serde(default)]
        button: Option<PointerButton>,
        #[serde(default)]
        angle: Option<f32>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        motion: Option<Motion>,
        #[serde(default)]
        treatment: Option<PointerTreatment>,
        #[serde(default)]
        speed_preset: Option<PointerSpeedPreset>,
        #[serde(default)]
        trail: Option<bool>,
        #[serde(default)]
        smear: Option<bool>,
        /// Optional verified transparent PNG cursor sprite path (e.g. Artwork Buddy
        /// `portrait-l/*.png` or `takeover.png`) rendered directly on GPU via Direct2D.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_path: Option<String>,
        /// Normalized hotspot `[hx, hy]` in `0.0..=1.0` inside `sprite_path`
        /// (default `[0.125, 0.125]`, matching `(4, 4)` on a `32x32` logical cursor).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_hotspot: Option<[f32; 2]>,
        /// Logical render size in DIPs for `sprite_path` (default `56.0`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_size: Option<f32>,
        /// Optional secondary companion pet/avatar PNG anchored at lower-right of
        /// `sprite_path` (for studio profiles whose arrow and pet are separate assets).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge_path: Option<String>,
        /// Optional hex accent color override (e.g. `#16B9E6`) matching the active cursor profile.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accent: Option<String>,
    },
    /// Click feedback: an expanding ring at a point or target.
    Ripple {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        radius: Option<f32>,
        #[serde(default = "default_ripple_ms")]
        duration_ms: u32,
        #[serde(default)]
        color: Option<String>,
    },
    /// Dim everything except a rounded window around a target.
    Spotlight {
        id: String,
        anchor: Anchor,
        #[serde(default = "default_spotlight_padding")]
        padding: f32,
        #[serde(default = "default_spotlight_padding")]
        radius: f32,
        #[serde(default = "default_dim")]
        dim: f32,
    },
    /// Rounded glass or outline rectangle around a target or screen box.
    Rect {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        bounds: Option<Bounds>,
        #[serde(default)]
        padding: f32,
        #[serde(default = "default_spotlight_padding")]
        radius: f32,
        #[serde(default)]
        fill: Option<String>,
        #[serde(default)]
        stroke: Option<String>,
        #[serde(default)]
        stroke_width: Option<f32>,
        #[serde(default = "default_opacity")]
        opacity: f32,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// Straight line segment in screen coordinates.
    Line {
        id: String,
        from: Point,
        to: Point,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_opacity")]
        opacity: f32,
        #[serde(default)]
        cap: StrokeCap,
        #[serde(default)]
        dashed: bool,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// Circular arc or radial ring at a target or screen point.
    Arc {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        radius: Option<f32>,
        #[serde(default)]
        start_degrees: f32,
        #[serde(default = "default_full_turn")]
        end_degrees: f32,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_opacity")]
        opacity: f32,
        #[serde(default)]
        cap: StrokeCap,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// Frosted glass backing platter that avoids host chrome obstacles via `PlatterPlacement`.
    Platter {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
        #[serde(default)]
        heading: Option<String>,
        body: String,
        #[serde(default)]
        text_style: TextStyle,
        #[serde(default)]
        emphasized: bool,
        #[serde(default)]
        tint: Option<String>,
        #[serde(default = "default_platter_radius")]
        radius: f32,
        #[serde(default)]
        placement: Option<Placement>,
        #[serde(default = "default_true")]
        dismissible: bool,
        #[serde(default)]
        motion: Option<Motion>,
    },
    /// Rectangular or lasso selection marquee with two-pass marching ants,
    /// 8 resize handles, diagonal drag-sweep reveal, and live `W×H` dimension pill.
    Marquee {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        bounds: Option<Bounds>,
        #[serde(default)]
        points: Option<Vec<Point>>,
        #[serde(default)]
        padding: f32,
        #[serde(default)]
        radius: f32,
        #[serde(default = "default_true")]
        marching_ants: bool,
        #[serde(default = "default_true")]
        handles: bool,
        #[serde(default)]
        dim_outside: f32,
        #[serde(default = "default_true")]
        drag_sweep: bool,
        #[serde(default = "default_true")]
        size_badge: bool,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        action: MarqueeAction,
    },
    /// Pull-out floating whiteboard / sketch canvas (`Skydive` `CanvasWindow` / `DrawingBoard`)
    /// on which subsequent hand-ink brushes, notes, text, and shapes can be drawn.
    Whiteboard {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        bounds: Option<Bounds>,
        #[serde(default)]
        padding: f32,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        paper: WhiteboardPaper,
        #[serde(default)]
        background: Option<String>,
        #[serde(default)]
        border: Option<String>,
        #[serde(default = "default_whiteboard_radius")]
        radius: f32,
        #[serde(default = "default_true")]
        pull_out: bool,
        #[serde(default)]
        dim_outside: f32,
        #[serde(default = "default_true")]
        dismissible: bool,
    },
    /// Skydive progressive on-screen agent reply card with line-by-line reveal
    /// and automatic `PlatterPlacement` obstacle avoidance.
    Reply {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        title: Option<String>,
        lines: Vec<String>,
        #[serde(default = "default_reply_interval_ms")]
        interval_ms: u32,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        tint: Option<String>,
        #[serde(default = "default_whiteboard_radius")]
        radius: f32,
        #[serde(default)]
        placement: Option<Placement>,
        #[serde(default)]
        motion: Option<Motion>,
    },
    /// Numbered guided step badge (`1`, `2`, `3`, ...) with optional pill label
    /// and hand-drawn leader line pointing to a target or screen coordinate.
    Callout {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        step: u32,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        placement: Option<Placement>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// Perspective 3D spatial bounding cage with translucent lit volume faces,
    /// dashed hidden back edges, grounded ambient contact shadow, and optional X/Y/Z axis triad.
    Box3d {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        bounds: Option<Bounds>,
        #[serde(default)]
        padding: f32,
        #[serde(default)]
        depth: Option<f32>,
        #[serde(default = "default_box3d_yaw")]
        yaw_deg: f32,
        #[serde(default = "default_box3d_pitch")]
        pitch_deg: f32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_box3d_fill_opacity")]
        fill_opacity: f32,
        #[serde(default)]
        show_axes: bool,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        style: Option<InkStyle>,
    },
    /// Skydive floating task / safety / confirmation capsule (`TaskWorkingTitle`
    /// 3.6 s shimmer, `ClickPausePill` countdown confirm, or `NoticePill` Guardian alert).
    StatusPill {
        id: String,
        #[serde(default)]
        anchor: Option<Anchor>,
        #[serde(default)]
        position: Option<Point>,
        #[serde(default)]
        variant: StatusPillVariant,
        title: String,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default = "default_status_countdown_ms")]
        countdown_ms: u32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_true")]
        dismissible: bool,
    },
}

fn default_box3d_yaw() -> f32 {
    -26.0
}

fn default_box3d_pitch() -> f32 {
    18.0
}

fn default_box3d_fill_opacity() -> f32 {
    0.11
}

fn default_status_countdown_ms() -> u32 {
    3600
}

fn is_zero_f32(v: &f32) -> bool {
    v.abs() < 1e-6
}

fn default_ripple_ms() -> u32 {
    450
}

fn default_spotlight_padding() -> f32 {
    8.0
}

fn default_platter_radius() -> f32 {
    14.0
}

fn default_whiteboard_radius() -> f32 {
    16.0
}

fn default_reply_interval_ms() -> u32 {
    180
}

fn default_full_turn() -> f32 {
    360.0
}

fn default_true() -> bool {
    true
}

fn default_dim() -> f32 {
    0.3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrushWidthModel {
    #[default]
    Fixed,
    PhysicalNib,
}

/// Physical raster nib engine selected for a `brush` mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BrushNib {
    /// Beer-Lambert organic wet-ink felt pen.
    #[default]
    FeltPen,
    /// 4×4 MSAA non-darkening rotated chisel highlighter.
    ChiselHighlighter,
    /// High-saturation wide marker nib with stronger Beer-Lambert ink flow.
    Marker,
    /// Subtractive ink eraser (`Skydive` eraser tool) wiping prior ink strokes along the path.
    Eraser,
    /// Clean uniform geometric vector stroke (suppresses hand-ink even under `ink_style: "hand"`).
    Vector,
}

impl BrushNib {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::FeltPen)
    }
}

/// Paper / background guide texture for a pull-out `whiteboard` canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhiteboardPaper {
    #[default]
    DotGrid,
    Grid,
    Lined,
    Plain,
}

impl WhiteboardPaper {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::DotGrid)
    }
}

/// Semantic intent of a `marquee` selection region (mirrors Skydive selection actions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MarqueeAction {
    #[default]
    Select,
    Copy,
    Cut,
    Paste,
    Move,
    Resize,
}

impl MarqueeAction {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Select)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PointerTreatment {
    System,
    Black,
    Cua,
    ClickEffects,
    #[default]
    Skydive,
    Ghost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PointerState {
    #[default]
    Hover,
    Press,
    Drag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

/// How a host animates a mark from its previous to its new geometry.
/// GuideKit only declares the curve; the host owns the clock.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    /// Underdamped spring. `response` is the undamped period in seconds and
    /// `damping` the damping fraction, as in SwiftUI-style springs.
    Spring {
        #[serde(default = "default_spring_response")]
        response: f32,
        #[serde(default = "default_spring_damping")]
        damping: f32,
    },
    /// Critically damped approach with angular frequency `omega` (1/s).
    Critical {
        #[serde(default = "default_critical_omega")]
        omega: f32,
    },
    /// Skydive logarithmic distance timing (`600 * ln(1 + d/100) / ln(7)`) with `omega = 7` easing.
    Logarithmic {
        #[serde(default)]
        preset: PointerSpeedPreset,
    },
    /// Constant speed in logical pixels per second.
    Linear { speed: f32 },
    /// Jump without animation.
    Instant,
}

pub const DEFAULT_SPRING_RESPONSE: f32 = 0.34;
pub const DEFAULT_SPRING_DAMPING: f32 = 0.74;
pub const DEFAULT_CRITICAL_OMEGA: f32 = 7.0;

fn default_spring_response() -> f32 {
    DEFAULT_SPRING_RESPONSE
}

fn default_spring_damping() -> f32 {
    DEFAULT_SPRING_DAMPING
}

fn default_critical_omega() -> f32 {
    DEFAULT_CRITICAL_OMEGA
}

impl Motion {
    pub const DEFAULT: Motion = Motion::Spring {
        response: DEFAULT_SPRING_RESPONSE,
        damping: DEFAULT_SPRING_DAMPING,
    };

    fn validate(&self) -> Result<(), String> {
        let ok = match *self {
            Motion::Spring { response, damping } => {
                (0.05..=5.0).contains(&response) && damping > 0.0 && damping <= 1.0
            }
            Motion::Critical { omega } => (0.5..=60.0).contains(&omega),
            Motion::Logarithmic { .. } => true,
            Motion::Linear { speed } => (1.0..=20_000.0).contains(&speed),
            Motion::Instant => true,
        };
        ok.then_some(())
            .ok_or_else(|| "invalid motion parameters".into())
    }

    /// Time until the remaining error falls below 0.1 %, when distance-free.
    pub fn settle_ms(&self) -> Option<u32> {
        match *self {
            Motion::Spring { response, damping } => {
                // Envelope e^(-zeta * omega0 * t) with omega0 = 2 pi / response.
                let alpha = f64::from(damping) * std::f64::consts::TAU / f64::from(response);
                Some((1000.0_f64.ln() / alpha * 1000.0).round() as u32)
            }
            Motion::Critical { omega } => {
                // Solve (1 + w t) e^(-w t) = 1e-3: w t ~= 9.2335.
                Some((9.2335 / f64::from(omega) * 1000.0).round() as u32)
            }
            Motion::Logarithmic {
                preset: PointerSpeedPreset::Fast,
            } => Some(0),
            Motion::Logarithmic { .. } | Motion::Linear { .. } => None,
            Motion::Instant => Some(0),
        }
    }
}

/// Resolve exactly one of an anchor or a free position.
fn locate(
    anchor: &Option<Anchor>,
    position: &Option<Point>,
    targets: &HashMap<String, Bounds>,
) -> Result<Point, String> {
    match (anchor, position) {
        (Some(a), None) => a
            .resolve(targets)
            .map(|(_, p)| p)
            .ok_or(a.target_id.clone()),
        (None, Some(p)) => Ok(*p),
        _ => unreachable!("validated: exactly one of anchor or position"),
    }
}

impl Mark {
    /// Stable id supplied by the agent.
    pub fn id(&self) -> &str {
        match self {
            Mark::Circle { id, .. }
            | Mark::Arrow { id, .. }
            | Mark::Underline { id, .. }
            | Mark::Note { id, .. }
            | Mark::Freehand { id, .. }
            | Mark::Polyline { id, .. }
            | Mark::Brush { id, .. }
            | Mark::Text { id, .. }
            | Mark::Gesture { id, .. }
            | Mark::Pointer { id, .. }
            | Mark::Ripple { id, .. }
            | Mark::Spotlight { id, .. }
            | Mark::Rect { id, .. }
            | Mark::Line { id, .. }
            | Mark::Arc { id, .. }
            | Mark::Platter { id, .. }
            | Mark::Marquee { id, .. }
            | Mark::Whiteboard { id, .. }
            | Mark::Reply { id, .. }
            | Mark::Callout { id, .. }
            | Mark::Box3d { id, .. }
            | Mark::StatusPill { id, .. } => id,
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

impl PresentationProfile {
    /// Fluent desktop palette preset.
    pub fn skydive(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self {
                version: PRESENTATION_PROFILE_VERSION,
                stroke: Some("#FFFFFFE6".into()),
                accent: Some("#60CDFFFF".into()),
                note_bg: Some("#242424F2".into()),
                note_fg: Some("#FFFFFFE6".into()),
                ghost_pointer: Some("#60CDFFFF".into()),
                heading_font: None,
                body_font: None,
            },
            Theme::Light => Self {
                version: PRESENTATION_PROFILE_VERSION,
                stroke: Some("#000000E4".into()),
                accent: Some("#0067C0FF".into()),
                note_bg: Some("#FAFAFAF2".into()),
                note_fg: Some("#000000E4".into()),
                ghost_pointer: Some("#0067C0FF".into()),
                heading_font: None,
                body_font: None,
            },
        }
    }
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
    /// Optional reserved host chrome rectangles (composer bar, taskbar) that
    /// platters automatically avoid via `PlatterPlacement`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obstacles: Vec<Bounds>,
    /// Default stroke style for geometric marks that do not set `style`.
    #[serde(default, skip_serializing_if = "is_clean_ink")]
    pub ink_style: InkStyle,
}

fn is_clean_ink(style: &InkStyle) -> bool {
    *style == InkStyle::Clean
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

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RenderedMark {
    Circle {
        id: String,
        bounds: Bounds,
        stroke_width: f32,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        perspective_tilt: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// Hand-drawn pressure strokes. When present, hosts fill these instead
        /// of stroking the primitive geometry.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Arrow {
        id: String,
        from: Point,
        to: Point,
        stroke_width: f32,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        elevation: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Underline {
        id: String,
        from: Point,
        to: Point,
        stroke_width: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Note {
        id: String,
        anchor: Point,
        placement: Placement,
        heading: Option<String>,
        heading_font: String,
        body: String,
        body_font: String,
        #[serde(default, skip_serializing_if = "NoteAppearance::is_default")]
        appearance: NoteAppearance,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge_number: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Freehand {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Polyline {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Brush {
        id: String,
        segments: Vec<Vec<Point>>,
        stroke_width: f32,
        stroke_color: String,
        opacity: f32,
        cap: StrokeCap,
        join: StrokeJoin,
        #[serde(default, skip_serializing_if = "BrushNib::is_default")]
        nib: BrushNib,
        /// Pressure strokes for `physical_nib`, `chisel_highlighter`, or hand-styled brushes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Text {
        id: String,
        position: Point,
        text: String,
        font: TextFont,
        font_family: String,
        font_size: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_height: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_style: Option<TextStyle>,
        #[serde(default, skip_serializing_if = "is_false")]
        emphasized: bool,
        color: String,
        max_width: Option<f32>,
        #[serde(default, skip_serializing_if = "TextAlign::is_default")]
        align: TextAlign,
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
    Pointer {
        id: String,
        position: Point,
        state: PointerState,
        button: Option<PointerButton>,
        angle: f32,
        label: Option<String>,
        label_font: String,
        color: String,
        /// `instant` under reduced motion.
        motion: Motion,
        settle_ms: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        treatment: Option<PointerTreatment>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        speed_preset: Option<PointerSpeedPreset>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trail: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        smear: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_hotspot: Option<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sprite_size: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accent: Option<String>,
    },
    Ripple {
        id: String,
        center: Point,
        radius: f32,
        duration_ms: u32,
        /// False under reduced motion: draw one static ring.
        animated: bool,
        color: String,
        stroke_width: f32,
    },
    Spotlight {
        id: String,
        /// The undimmed window. Everything else in `clip` is dimmed.
        hole: Bounds,
        radius: f32,
        dim: f32,
    },
    Rect {
        id: String,
        bounds: Bounds,
        radius: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<String>,
        stroke_width: f32,
        opacity: f32,
        /// Hand-drawn outline strokes; the fill stays a clean rounded rect.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Line {
        id: String,
        from: Point,
        to: Point,
        stroke_width: f32,
        color: String,
        opacity: f32,
        cap: StrokeCap,
        dashed: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Arc {
        id: String,
        center: Point,
        radius: f32,
        start_degrees: f32,
        end_degrees: f32,
        stroke_width: f32,
        color: String,
        opacity: f32,
        cap: StrokeCap,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Platter {
        id: String,
        /// Final bounds after `PlatterPlacement` obstacle avoidance and clip clamping.
        bounds: Bounds,
        /// Original desired bounds before obstacle shifting.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desired_bounds: Option<Bounds>,
        /// Non-zero shift applied by `PlatterPlacement` to stay clear of host obstacles.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placement_offset: Option<Point>,
        heading: Option<String>,
        heading_font: String,
        body: String,
        body_font: String,
        text_style: TextStyle,
        font_size: f32,
        line_height: f32,
        emphasized: bool,
        tint: String,
        foreground: String,
        radius: f32,
        padding_x: f32,
        padding_y: f32,
        dismissible: bool,
        motion: Motion,
        settle_ms: Option<u32>,
    },
    Marquee {
        id: String,
        bounds: Bounds,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<Point>,
        radius: f32,
        marching_ants: bool,
        handles: bool,
        dim_outside: f32,
        drag_sweep: bool,
        size_badge: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        color: String,
        #[serde(default, skip_serializing_if = "MarqueeAction::is_default")]
        action: MarqueeAction,
    },
    Whiteboard {
        id: String,
        bounds: Bounds,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "WhiteboardPaper::is_default")]
        paper: WhiteboardPaper,
        background: String,
        border: String,
        radius: f32,
        pull_out: bool,
        dim_outside: f32,
        dismissible: bool,
    },
    Reply {
        id: String,
        bounds: Bounds,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desired_bounds: Option<Bounds>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placement_offset: Option<Point>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        lines: Vec<String>,
        interval_ms: u32,
        instant: bool,
        font_family: String,
        font_size: f32,
        line_height: f32,
        tint: String,
        foreground: String,
        accent: String,
        radius: f32,
        padding_x: f32,
        padding_y: f32,
        motion: Motion,
        settle_ms: Option<u32>,
    },
    Callout {
        id: String,
        anchor: Point,
        badge_center: Point,
        step: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        placement: Placement,
        color: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    Box3d {
        id: String,
        bounds: Bounds,
        front: [Point; 4],
        back: [Point; 4],
        stroke_width: f32,
        color: String,
        fill_opacity: f32,
        show_axes: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ink: Vec<InkStroke>,
    },
    StatusPill {
        id: String,
        bounds: Bounds,
        variant: StatusPillVariant,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        countdown_ms: u32,
        shimmer_period_ms: u32,
        color: String,
        dismissible: bool,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStatus {
    Rendered,
    Cleared,
    Stale,
}

impl RenderedMark {
    /// Id of the requested mark this item was rendered from.
    pub fn id(&self) -> &str {
        match self {
            RenderedMark::Circle { id, .. }
            | RenderedMark::Arrow { id, .. }
            | RenderedMark::Underline { id, .. }
            | RenderedMark::Note { id, .. }
            | RenderedMark::Freehand { id, .. }
            | RenderedMark::Polyline { id, .. }
            | RenderedMark::Brush { id, .. }
            | RenderedMark::Text { id, .. }
            | RenderedMark::Gesture { id, .. }
            | RenderedMark::Pointer { id, .. }
            | RenderedMark::Ripple { id, .. }
            | RenderedMark::Spotlight { id, .. }
            | RenderedMark::Rect { id, .. }
            | RenderedMark::Line { id, .. }
            | RenderedMark::Arc { id, .. }
            | RenderedMark::Platter { id, .. }
            | RenderedMark::Marquee { id, .. }
            | RenderedMark::Whiteboard { id, .. }
            | RenderedMark::Reply { id, .. }
            | RenderedMark::Callout { id, .. }
            | RenderedMark::Box3d { id, .. }
            | RenderedMark::StatusPill { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct RenderFrame {
    pub version: u32,
    pub status: FrameStatus,
    pub guide_id: String,
    pub step_id: String,
    pub surface_id: String,
    pub clip: Bounds,
    pub scale: f32,
    #[serde(default = "default_device_pixel_ratio", skip_serializing_if = "is_one")]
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
    COLOR_TOKENS.contains(&value) || valid_hex_color(value)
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
        Some(value) => physics::resolve_skydive_color(value, tokens.theme)
            .map(str::to_string)
            .unwrap_or_else(|| value.to_string()),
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
        RenderedMark::Pointer { position, .. } => is_finite_point(*position),
        RenderedMark::Ripple {
            center,
            radius,
            stroke_width,
            ..
        } => is_finite_point(*center) && radius.is_finite() && stroke_width.is_finite(),
        RenderedMark::Spotlight { hole, radius, .. } => hole.is_valid() && radius.is_finite(),
        RenderedMark::Rect {
            bounds,
            radius,
            stroke_width,
            opacity,
            ..
        } => {
            bounds.is_valid()
                && radius.is_finite()
                && stroke_width.is_finite()
                && opacity.is_finite()
        }
        RenderedMark::Line {
            from,
            to,
            stroke_width,
            opacity,
            ..
        } => {
            is_finite_point(*from)
                && is_finite_point(*to)
                && stroke_width.is_finite()
                && opacity.is_finite()
        }
        RenderedMark::Arc {
            center,
            radius,
            start_degrees,
            end_degrees,
            stroke_width,
            opacity,
            ..
        } => {
            is_finite_point(*center)
                && radius.is_finite()
                && start_degrees.is_finite()
                && end_degrees.is_finite()
                && stroke_width.is_finite()
                && opacity.is_finite()
        }
        RenderedMark::Platter {
            bounds,
            radius,
            font_size,
            line_height,
            ..
        } => {
            bounds.is_valid()
                && radius.is_finite()
                && font_size.is_finite()
                && line_height.is_finite()
        }
        RenderedMark::Marquee {
            bounds,
            points,
            radius,
            dim_outside,
            ..
        } => {
            bounds.is_valid()
                && radius.is_finite()
                && dim_outside.is_finite()
                && points.iter().all(|p| is_finite_point(*p))
        }
        RenderedMark::Whiteboard {
            bounds,
            radius,
            dim_outside,
            ..
        } => bounds.is_valid() && radius.is_finite() && dim_outside.is_finite(),
        RenderedMark::Reply {
            bounds,
            font_size,
            line_height,
            radius,
            ..
        } => {
            bounds.is_valid()
                && font_size.is_finite()
                && line_height.is_finite()
                && radius.is_finite()
        }
        RenderedMark::Callout {
            anchor,
            badge_center,
            ..
        } => is_finite_point(*anchor) && is_finite_point(*badge_center),
        RenderedMark::Box3d {
            bounds,
            front,
            back,
            stroke_width,
            fill_opacity,
            ..
        } => {
            bounds.is_valid()
                && stroke_width.is_finite()
                && fill_opacity.is_finite()
                && front.iter().all(|p| is_finite_point(*p))
                && back.iter().all(|p| is_finite_point(*p))
        }
        RenderedMark::StatusPill { bounds, .. } => bounds.is_valid(),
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
    SUPPORTED_SCALES
        .iter()
        .any(|supported| (scale - supported).abs() < f32::EPSILON)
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

fn valid_point_count(points: &[Point]) -> bool {
    (1..=LIMITS.max_points_per_stroke).contains(&points.len())
}

pub fn validate_contract(c: &PresentationContract) -> Result<(), String> {
    if c.version != PRESENTATION_VERSION || !key(&c.guide_id) || !key(&c.step_id) {
        return Err("invalid presentation version, guide_id or step_id".into());
    }
    if c.marks.len() > LIMITS.max_marks {
        return Err(format!("too many marks (max {})", LIMITS.max_marks));
    }
    let mut ids = HashSet::new();
    for mark in &c.marks {
        if !key(mark.id()) || !ids.insert(mark.id()) {
            return Err(format!("invalid or duplicate mark id: {}", mark.id()));
        }
        match mark {
            Mark::Circle {
                anchor,
                padding,
                perspective_tilt,
                color,
                ..
            } => {
                validate_anchor(anchor)?;
                if !padding.is_finite()
                    || *padding < 0.0
                    || !perspective_tilt.is_finite()
                    || !(0.0..=0.80).contains(perspective_tilt)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid circle: {}", mark.id()));
                }
            }
            Mark::Arrow {
                from,
                to,
                elevation,
                color,
                ..
            } => {
                validate_anchor(from)?;
                validate_anchor(to)?;
                if !elevation.is_finite()
                    || !(0.0..=120.0).contains(elevation)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid arrow: {}", mark.id()));
                }
            }
            Mark::Underline {
                anchor,
                offset_y,
                color,
                ..
            } => {
                validate_anchor(anchor)?;
                if !offset_y.is_finite() || color.as_deref().is_some_and(|c| !valid_color(c)) {
                    return Err(format!("invalid underline: {}", mark.id()));
                }
            }
            Mark::Note {
                anchor,
                heading,
                body,
                badge_number,
                color,
                ..
            } => {
                validate_anchor(anchor)?;
                if body.trim().is_empty() || body.len() > LIMITS.max_note_body_bytes {
                    return Err(format!("invalid note body: {}", mark.id()));
                }
                if let Some(h) = heading {
                    if h.trim().is_empty() || h.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid note heading: {}", mark.id()));
                    }
                }
                if badge_number.is_some_and(|n| !(1..=99).contains(&n))
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid note styling: {}", mark.id()));
                }
            }
            Mark::Freehand { anchor, points, .. } => {
                validate_anchor(anchor)?;
                if !valid_point_count(points) {
                    return Err(format!("invalid freehand points: {}", mark.id()));
                }
                if !points.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
                    return Err(format!("non-finite freehand point: {}", mark.id()));
                }
            }
            Mark::Polyline { points, .. } => {
                if !valid_point_count(points) {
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
                speed,
                ..
            } => {
                if !valid_point_count(points) {
                    return Err(format!("invalid brush points: {}", mark.id()));
                }
                if !points.iter().all(|p| is_finite_point(*p)) {
                    return Err(format!("non-finite brush point: {}", mark.id()));
                }
                if let Some(width) = width {
                    if !width.is_finite()
                        || !(0.0..=LIMITS.max_stroke_width).contains(width)
                        || *width == 0.0
                    {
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
                if speed.is_some_and(|s| !s.is_finite() || !(60.0..=10_000.0).contains(&s)) {
                    return Err(format!("invalid brush speed: {}", mark.id()));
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
                if !is_finite_point(*position)
                    || text.trim().is_empty()
                    || text.len() > LIMITS.max_text_bytes
                {
                    return Err(format!("invalid screen text: {}", mark.id()));
                }
                if let Some(font_size) = font_size {
                    if !font_size.is_finite()
                        || !(LIMITS.min_font_size..=LIMITS.max_font_size).contains(font_size)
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
                        || !(LIMITS.min_text_width..=LIMITS.max_text_width).contains(max_width)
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
            Mark::Pointer {
                anchor,
                position,
                angle,
                label,
                motion,
                sprite_hotspot,
                sprite_size,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if angle.is_some_and(|a| !a.is_finite() || !(-360.0..=360.0).contains(&a)) {
                    return Err(format!("invalid pointer angle: {}", mark.id()));
                }
                if let Some([hx, hy]) = sprite_hotspot {
                    if !hx.is_finite()
                        || !hy.is_finite()
                        || !(0.0..=1.0).contains(hx)
                        || !(0.0..=1.0).contains(hy)
                    {
                        return Err(format!("invalid pointer sprite_hotspot: {}", mark.id()));
                    }
                }
                if sprite_size.is_some_and(|s| !s.is_finite() || !(8.0..=256.0).contains(&s)) {
                    return Err(format!("invalid pointer sprite_size: {}", mark.id()));
                }
                if let Some(label) = label {
                    if label.trim().is_empty() || label.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid pointer label: {}", mark.id()));
                    }
                }
                if let Some(motion) = motion {
                    motion
                        .validate()
                        .map_err(|e| format!("{e}: {}", mark.id()))?;
                }
            }
            Mark::Ripple {
                anchor,
                position,
                radius,
                duration_ms,
                color,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if radius.is_some_and(|r| !r.is_finite() || !(1.0..=512.0).contains(&r))
                    || !(1..=10_000).contains(duration_ms)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid ripple: {}", mark.id()));
                }
            }
            Mark::Spotlight {
                anchor,
                padding,
                radius,
                dim,
                ..
            } => {
                validate_anchor(anchor)?;
                if !padding.is_finite()
                    || *padding < 0.0
                    || !radius.is_finite()
                    || *radius < 0.0
                    || !(0.05..=0.9).contains(dim)
                {
                    return Err(format!("invalid spotlight: {}", mark.id()));
                }
            }
            Mark::Rect {
                anchor,
                bounds,
                padding,
                radius,
                fill,
                stroke,
                stroke_width,
                opacity,
                ..
            } => {
                match (anchor, bounds) {
                    (Some(a), None) => validate_anchor(a)?,
                    (None, Some(b)) if b.is_valid() => {}
                    _ => {
                        return Err(format!(
                            "expected exactly one valid anchor or bounds: {}",
                            mark.id()
                        ))
                    }
                }
                if !padding.is_finite()
                    || !(0.0..=256.0).contains(padding)
                    || !radius.is_finite()
                    || !(0.0..=256.0).contains(radius)
                    || !opacity.is_finite()
                    || !(0.0..=1.0).contains(opacity)
                    || fill.as_deref().is_some_and(|c| !valid_color(c))
                    || stroke.as_deref().is_some_and(|c| !valid_color(c))
                    || stroke_width.is_some_and(|w| {
                        !w.is_finite() || !(0.0..=LIMITS.max_stroke_width).contains(&w) || w == 0.0
                    })
                {
                    return Err(format!("invalid rect: {}", mark.id()));
                }
            }
            Mark::Line {
                from,
                to,
                width,
                color,
                opacity,
                ..
            } => {
                if !is_finite_point(*from)
                    || !is_finite_point(*to)
                    || !opacity.is_finite()
                    || !(0.0..=1.0).contains(opacity)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                    || width.is_some_and(|w| {
                        !w.is_finite() || !(0.0..=LIMITS.max_stroke_width).contains(&w) || w == 0.0
                    })
                {
                    return Err(format!("invalid line: {}", mark.id()));
                }
            }
            Mark::Arc {
                anchor,
                position,
                radius,
                start_degrees,
                end_degrees,
                width,
                color,
                opacity,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if radius.is_some_and(|r| !r.is_finite() || !(1.0..=2048.0).contains(&r))
                    || !start_degrees.is_finite()
                    || !(-720.0..=720.0).contains(start_degrees)
                    || !end_degrees.is_finite()
                    || !(-720.0..=720.0).contains(end_degrees)
                    || !opacity.is_finite()
                    || !(0.0..=1.0).contains(opacity)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                    || width.is_some_and(|w| {
                        !w.is_finite() || !(0.0..=LIMITS.max_stroke_width).contains(&w) || w == 0.0
                    })
                {
                    return Err(format!("invalid arc: {}", mark.id()));
                }
            }
            Mark::Platter {
                anchor,
                position,
                width,
                height,
                heading,
                body,
                tint,
                radius,
                motion,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if body.trim().is_empty() || body.len() > LIMITS.max_note_body_bytes {
                    return Err(format!("invalid platter body: {}", mark.id()));
                }
                if let Some(h) = heading {
                    if h.trim().is_empty() || h.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid platter heading: {}", mark.id()));
                    }
                }
                if width.is_some_and(|w| !w.is_finite() || !(32.0..=2048.0).contains(&w))
                    || height.is_some_and(|h| !h.is_finite() || !(24.0..=1024.0).contains(&h))
                    || !radius.is_finite()
                    || !(0.0..=128.0).contains(radius)
                    || tint.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid platter: {}", mark.id()));
                }
                if let Some(motion) = motion {
                    motion
                        .validate()
                        .map_err(|e| format!("{e}: {}", mark.id()))?;
                }
            }
            Mark::Marquee {
                anchor,
                bounds,
                points,
                padding,
                radius,
                dim_outside,
                label,
                color,
                ..
            } => {
                match (anchor, bounds, points) {
                    (Some(a), None, None) => validate_anchor(a)?,
                    (None, Some(b), None) if b.is_valid() => {}
                    (None, None, Some(pts))
                        if valid_point_count(pts) && pts.iter().all(|p| is_finite_point(*p)) => {}
                    _ => {
                        return Err(format!(
                            "expected exactly one valid anchor, bounds or points: {}",
                            mark.id()
                        ))
                    }
                }
                if !padding.is_finite()
                    || !(0.0..=256.0).contains(padding)
                    || !radius.is_finite()
                    || !(0.0..=128.0).contains(radius)
                    || !dim_outside.is_finite()
                    || !(0.0..=0.9).contains(dim_outside)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid marquee: {}", mark.id()));
                }
                if let Some(l) = label {
                    if l.trim().is_empty() || l.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid marquee label: {}", mark.id()));
                    }
                }
            }
            Mark::Whiteboard {
                anchor,
                bounds,
                padding,
                title,
                background,
                border,
                radius,
                dim_outside,
                ..
            } => {
                match (anchor, bounds) {
                    (Some(a), None) => validate_anchor(a)?,
                    (None, Some(b)) if b.is_valid() => {}
                    _ => {
                        return Err(format!(
                            "expected exactly one valid anchor or bounds: {}",
                            mark.id()
                        ))
                    }
                }
                if !padding.is_finite()
                    || !(0.0..=256.0).contains(padding)
                    || !radius.is_finite()
                    || !(0.0..=64.0).contains(radius)
                    || !dim_outside.is_finite()
                    || !(0.0..=0.9).contains(dim_outside)
                    || background.as_deref().is_some_and(|c| !valid_color(c))
                    || border.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid whiteboard: {}", mark.id()));
                }
                if let Some(t) = title {
                    if t.trim().is_empty() || t.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid whiteboard title: {}", mark.id()));
                    }
                }
            }
            Mark::Reply {
                anchor,
                position,
                width,
                title,
                lines,
                interval_ms,
                tint,
                radius,
                motion,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if lines.is_empty()
                    || lines.len() > 12
                    || lines.iter().any(|l| l.trim().is_empty() || l.len() > 256)
                {
                    return Err(format!("invalid reply lines: {}", mark.id()));
                }
                if !(12..=1500).contains(interval_ms)
                    || width.is_some_and(|w| !w.is_finite() || !(80.0..=2048.0).contains(&w))
                    || !radius.is_finite()
                    || !(0.0..=128.0).contains(radius)
                    || tint.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid reply: {}", mark.id()));
                }
                if let Some(t) = title {
                    if t.trim().is_empty() || t.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid reply title: {}", mark.id()));
                    }
                }
                if let Some(m) = motion {
                    m.validate().map_err(|e| format!("{e}: {}", mark.id()))?;
                }
            }
            Mark::Callout {
                anchor,
                position,
                step,
                label,
                color,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if !(1..=99).contains(step) || color.as_deref().is_some_and(|c| !valid_color(c)) {
                    return Err(format!("invalid callout: {}", mark.id()));
                }
                if let Some(l) = label {
                    if l.trim().is_empty() || l.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid callout label: {}", mark.id()));
                    }
                }
            }
            Mark::Box3d {
                anchor,
                bounds,
                padding,
                depth,
                yaw_deg,
                pitch_deg,
                color,
                fill_opacity,
                label,
                ..
            } => {
                match (anchor, bounds) {
                    (Some(a), None) => validate_anchor(a)?,
                    (None, Some(b)) if b.is_valid() => {}
                    _ => {
                        return Err(format!(
                            "expected exactly one valid anchor or bounds: {}",
                            mark.id()
                        ))
                    }
                }
                if !padding.is_finite()
                    || !(0.0..=256.0).contains(padding)
                    || depth.is_some_and(|d| !d.is_finite() || !(8.0..=512.0).contains(&d))
                    || !yaw_deg.is_finite()
                    || !(-80.0..=80.0).contains(yaw_deg)
                    || !pitch_deg.is_finite()
                    || !(-60.0..=60.0).contains(pitch_deg)
                    || !fill_opacity.is_finite()
                    || !(0.0..=0.55).contains(fill_opacity)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid box3d: {}", mark.id()));
                }
                if let Some(l) = label {
                    if l.trim().is_empty() || l.len() > LIMITS.max_note_heading_bytes {
                        return Err(format!("invalid box3d label: {}", mark.id()));
                    }
                }
            }
            Mark::StatusPill {
                anchor,
                position,
                title,
                detail,
                countdown_ms,
                color,
                ..
            } => {
                validate_location(anchor, position, mark.id())?;
                if title.trim().is_empty()
                    || title.len() > LIMITS.max_note_heading_bytes
                    || !(200..=30_000).contains(countdown_ms)
                    || color.as_deref().is_some_and(|c| !valid_color(c))
                {
                    return Err(format!("invalid status_pill: {}", mark.id()));
                }
                if let Some(d) = detail {
                    if d.trim().is_empty() || d.len() > 160 {
                        return Err(format!("invalid status_pill detail: {}", mark.id()));
                    }
                }
            }
        }
    }
    let spotlights = c
        .marks
        .iter()
        .filter(|m| matches!(m, Mark::Spotlight { .. }))
        .count();
    if spotlights > 1 {
        return Err("at most one spotlight per frame".into());
    }
    Ok(())
}

fn validate_location(
    anchor: &Option<Anchor>,
    position: &Option<Point>,
    id: &str,
) -> Result<(), String> {
    match (anchor, position) {
        (Some(a), None) => validate_anchor(a),
        (None, Some(p)) if is_finite_point(*p) => Ok(()),
        _ => Err(format!(
            "expected exactly one finite anchor or position: {id}"
        )),
    }
}

pub(crate) fn validate_surface(surface: &Surface) -> Result<(), String> {
    if !key(&surface.id)
        || !surface.clip.is_valid()
        || !validate_scale(surface.scale)
        || !surface.device_pixel_ratio.is_finite()
        || !(LIMITS.min_device_pixel_ratio..=LIMITS.max_device_pixel_ratio)
            .contains(&surface.device_pixel_ratio)
    {
        return Err(
            "invalid surface id, clip bounds, scale or device_pixel_ratio (expected scale 1.0, 1.5 or 2.0 and device_pixel_ratio 0.25..=8.0)".into(),
        );
    }
    if let Some(profile) = &surface.profile {
        validate_profile(profile)?;
    }
    if surface.obstacles.len() > LIMITS.max_obstacles
        || !surface.obstacles.iter().all(Bounds::is_valid)
    {
        return Err("invalid surface obstacles".into());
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

/// Mean pen speed for hand-drawn geometric marks, in logical px/s at scale 1.
const HAND_INK_SPEED: f64 = 1280.0;

/// Replay `strokes` with one pen, inserting short pen lifts between them.
fn scribe(pen: InkPen, strokes: impl IntoIterator<Item = Vec<Point>>) -> Vec<InkStroke> {
    let mut scribe = InkScribe::new(pen);
    for stroke in strokes {
        scribe.draw(&stroke);
    }
    scribe.finish()
}

pub(crate) fn render_decided(
    req: &RenderRequest,
    action: FrameAction,
) -> Result<RenderFrame, String> {
    let tokens = ThemeTokens::with_profile(req.surface.theme, req.surface.profile.as_ref());
    let base_stroke = 2.0 * req.surface.scale;
    let clip = req.surface.clip;
    let scale = f64::from(req.surface.scale);
    // Hand-drawn strokes use a marker-weight nib and a natural ~900 px/s pen.
    let is_hand =
        |style: &Option<InkStyle>| style.unwrap_or(req.surface.ink_style) == InkStyle::Hand;
    let hand_pen = |id: &str, width: f32| {
        InkPen::new(
            f64::from(width),
            scale,
            ink::seed_from_id(id),
            HAND_INK_SPEED * scale,
        )
    };
    let marker = base_stroke * 2.3;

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
                perspective_tilt,
                color,
                style,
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
                        let ink = if is_hand(style) {
                            scribe(
                                hand_pen(id, marker),
                                [ink::hand_perspective_ellipse(
                                    expanded,
                                    f64::from(*perspective_tilt),
                                    ink::seed_from_id(id),
                                    scale,
                                )],
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Circle {
                            id: id.clone(),
                            bounds: expanded,
                            stroke_width: base_stroke,
                            perspective_tilt: *perspective_tilt,
                            color: color.as_deref().map(|c| resolve_color(Some(c), &tokens)),
                            ink,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Arrow {
                id,
                from,
                to,
                elevation,
                color,
                style,
            } => match (from.resolve(&req.targets), to.resolve(&req.targets)) {
                (Some((_, fp)), Some((_, tp))) => {
                    if let Some((cfp, ctp)) = clip.clip_segment(fp, tp) {
                        let ink = if is_hand(style) {
                            scribe(
                                hand_pen(id, marker),
                                ink::hand_arrow_elevated(
                                    cfp,
                                    ctp,
                                    ink::seed_from_id(id),
                                    scale,
                                    f64::from(*elevation),
                                ),
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Arrow {
                            id: id.clone(),
                            from: cfp,
                            to: ctp,
                            stroke_width: base_stroke,
                            elevation: *elevation,
                            color: color.as_deref().map(|c| resolve_color(Some(c), &tokens)),
                            ink,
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
            Mark::Underline {
                id,
                anchor,
                offset_y,
                color,
                style,
            } => {
                if let Some((b, _)) = anchor.resolve(&req.targets) {
                    let y = b.bottom() + *offset_y;
                    if let Some((cfp, ctp)) =
                        clip.clip_segment(Point { x: b.x, y }, Point { x: b.right(), y })
                    {
                        let ink = if is_hand(style) {
                            scribe(
                                hand_pen(id, base_stroke * 1.45),
                                [ink::hand_underline(cfp, ctp, ink::seed_from_id(id), scale)],
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Underline {
                            id: id.clone(),
                            from: cfp,
                            to: ctp,
                            stroke_width: base_stroke,
                            color: color.as_deref().map(|c| resolve_color(Some(c), &tokens)),
                            ink,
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
                appearance,
                badge_number,
                color,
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
                        appearance: *appearance,
                        badge_number: *badge_number,
                        color: color.as_deref().map(|c| resolve_color(Some(c), &tokens)),
                    });
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Freehand {
                id,
                anchor,
                points,
                style,
            } => {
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
                        let ink = if is_hand(style) {
                            scribe(hand_pen(id, marker), segments.iter().cloned())
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Freehand {
                            id: id.clone(),
                            segments,
                            stroke_width: base_stroke,
                            ink,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
            Mark::Polyline { id, points, style } => {
                let segments = clip_polyline(points, clip);
                if !segments.is_empty() {
                    let ink = if is_hand(style) {
                        scribe(hand_pen(id, marker), segments.iter().cloned())
                    } else {
                        Vec::new()
                    };
                    items.push(RenderedMark::Polyline {
                        id: id.clone(),
                        segments,
                        stroke_width: base_stroke,
                        ink,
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
                width_model,
                nib,
                seed,
                speed,
            } => {
                let segments = clip_polyline(points, clip);
                if !segments.is_empty() {
                    let stroke_width = width.unwrap_or(base_stroke);
                    let pressure = *nib != BrushNib::Vector
                        && (*width_model == BrushWidthModel::PhysicalNib
                            || *nib == BrushNib::ChiselHighlighter
                            || *nib == BrushNib::Marker
                            || *nib == BrushNib::Eraser
                            || req.surface.ink_style == InkStyle::Hand);
                    let ink = if pressure {
                        let stroke_seed =
                            seed.map(u64::from).unwrap_or_else(|| ink::seed_from_id(id));
                        let rate = speed.map(f64::from).unwrap_or(1100.0 * scale);
                        let pen = InkPen::new(f64::from(stroke_width), scale, stroke_seed, rate);
                        if *nib == BrushNib::ChiselHighlighter {
                            let wobbled: Vec<Vec<Point>> = segments
                                .iter()
                                .enumerate()
                                .map(|(si, seg)| {
                                    ink::hand_chisel_path(
                                        seg,
                                        stroke_seed
                                            ^ ((si as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                                        scale,
                                    )
                                })
                                .collect();
                            scribe(pen, wobbled)
                        } else {
                            scribe(pen, segments.iter().cloned())
                        }
                    } else {
                        Vec::new()
                    };
                    items.push(RenderedMark::Brush {
                        id: id.clone(),
                        segments,
                        stroke_width,
                        stroke_color: resolve_color(color.as_deref(), &tokens),
                        opacity: *opacity,
                        cap: *cap,
                        join: *join,
                        nib: *nib,
                        ink,
                    });
                }
            }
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
            } => {
                if clip.contains_point(*position) {
                    let (resolved_size, line_height) = match (font_size, text_style) {
                        (Some(size), Some(style)) => {
                            let (_, lh) = style.scaled(req.surface.scale);
                            (*size, Some(lh))
                        }
                        (Some(size), None) => (*size, None),
                        (None, Some(style)) => {
                            let (fs, lh) = style.scaled(req.surface.scale);
                            (fs, Some(lh))
                        }
                        (None, None) => (16.0 * req.surface.scale, None),
                    };
                    let emph = *emphasized || text_style.is_some_and(TextStyle::default_emphasized);
                    items.push(RenderedMark::Text {
                        id: id.clone(),
                        position: *position,
                        text: text.clone(),
                        font: *font,
                        font_family: font.family(&tokens).to_string(),
                        font_size: resolved_size,
                        line_height,
                        text_style: *text_style,
                        emphasized: emph,
                        color: resolve_color(color.as_deref(), &tokens),
                        max_width: *max_width,
                        align: *align,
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
            } => match locate(anchor, position, &req.targets) {
                Ok(p) if clip.contains_point(p) => {
                    let motion = if req.reduced_motion {
                        Motion::Instant
                    } else if let Some(m) = motion {
                        *m
                    } else if let Some(preset) = speed_preset {
                        Motion::Logarithmic { preset: *preset }
                    } else {
                        Motion::DEFAULT
                    };
                    items.push(RenderedMark::Pointer {
                        id: id.clone(),
                        position: p,
                        state: *state,
                        button: *button,
                        angle: angle.unwrap_or(0.0),
                        label: label.clone(),
                        label_font: tokens.body_font.clone(),
                        color: accent
                            .clone()
                            .unwrap_or_else(|| tokens.ghost_pointer.clone()),
                        settle_ms: motion.settle_ms(),
                        motion,
                        treatment: *treatment,
                        speed_preset: *speed_preset,
                        trail: if req.reduced_motion {
                            trail.map(|_| false)
                        } else {
                            *trail
                        },
                        smear: if req.reduced_motion {
                            smear.map(|_| false)
                        } else {
                            *smear
                        },
                        sprite_path: sprite_path.clone(),
                        sprite_hotspot: *sprite_hotspot,
                        sprite_size: *sprite_size,
                        badge_path: badge_path.clone(),
                        accent: accent.clone(),
                    });
                }
                Ok(_) => {}
                Err(target) => push_hidden(&target),
            },
            Mark::Ripple {
                id,
                anchor,
                position,
                radius,
                duration_ms,
                color,
            } => match locate(anchor, position, &req.targets) {
                Ok(center) => {
                    let r = radius.unwrap_or(24.0 * req.surface.scale);
                    let reach = Bounds {
                        x: center.x - r,
                        y: center.y - r,
                        width: 2.0 * r,
                        height: 2.0 * r,
                    };
                    if reach.is_valid() && clip.clip_rect(reach).is_some() {
                        items.push(RenderedMark::Ripple {
                            id: id.clone(),
                            center,
                            radius: r,
                            duration_ms: *duration_ms,
                            animated: !req.reduced_motion,
                            color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                            stroke_width: base_stroke,
                        });
                    }
                }
                Err(target) => push_hidden(&target),
            },
            Mark::Spotlight {
                id,
                anchor,
                padding,
                radius,
                dim,
            } => {
                if let Some((b, _)) = anchor.resolve(&req.targets) {
                    let hole = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !hole.is_valid() {
                        return Err(format!("non-finite spotlight bounds: {id}"));
                    }
                    // A window entirely off-surface would only darken the screen.
                    if clip.clip_rect(hole).is_some() {
                        items.push(RenderedMark::Spotlight {
                            id: id.clone(),
                            hole,
                            radius: *radius,
                            dim: *dim,
                        });
                    }
                } else {
                    push_hidden(&anchor.target_id);
                }
            }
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
            } => {
                let resolved = match (anchor, bounds) {
                    (Some(a), None) => match a.resolve(&req.targets) {
                        Some((b, _)) => Some(b),
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(b)) => Some(*b),
                    _ => unreachable!("validated"),
                };
                if let Some(b) = resolved {
                    let expanded = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !expanded.is_valid() {
                        return Err(format!("non-finite rect bounds: {id}"));
                    }
                    if clip.clip_rect(expanded).is_some() {
                        let resolved_fill =
                            fill.as_deref().map(|c| resolve_color(Some(c), &tokens));
                        let resolved_stroke = match stroke.as_deref() {
                            Some(c) => Some(resolve_color(Some(c), &tokens)),
                            None if resolved_fill.is_none() => {
                                Some(resolve_color(Some("accent"), &tokens))
                            }
                            None => None,
                        };
                        let sw = stroke_width.unwrap_or(base_stroke);
                        let ink = if is_hand(style) && resolved_stroke.is_some() {
                            scribe(
                                hand_pen(id, sw * 1.6),
                                ink::hand_rect(expanded, ink::seed_from_id(id), scale),
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Rect {
                            id: id.clone(),
                            bounds: expanded,
                            radius: *radius,
                            fill: resolved_fill,
                            stroke: resolved_stroke,
                            stroke_width: sw,
                            opacity: *opacity,
                            ink,
                        });
                    }
                }
            }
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
            } => {
                if let Some((cfp, ctp)) = clip.clip_segment(*from, *to) {
                    let sw = width.unwrap_or(base_stroke);
                    let ink = if is_hand(style) && !*dashed {
                        scribe(
                            hand_pen(id, sw * 1.4),
                            [ink::hand_line(
                                cfp,
                                ctp,
                                ink::seed_from_id(id),
                                scale,
                                0.02,
                                0.0,
                            )],
                        )
                    } else {
                        Vec::new()
                    };
                    items.push(RenderedMark::Line {
                        id: id.clone(),
                        from: cfp,
                        to: ctp,
                        stroke_width: sw,
                        color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                        opacity: *opacity,
                        cap: *cap,
                        dashed: *dashed,
                        ink,
                    });
                }
            }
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
            } => match locate(anchor, position, &req.targets) {
                Ok(center) => {
                    let r = radius.unwrap_or(24.0 * req.surface.scale);
                    let reach = Bounds {
                        x: center.x - r,
                        y: center.y - r,
                        width: 2.0 * r,
                        height: 2.0 * r,
                    };
                    if reach.is_valid() && clip.clip_rect(reach).is_some() {
                        let sw = width.unwrap_or(base_stroke);
                        let ink = if is_hand(style) {
                            scribe(
                                hand_pen(id, sw * 1.3),
                                [ink::hand_arc(
                                    center,
                                    f64::from(r),
                                    f64::from(*start_degrees),
                                    f64::from(*end_degrees),
                                    ink::seed_from_id(id),
                                    scale,
                                )],
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Arc {
                            id: id.clone(),
                            center,
                            radius: r,
                            start_degrees: *start_degrees,
                            end_degrees: *end_degrees,
                            stroke_width: sw,
                            color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                            opacity: *opacity,
                            cap: *cap,
                            ink,
                        });
                    }
                }
                Err(target) => push_hidden(&target),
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
            } => {
                let metrics = LayoutMetrics::for_scale(req.surface.scale);
                let (font_size, line_height) = text_style.scaled(req.surface.scale);
                let pad_x = metrics.horizontal_padding_max;
                let pad_y = metrics.vertical_padding_max;
                let w = width
                    .unwrap_or(260.0 * req.surface.scale)
                    .min(clip.width.max(1.0));
                let approx_chars = ((w - 2.0 * pad_x).max(font_size) / (font_size * 0.56)).max(8.0);
                let body_lines = ((body.chars().count() as f32) / approx_chars)
                    .ceil()
                    .clamp(1.0, 12.0);
                let heading_h = if heading.is_some() {
                    line_height * 1.2 + 4.0 * req.surface.scale
                } else {
                    0.0
                };
                let est_h = (pad_y * 2.0 + heading_h + body_lines * line_height)
                    .max(36.0 * req.surface.scale);
                let h = height.unwrap_or(est_h).min(clip.height.max(1.0));

                let desired = match (anchor, position) {
                    (Some(a), None) => match a.resolve(&req.targets) {
                        Some((target_rect, p)) => {
                            let side = placement.unwrap_or(Placement::Right);
                            let gap = metrics.obstacle_gap;
                            let mut x = p.x - w * 0.5;
                            let mut y = p.y - h * 0.5;
                            match side {
                                Placement::Right => {
                                    x = target_rect.right() + gap;
                                    if x + w > clip.right() && target_rect.x - gap - w >= clip.x {
                                        x = target_rect.x - gap - w;
                                    }
                                }
                                Placement::Left => {
                                    x = target_rect.x - gap - w;
                                    if x < clip.x && target_rect.right() + gap + w <= clip.right() {
                                        x = target_rect.right() + gap;
                                    }
                                }
                                Placement::Bottom => {
                                    y = target_rect.bottom() + gap;
                                    if y + h > clip.bottom() && target_rect.y - gap - h >= clip.y {
                                        y = target_rect.y - gap - h;
                                    }
                                }
                                Placement::Top => {
                                    y = target_rect.y - gap - h;
                                    if y < clip.y && target_rect.bottom() + gap + h <= clip.bottom()
                                    {
                                        y = target_rect.bottom() + gap;
                                    }
                                }
                            }
                            Some(Bounds {
                                x: x.clamp(clip.x, (clip.right() - w).max(clip.x)),
                                y: y.clamp(clip.y, (clip.bottom() - h).max(clip.y)),
                                width: w,
                                height: h,
                            })
                        }
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(pos)) => {
                        let raw = Bounds {
                            x: pos.x,
                            y: pos.y,
                            width: w,
                            height: h,
                        };
                        clip.clip_rect(raw).map(|_| Bounds {
                            x: pos.x.clamp(clip.x, (clip.right() - w).max(clip.x)),
                            y: pos.y.clamp(clip.y, (clip.bottom() - h).max(clip.y)),
                            width: w,
                            height: h,
                        })
                    }
                    _ => unreachable!("validated"),
                };
                if let Some(bounds) = desired {
                    let resolved_motion = if req.reduced_motion {
                        Motion::Instant
                    } else {
                        motion.unwrap_or(Motion::DEFAULT)
                    };
                    let emph = *emphasized || text_style.default_emphasized();
                    items.push(RenderedMark::Platter {
                        id: id.clone(),
                        bounds,
                        desired_bounds: None,
                        placement_offset: None,
                        heading: heading.clone(),
                        heading_font: tokens.body_font.clone(),
                        body: body.clone(),
                        body_font: tokens.body_font.clone(),
                        text_style: *text_style,
                        font_size,
                        line_height,
                        emphasized: emph,
                        tint: resolve_color(tint.as_deref().or(Some("window_background")), &tokens),
                        foreground: resolve_color(Some("primary"), &tokens),
                        radius: *radius,
                        padding_x: pad_x,
                        padding_y: pad_y,
                        dismissible: *dismissible,
                        settle_ms: resolved_motion.settle_ms(),
                        motion: resolved_motion,
                    });
                }
            }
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
            } => {
                let resolved: Option<(Bounds, Vec<Point>)> = match (anchor, bounds, points) {
                    (Some(a), None, None) => match a.resolve(&req.targets) {
                        Some((b, _)) => Some((b, Vec::new())),
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(b), None) => Some((*b, Vec::new())),
                    (None, None, Some(pts)) => {
                        let mut min_x = f32::INFINITY;
                        let mut min_y = f32::INFINITY;
                        let mut max_x = f32::NEG_INFINITY;
                        let mut max_y = f32::NEG_INFINITY;
                        for p in pts {
                            min_x = min_x.min(p.x);
                            min_y = min_y.min(p.y);
                            max_x = max_x.max(p.x);
                            max_y = max_y.max(p.y);
                        }
                        let b = Bounds {
                            x: min_x,
                            y: min_y,
                            width: (max_x - min_x).max(0.0),
                            height: (max_y - min_y).max(0.0),
                        };
                        let lasso = if pts.len() >= 3 {
                            pts.iter().map(|p| clip.clip_point(*p)).collect()
                        } else {
                            Vec::new()
                        };
                        Some((b, lasso))
                    }
                    _ => unreachable!("validated"),
                };
                if let Some((b, lasso)) = resolved {
                    let expanded = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !expanded.is_valid() {
                        return Err(format!("non-finite marquee bounds: {id}"));
                    }
                    if clip.clip_rect(expanded).is_some() {
                        items.push(RenderedMark::Marquee {
                            id: id.clone(),
                            bounds: expanded,
                            points: lasso,
                            radius: *radius,
                            marching_ants: *marching_ants,
                            handles: *handles,
                            dim_outside: *dim_outside,
                            drag_sweep: if req.reduced_motion {
                                false
                            } else {
                                *drag_sweep
                            },
                            size_badge: *size_badge,
                            label: label.clone(),
                            color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                            action: *action,
                        });
                    }
                }
            }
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
            } => {
                let resolved = match (anchor, bounds) {
                    (Some(a), None) => match a.resolve(&req.targets) {
                        Some((b, _)) => Some(b),
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(b)) => Some(*b),
                    _ => unreachable!("validated"),
                };
                if let Some(b) = resolved {
                    let expanded = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !expanded.is_valid() {
                        return Err(format!("non-finite whiteboard bounds: {id}"));
                    }
                    if clip.clip_rect(expanded).is_some() {
                        let bg = background
                            .as_deref()
                            .map(|c| resolve_color(Some(c), &tokens))
                            .unwrap_or_else(|| "#FBF9F5F7".to_string());
                        let brd = resolve_color(border.as_deref().or(Some("accent")), &tokens);
                        items.push(RenderedMark::Whiteboard {
                            id: id.clone(),
                            bounds: expanded,
                            title: title.clone(),
                            paper: *paper,
                            background: bg,
                            border: brd,
                            radius: *radius,
                            pull_out: if req.reduced_motion { false } else { *pull_out },
                            dim_outside: *dim_outside,
                            dismissible: *dismissible,
                        });
                    }
                }
            }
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
            } => {
                let metrics = LayoutMetrics::for_scale(req.surface.scale);
                let font_size = 13.5 * req.surface.scale;
                let line_height = 20.0 * req.surface.scale;
                let pad_x = metrics.horizontal_padding_max;
                let pad_y = 12.0 * req.surface.scale;
                let w = width
                    .unwrap_or(360.0 * req.surface.scale)
                    .min(clip.width.max(1.0));
                let title_h = if title.is_some() {
                    26.0 * req.surface.scale
                } else {
                    0.0
                };
                let h = (pad_y * 2.0 + title_h + lines.len() as f32 * line_height)
                    .min(clip.height.max(1.0));
                let desired = match (anchor, position) {
                    (Some(a), None) => match a.resolve(&req.targets) {
                        Some((target_rect, p)) => {
                            let side = placement.unwrap_or(Placement::Right);
                            let gap = metrics.obstacle_gap;
                            let mut x = p.x - w * 0.5;
                            let mut y = p.y - h * 0.5;
                            match side {
                                Placement::Right => {
                                    x = target_rect.right() + gap;
                                    if x + w > clip.right() && target_rect.x - gap - w >= clip.x {
                                        x = target_rect.x - gap - w;
                                    }
                                }
                                Placement::Left => {
                                    x = target_rect.x - gap - w;
                                    if x < clip.x && target_rect.right() + gap + w <= clip.right() {
                                        x = target_rect.right() + gap;
                                    }
                                }
                                Placement::Bottom => {
                                    y = target_rect.bottom() + gap;
                                    if y + h > clip.bottom() && target_rect.y - gap - h >= clip.y {
                                        y = target_rect.y - gap - h;
                                    }
                                }
                                Placement::Top => {
                                    y = target_rect.y - gap - h;
                                    if y < clip.y && target_rect.bottom() + gap + h <= clip.bottom()
                                    {
                                        y = target_rect.bottom() + gap;
                                    }
                                }
                            }
                            Some(Bounds {
                                x: x.clamp(clip.x, (clip.right() - w).max(clip.x)),
                                y: y.clamp(clip.y, (clip.bottom() - h).max(clip.y)),
                                width: w,
                                height: h,
                            })
                        }
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(pos)) => {
                        let raw = Bounds {
                            x: pos.x,
                            y: pos.y,
                            width: w,
                            height: h,
                        };
                        clip.clip_rect(raw).map(|_| Bounds {
                            x: pos.x.clamp(clip.x, (clip.right() - w).max(clip.x)),
                            y: pos.y.clamp(clip.y, (clip.bottom() - h).max(clip.y)),
                            width: w,
                            height: h,
                        })
                    }
                    _ => unreachable!("validated"),
                };
                if let Some(bounds) = desired {
                    let resolved_motion = if req.reduced_motion {
                        Motion::Instant
                    } else {
                        motion.unwrap_or(Motion::DEFAULT)
                    };
                    let default_tint = match req.surface.theme {
                        Theme::Dark => "#141925EE",
                        Theme::Light => "#FFFFFFF4",
                    };
                    items.push(RenderedMark::Reply {
                        id: id.clone(),
                        bounds,
                        desired_bounds: None,
                        placement_offset: None,
                        title: title.clone(),
                        lines: lines.clone(),
                        interval_ms: *interval_ms,
                        instant: *instant || req.reduced_motion,
                        font_family: tokens.body_font.clone(),
                        font_size,
                        line_height,
                        tint: tint
                            .as_deref()
                            .map(|c| resolve_color(Some(c), &tokens))
                            .unwrap_or_else(|| default_tint.to_string()),
                        foreground: resolve_color(Some("primary"), &tokens),
                        accent: resolve_color(Some("accent"), &tokens),
                        radius: *radius,
                        padding_x: pad_x,
                        padding_y: pad_y,
                        settle_ms: resolved_motion.settle_ms(),
                        motion: resolved_motion,
                    });
                }
            }
            Mark::Callout {
                id,
                anchor,
                position,
                step,
                label,
                placement,
                color,
                style,
            } => match locate(anchor, position, &req.targets) {
                Ok(target_pt) if clip.contains_point(target_pt) => {
                    let side = placement.unwrap_or(Placement::Top);
                    let dist = 42.0 * req.surface.scale;
                    let raw_badge = match side {
                        Placement::Top => Point {
                            x: target_pt.x,
                            y: target_pt.y - dist,
                        },
                        Placement::Bottom => Point {
                            x: target_pt.x,
                            y: target_pt.y + dist,
                        },
                        Placement::Left => Point {
                            x: target_pt.x - dist,
                            y: target_pt.y,
                        },
                        Placement::Right => Point {
                            x: target_pt.x + dist,
                            y: target_pt.y,
                        },
                    };
                    let badge_center = clip.clip_point(raw_badge);
                    let ink = if is_hand(style) {
                        scribe(
                            hand_pen(id, base_stroke * 1.25),
                            [ink::hand_line(
                                badge_center,
                                target_pt,
                                ink::seed_from_id(id),
                                scale,
                                0.06,
                                0.0,
                            )],
                        )
                    } else {
                        Vec::new()
                    };
                    items.push(RenderedMark::Callout {
                        id: id.clone(),
                        anchor: target_pt,
                        badge_center,
                        step: *step,
                        label: label.clone(),
                        placement: side,
                        color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                        ink,
                    });
                }
                Ok(_) => {}
                Err(target) => push_hidden(&target),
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
            } => {
                let resolved = match (anchor, bounds) {
                    (Some(a), None) => match a.resolve(&req.targets) {
                        Some((b, _)) => Some(b),
                        None => {
                            push_hidden(&a.target_id);
                            None
                        }
                    },
                    (None, Some(b)) => Some(*b),
                    _ => unreachable!("validated"),
                };
                if let Some(b) = resolved {
                    let expanded = Bounds {
                        x: b.x - *padding,
                        y: b.y - *padding,
                        width: b.width + *padding * 2.0,
                        height: b.height + *padding * 2.0,
                    };
                    if !expanded.is_valid() {
                        return Err(format!("non-finite box3d bounds: {id}"));
                    }
                    let d = depth
                        .unwrap_or_else(|| (expanded.width.min(expanded.height) * 0.42).max(16.0));
                    let yr = yaw_deg.to_radians();
                    let pr = pitch_deg.to_radians();
                    // Perspective oblique extrusion: negative yaw pushes back-face rightward & upward.
                    let dx = -d * yr.sin();
                    let dy = -d * pr.sin();
                    let foreshorten = 0.91_f32;
                    let fcx = expanded.x + expanded.width * 0.5;
                    let fcy = expanded.y + expanded.height * 0.5;
                    let front = [
                        Point {
                            x: expanded.x,
                            y: expanded.y,
                        },
                        Point {
                            x: expanded.right(),
                            y: expanded.y,
                        },
                        Point {
                            x: expanded.right(),
                            y: expanded.bottom(),
                        },
                        Point {
                            x: expanded.x,
                            y: expanded.bottom(),
                        },
                    ];
                    let back = front.map(|p| Point {
                        x: fcx + (p.x - fcx) * foreshorten + dx,
                        y: fcy + (p.y - fcy) * foreshorten + dy,
                    });
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for p in front.iter().chain(back.iter()) {
                        min_x = min_x.min(p.x);
                        min_y = min_y.min(p.y);
                        max_x = max_x.max(p.x);
                        max_y = max_y.max(p.y);
                    }
                    let env = Bounds {
                        x: min_x,
                        y: min_y,
                        width: (max_x - min_x).max(0.0),
                        height: (max_y - min_y).max(0.0),
                    };
                    if env.is_valid() && clip.clip_rect(env).is_some() {
                        let sw = (base_stroke * 1.15).max(2.0);
                        let ink = if is_hand(style) {
                            scribe(
                                hand_pen(id, sw * 1.35),
                                ink::hand_box3d_edges(front, back, ink::seed_from_id(id), scale),
                            )
                        } else {
                            Vec::new()
                        };
                        items.push(RenderedMark::Box3d {
                            id: id.clone(),
                            bounds: env,
                            front,
                            back,
                            stroke_width: sw,
                            color: resolve_color(color.as_deref().or(Some("accent")), &tokens),
                            fill_opacity: *fill_opacity,
                            show_axes: *show_axes,
                            label: label.clone(),
                            ink,
                        });
                    }
                }
            }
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
            } => match locate(anchor, position, &req.targets) {
                Ok(pt) => {
                    let s = req.surface.scale;
                    let text_px = |txt: &str, ascii_w: f32, cjk_w: f32| -> f32 {
                        txt.chars()
                            .map(|c| if (c as u32) >= 0x2E80 { cjk_w } else { ascii_w })
                            .sum::<f32>()
                    };
                    let title_px = text_px(title, 8.2 * s, 14.5 * s);
                    let detail_px = detail
                        .as_ref()
                        .map(|d| text_px(d, 6.8 * s, 12.2 * s))
                        .unwrap_or(0.0);
                    let close_w = if *dismissible { 30.0 * s } else { 0.0 };
                    let w = (title_px.max(detail_px) + 56.0 * s + close_w)
                        .clamp(168.0 * s, (clip.width - 24.0 * s).max(168.0 * s));
                    let h = if detail.is_some() { 54.0 * s } else { 38.0 * s };
                    let raw_x = if anchor.is_some() {
                        pt.x - w * 0.5
                    } else {
                        pt.x
                    };
                    let raw_y = if anchor.is_some() {
                        pt.y - h - 14.0 * s
                    } else {
                        pt.y
                    };
                    let b = Bounds {
                        x: raw_x.clamp(clip.x + 8.0 * s, (clip.right() - w - 8.0 * s).max(clip.x)),
                        y: raw_y.clamp(clip.y + 8.0 * s, (clip.bottom() - h - 8.0 * s).max(clip.y)),
                        width: w,
                        height: h,
                    };
                    let default_col = match variant {
                        StatusPillVariant::Working => "accent",
                        StatusPillVariant::PauseConfirm => "orange",
                        StatusPillVariant::Notice => "red",
                    };
                    items.push(RenderedMark::StatusPill {
                        id: id.clone(),
                        bounds: b,
                        variant: *variant,
                        title: title.clone(),
                        detail: detail.clone(),
                        countdown_ms: *countdown_ms,
                        shimmer_period_ms: 3600,
                        color: resolve_color(color.as_deref().or(Some(default_col)), &tokens),
                        dismissible: *dismissible,
                    });
                }
                Err(target) => push_hidden(&target),
            },
        }
    }

    // Resolve Skydive `PlatterPlacement` clear of reserved host obstacles (composer, taskbar)
    // for both `Platter` and `Reply` cards.
    if !req.surface.obstacles.is_empty() {
        let card_indices: Vec<usize> = items
            .iter()
            .enumerate()
            .filter_map(|(idx, m)| {
                matches!(m, RenderedMark::Platter { .. } | RenderedMark::Reply { .. })
                    .then_some(idx)
            })
            .collect();
        if !card_indices.is_empty() {
            let rects: Vec<Bounds> = card_indices
                .iter()
                .map(|&idx| match &items[idx] {
                    RenderedMark::Platter { bounds, .. } | RenderedMark::Reply { bounds, .. } => {
                        *bounds
                    }
                    _ => unreachable!(),
                })
                .collect();
            let gap = LayoutMetrics::for_scale(req.surface.scale).obstacle_gap;
            let offsets =
                physics::resolve_platter_offsets(&rects, &req.surface.obstacles, clip, gap);
            for (idx, offset) in card_indices.into_iter().zip(offsets) {
                if offset.x != 0.0 || offset.y != 0.0 {
                    match &mut items[idx] {
                        RenderedMark::Platter {
                            bounds,
                            desired_bounds,
                            placement_offset,
                            ..
                        }
                        | RenderedMark::Reply {
                            bounds,
                            desired_bounds,
                            placement_offset,
                            ..
                        } => {
                            *desired_bounds = Some(*bounds);
                            bounds.x += offset.x;
                            bounds.y += offset.y;
                            *placement_offset = Some(offset);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    if !items.iter().all(rendered_mark_is_finite) {
        return Err("rendered frame contains non-finite coordinates".into());
    }
    // The scrim must sit under every other mark regardless of request order.
    if let Some(i) = items
        .iter()
        .position(|m| matches!(m, RenderedMark::Spotlight { .. }))
    {
        let scrim = items.remove(i);
        items.insert(0, scrim);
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

#[cfg(test)]
mod fixed_point_tests {
    use super::*;

    /// Deterministic xorshift so failures reproduce without a rand dependency.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        /// Mix of UI-like values, fractional grids and extreme magnitudes.
        fn coord(&mut self) -> f32 {
            let r = self.next();
            match r % 6 {
                0 => ((r >> 8) % 4000) as f32 - 1000.0,
                1 => (((r >> 8) % 400_000) as f32 - 100_000.0) / 64.0,
                2 => {
                    f32::from_bits((r >> 16) as u32 & 0x7f7f_ffff)
                        * if r & 1 == 0 { 1.0 } else { -1.0 }
                }
                3 => ((r >> 8) % 3000) as f32 * 0.1 - 50.0,
                4 => ((r >> 8) as f32) * 1e-3,
                _ => (((r >> 8) % 2_000_000) as f32 - 1_000_000.0) * 1024.0,
            }
        }
    }

    fn same(a: Option<(Point, Point)>, b: Option<(Point, Point)>) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some((a0, a1)), Some((b0, b1))) => [a0.x, a0.y, a1.x, a1.y]
                .iter()
                .zip([b0.x, b0.y, b1.x, b1.y])
                .all(|(x, y)| x.to_bits() == y.to_bits()),
            _ => false,
        }
    }

    #[test]
    fn fixed_clip_matches_exact_bit_for_bit() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let clips = [
            Bounds {
                x: 0.0,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
            Bounds {
                x: -37.5,
                y: 12.25,
                width: 640.0,
                height: 480.0,
            },
            Bounds {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            },
            Bounds {
                x: 1920.0,
                y: -1080.0,
                width: 2560.0,
                height: 1440.0,
            },
        ];
        let mut fixed_hits = 0;
        for i in 0..200_000 {
            let clip = clips[i % clips.len()];
            let p0 = Point {
                x: rng.coord(),
                y: rng.coord(),
            };
            let p1 = Point {
                x: rng.coord(),
                y: rng.coord(),
            };
            if let Some(fast) = clip.clip_segment_fixed(p0, p1) {
                fixed_hits += 1;
                let exact = clip.clip_segment_exact(p0, p1);
                assert!(
                    same(fast, exact),
                    "{clip:?} {p0:?} {p1:?}: {fast:?} != {exact:?}"
                );
            }
            assert!(same(
                clip.clip_segment(p0, p1),
                clip.clip_segment_exact(p0, p1)
            ));
        }
        assert!(
            fixed_hits > 25_000,
            "fast path too rarely taken: {fixed_hits}"
        );
    }

    #[test]
    fn fixed_lerp_matches_exact_bit_for_bit() {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        for _ in 0..200_000 {
            let (a, b) = (rng.coord(), rng.coord());
            let t = ((rng.next() >> 40) % 1_000_001) as f32 / 1_000_000.0;
            let td = Dyadic::from_f32(t);
            let exact = Dyadic::from_f32(a)
                .mul(&Dyadic::one().sub(&td))
                .add(&Dyadic::from_f32(b).mul(&td))
                .to_f32();
            assert_eq!(lerp_f32(a, b, t).to_bits(), exact.to_bits(), "{a} {b} {t}");
        }
    }

    #[test]
    fn ratio_rounds_half_to_even() {
        // 2^24 + 1 is the first odd integer f32 cannot represent.
        assert_eq!(Fixed::ratio_to_f32((1 << 24) + 1, 1, 0), 16_777_216.0);
        assert_eq!(Fixed::ratio_to_f32((1 << 24) + 3, 1, 0), 16_777_220.0);
        assert_eq!(Fixed::ratio_to_f32(-1, 3, 0), -1.0_f32 / 3.0);
        assert_eq!(
            Fixed::ratio_to_f32(2, 3, 32),
            (2.0_f64 / 3.0 / 4_294_967_296.0) as f32
        );
    }
}
