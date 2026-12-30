//! Pure-Rust, zero-dependency pixel rasterizer for GuideKit marks.
//!
//! Provides deterministic cross-host rendering so every host (Windows
//! D3D11/Direct2D/DirectComposition, StageCut video/screenshot compositor,
//! WASM web canvas, and headless QA) produces identical organic ink,
//! non-darkening chisel highlights, animated marching ants, 8-point selection
//! handles, and soft multi-layer glass shadows:
//!
//! - **Beer-Lambert organic wet-ink dab absorption**:
//!   `R = r * 1.4 * (1 + 0.12*n0 + 0.025*n1(3.7d)) + 0.5`,
//!   `T = exp(-(1 + 0.1*n0) * flow * conc)`,
//!   `a_new = max(a_old, min(clamp(R - dist, 0, 1), 1 - (1 - a_old) * T))`.
//! - **4×4 subpixel MSAA rotated chisel highlighter**:
//!   2-D convex hull of consecutive rotated nib quads rasterized into a 16-bit
//!   per-pixel coverage mask so overlapping passes never double-darken.
//! - **Incremental dirty-rect ink layer**:
//!   tracks how far each stroke has been painted so live frames only rasterize
//!   and upload the newly advanced tip rectangle to the GPU.
//! - **Two-pass high-contrast marching ants + 8 resize handles**:
//!   solid white pass under `[4.0, 4.0]` animated black dash pass + 8 square handles.
//! - **6-layer Gaussian & 10-layer platter shadows**.

use crate::ink::{seed_from_id, selection_handle_rects, InkSample, InkStroke};
use crate::physics::{
    critically_damped_ease, ink_noise, spring_pop_scale, SKYDIVE_SPRING_ALPHA,
    SKYDIVE_SPRING_OMEGA_D,
};
use crate::presentation::{
    Bounds, BrushNib, NoteAppearance, Placement, Point, RenderFrame, RenderedMark,
    StatusPillVariant, WhiteboardPaper,
};
use std::f64::consts::{PI, TAU};

/// Channel order of a premultiplied 32-bit raster buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// `[R, G, B, A]` premultiplied — StageCut `RgbaImage`, PNG, Web Canvas.
    Rgba8Premul,
    /// `[B, G, R, A]` premultiplied — Win32 `DXGI_FORMAT_B8G8R8A8_UNORM` / Direct2D `CopyFromMemory`.
    Bgra8Premul,
}

/// Tight integer pixel rectangle damaged by a raster operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DirtyRect {
    pub const EMPTY: Self = Self {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };

    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.width).max(other.x + other.width);
        let y1 = (self.y + self.height).max(other.y + other.height);
        Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
}

/// Linear straight-alpha color in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    /// Parse `#RRGGBB` or `#RRGGBBAA` protocol color string.
    pub fn from_hex(hex: &str, opacity: f32) -> Self {
        let s = hex.strip_prefix('#').unwrap_or(hex);
        let parse = |range: std::ops::Range<usize>| -> u8 {
            s.get(range)
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .unwrap_or(255)
        };
        if s.len() >= 6 {
            let r = parse(0..2);
            let g = parse(2..4);
            let b = parse(4..6);
            let a = if s.len() >= 8 { parse(6..8) } else { 255 };
            Self {
                r: r as f32 / 255.0,
                g: g as f32 / 255.0,
                b: b as f32 / 255.0,
                a: (a as f32 / 255.0) * opacity.clamp(0.0, 1.0),
            }
        } else {
            Self {
                r: 0.38,
                g: 0.80,
                b: 1.0,
                a: opacity.clamp(0.0, 1.0),
            }
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }
}

/// Premultiplied 32-bit pixel surface owned in pure Rust.
#[derive(Debug, Clone)]
pub struct RasterBuffer {
    width: u32,
    height: u32,
    format: PixelFormat,
    data: Vec<u8>,
}

impl RasterBuffer {
    pub fn new(width: u32, height: u32, format: PixelFormat) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            format,
            data: vec![0; len],
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn stride(&self) -> usize {
        self.width as usize * 4
    }

    pub fn format(&self) -> PixelFormat {
        self.format
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn clear_rect(&mut self, rect: DirtyRect) {
        if rect.is_empty() {
            return;
        }
        let x0 = rect.x.min(self.width) as usize;
        let y0 = rect.y.min(self.height) as usize;
        let x1 = (rect.x + rect.width).min(self.width) as usize;
        let y1 = (rect.y + rect.height).min(self.height) as usize;
        let stride = self.stride();
        for y in y0..y1 {
            self.data[y * stride + x0 * 4..y * stride + x1 * 4].fill(0);
        }
    }

    #[inline]
    fn write_premul(&mut self, idx: usize, r: f32, g: f32, b: f32, a: f32) {
        let a_u8 = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        let r_u8 = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
        let g_u8 = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
        let b_u8 = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
        match self.format {
            PixelFormat::Rgba8Premul => {
                self.data[idx] = r_u8;
                self.data[idx + 1] = g_u8;
                self.data[idx + 2] = b_u8;
                self.data[idx + 3] = a_u8;
            }
            PixelFormat::Bgra8Premul => {
                self.data[idx] = b_u8;
                self.data[idx + 1] = g_u8;
                self.data[idx + 2] = r_u8;
                self.data[idx + 3] = a_u8;
            }
        }
    }

    #[inline]
    fn blend_pixel(&mut self, x: u32, y: u32, color: Rgba, coverage: f32) {
        let sa = (color.a * coverage).clamp(0.0, 1.0);
        if sa <= 1e-4 || x >= self.width || y >= self.height {
            return;
        }
        let idx = (y as usize * self.width as usize + x as usize) * 4;
        let (dr, dg, db) = match self.format {
            PixelFormat::Rgba8Premul => (
                self.data[idx] as f32 / 255.0,
                self.data[idx + 1] as f32 / 255.0,
                self.data[idx + 2] as f32 / 255.0,
            ),
            PixelFormat::Bgra8Premul => (
                self.data[idx + 2] as f32 / 255.0,
                self.data[idx + 1] as f32 / 255.0,
                self.data[idx] as f32 / 255.0,
            ),
        };
        let da = self.data[idx + 3] as f32 / 255.0;
        let inv = 1.0 - sa;
        let or = color.r * sa + dr * inv;
        let og = color.g * sa + dg * inv;
        let ob = color.b * sa + db * inv;
        let oa = sa + da * inv;
        self.write_premul(idx, or, og, ob, oa);
    }

    /// Porter-Duff premultiplied `src OVER dst` onto an unpremultiplied RGBA8 destination
    /// (e.g. StageCut's `image::RgbaImage::as_mut()`).
    pub fn composite_onto_unpremul_rgba(&self, dst_rgba: &mut [u8]) {
        let count = (self.width as usize * self.height as usize).min(dst_rgba.len() / 4);
        for i in 0..count {
            let off = i * 4;
            let sa = self.data[off + 3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let (sr, sg, sb) = match self.format {
                PixelFormat::Rgba8Premul => (
                    self.data[off] as f32,
                    self.data[off + 1] as f32,
                    self.data[off + 2] as f32,
                ),
                PixelFormat::Bgra8Premul => (
                    self.data[off + 2] as f32,
                    self.data[off + 1] as f32,
                    self.data[off] as f32,
                ),
            };
            let inv = 1.0 - sa;
            let da = dst_rgba[off + 3] as f32 / 255.0;
            let out_a = sa + da * inv;
            if out_a <= 1e-5 {
                continue;
            }
            // Premultiplied src over unpremultiplied dst.
            let dr = dst_rgba[off] as f32 * da;
            let dg = dst_rgba[off + 1] as f32 * da;
            let db = dst_rgba[off + 2] as f32 * da;
            dst_rgba[off] = ((sr + dr * inv) / out_a).round().clamp(0.0, 255.0) as u8;
            dst_rgba[off + 1] = ((sg + dg * inv) / out_a).round().clamp(0.0, 255.0) as u8;
            dst_rgba[off + 2] = ((sb + db * inv) / out_a).round().clamp(0.0, 255.0) as u8;
            dst_rgba[off + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Premultiplied `self OVER dst` between two same-size `RasterBuffer`s.
    pub fn composite_onto(&self, dst: &mut RasterBuffer, region: DirtyRect) {
        if region.is_empty() {
            return;
        }
        let x0 = region.x.min(self.width).min(dst.width) as usize;
        let y0 = region.y.min(self.height).min(dst.height) as usize;
        let x1 = (region.x + region.width).min(self.width).min(dst.width) as usize;
        let y1 = (region.y + region.height).min(self.height).min(dst.height) as usize;
        let s_stride = self.stride();
        let d_stride = dst.stride();
        let swap = self.format != dst.format;
        for y in y0..y1 {
            for x in x0..x1 {
                let si = y * s_stride + x * 4;
                let a = self.data[si + 3] as u32;
                if a == 0 {
                    continue;
                }
                let di = y * d_stride + x * 4;
                let (c0, c1, c2) = if swap {
                    (self.data[si + 2], self.data[si + 1], self.data[si])
                } else {
                    (self.data[si], self.data[si + 1], self.data[si + 2])
                };
                if a == 255 {
                    dst.data[di] = c0;
                    dst.data[di + 1] = c1;
                    dst.data[di + 2] = c2;
                    dst.data[di + 3] = 255;
                } else {
                    let k = 255 - a;
                    dst.data[di] =
                        (c0 as u32 + (dst.data[di] as u32 * k + 127) / 255).min(255) as u8;
                    dst.data[di + 1] =
                        (c1 as u32 + (dst.data[di + 1] as u32 * k + 127) / 255).min(255) as u8;
                    dst.data[di + 2] =
                        (c2 as u32 + (dst.data[di + 2] as u32 * k + 127) / 255).min(255) as u8;
                    dst.data[di + 3] =
                        (a + (dst.data[di + 3] as u32 * k + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// Encode this buffer as a valid straight-alpha RGBA PNG (uncompressed zlib blocks; zero deps).
    pub fn encode_png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.width as usize * 4 + 1) * self.height as usize);
        for y in 0..self.height as usize {
            raw.push(0); // filter type None
            for x in 0..self.width as usize {
                let off = (y * self.width as usize + x) * 4;
                let a = self.data[off + 3];
                let (pr, pg, pb) = match self.format {
                    PixelFormat::Rgba8Premul => {
                        (self.data[off], self.data[off + 1], self.data[off + 2])
                    }
                    PixelFormat::Bgra8Premul => {
                        (self.data[off + 2], self.data[off + 1], self.data[off])
                    }
                };
                if a == 0 {
                    raw.extend_from_slice(&[0, 0, 0, 0]);
                } else if a == 255 {
                    raw.extend_from_slice(&[pr, pg, pb, 255]);
                } else {
                    let af = a as f32 / 255.0;
                    raw.push((pr as f32 / af).round().clamp(0.0, 255.0) as u8);
                    raw.push((pg as f32 / af).round().clamp(0.0, 255.0) as u8);
                    raw.push((pb as f32 / af).round().clamp(0.0, 255.0) as u8);
                    raw.push(a);
                }
            }
        }
        let zlib = zlib_stored(&raw);
        let mut png = Vec::with_capacity(zlib.len() + 64);
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&self.width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&self.height.to_be_bytes());
        ihdr[8] = 8; // bit depth
        ihdr[9] = 6; // RGBA
        write_png_chunk(&mut png, b"IHDR", &ihdr);
        write_png_chunk(&mut png, b"IDAT", &zlib);
        write_png_chunk(&mut png, b"IEND", &[]);
        png
    }
}

// ---------------------------------------------------------------------------
// 1. Beer-Lambert Organic Wet-Ink Dab Rasterizer
// ---------------------------------------------------------------------------

/// Fast deterministic 2-D spatial paper-tooth noise in `[-1, 1]` for organic felt/marker edges.
#[inline]
fn paper_grain_2d(px: u32, py: u32, seed: u64) -> f64 {
    let mut h = (u64::from(px).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ (u64::from(py).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h & 0xFFFF) as f64 / 32767.5) - 1.0
}

/// Stamp one organic Beer-Lambert ink dab directly into a single-stroke
/// premultiplied `layer` buffer with subtle capillary rim enrichment and
/// speed-sensitive paper-tooth edge breakup.
#[allow(clippy::too_many_arguments)]
pub fn stamp_beer_lambert_dab(
    layer: &mut RasterBuffer,
    cx: f64,
    cy: f64,
    radius: f64,
    distance: f64,
    flow: f64,
    concentration: f64,
    color: Rgba,
    seed: u64,
) -> DirtyRect {
    if radius <= 0.05 || concentration <= 0.0 || flow <= 0.0 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
    let w_ref = (radius * 2.0).max(2.0);
    let n0 = ink_noise(distance, w_ref, seed, 0xA11C_E551_0000_0001);
    let n1 = ink_noise(distance * 3.7, w_ref, seed, 0xA11C_E551_0000_0002);
    let n_flow = ink_noise(distance, w_ref, seed, 0xA11C_E551_0000_0003);

    // Organic radius expansion + 0.5 px analytic AA guard
    let r_eff = radius * 1.15 * (1.0 + 0.12 * n0 + 0.025 * n1) + 0.5;
    let base_absorb = (1.0 + 0.10 * n_flow) * flow * concentration;
    // Fast flicks (low flow) reveal noticeable dry-brush paper tooth along outer rim.
    let dry_tooth = ((0.96 - flow) / 0.48).clamp(0.0, 0.38);

    let min_x = ((cx - r_eff).floor().max(0.0) as u32).min(layer.width);
    let min_y = ((cy - r_eff).floor().max(0.0) as u32).min(layer.height);
    let max_x = ((cx + r_eff).ceil().max(0.0) as u32).min(layer.width);
    let max_y = ((cy + r_eff).ceil().max(0.0) as u32).min(layer.height);
    if min_x >= max_x || min_y >= max_y {
        return DirtyRect::EMPTY;
    }

    let max_alpha = color.a as f64;
    let stride = layer.stride();
    let inv_r = 1.0 / r_eff.max(0.5);
    for py in min_y..max_y {
        let dy = (py as f64 + 0.5) - cy;
        let dy2 = dy * dy;
        for px in min_x..max_x {
            let dx = (px as f64 + 0.5) - cx;
            let dist = (dx * dx + dy2).sqrt();
            let mut edge_cov = (r_eff - dist).clamp(0.0, 1.0);
            if edge_cov <= 0.0 {
                continue;
            }
            let nr = (dist * inv_r).min(1.0);
            // Capillary rim absorption + faint natural felt grain near outer border.
            let rim = if nr > 0.64 {
                let u = ((nr - 0.64) / 0.30).clamp(0.0, 1.0);
                1.0 + 0.14 * (u * u * (3.0 - 2.0 * u))
            } else {
                1.0
            };
            if dry_tooth > 0.01 && nr > 0.56 {
                let g = 0.5 + 0.5 * paper_grain_2d(px, py, seed);
                edge_cov =
                    (edge_cov * (1.0 - dry_tooth * ((nr - 0.56) / 0.44) * g)).clamp(0.0, 1.0);
            }
            let transmittance = (-(base_absorb * rim)).exp();
            let idx = py as usize * stride + px as usize * 4;
            let a_old = layer.data[idx + 3] as f64 / 255.0;
            let norm_old = (a_old / max_alpha.max(1e-6)).clamp(0.0, 1.0);
            let a_accum = (1.0 - (1.0 - norm_old) * transmittance) * max_alpha;
            let a_new = a_old.max((edge_cov * max_alpha).min(a_accum));
            if a_new > a_old + 1e-4 {
                let af = a_new as f32;
                let shade = if nr > 0.72 { 0.94_f32 } else { 1.0_f32 };
                layer.write_premul(
                    idx,
                    (color.r * shade) * af,
                    (color.g * shade) * af,
                    (color.b * shade) * af,
                    af,
                );
            }
        }
    }

    DirtyRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// Stamp one anisotropic broad-chisel alcohol marker dab (`BrushNib::Marker`, Copic style)
/// with default horizontal stroke tangent.
#[allow(clippy::too_many_arguments)]
pub fn stamp_chisel_marker_dab(
    layer: &mut RasterBuffer,
    cx: f64,
    cy: f64,
    radius: f64,
    distance: f64,
    flow: f64,
    concentration: f64,
    color: Rgba,
    seed: u64,
) -> DirtyRect {
    stamp_chisel_marker_dab_oriented(
        layer,
        cx,
        cy,
        radius,
        distance,
        flow,
        concentration,
        color,
        seed,
        1.0,
        0.0,
    )
}

/// Stamp one anisotropic broad-chisel alcohol marker dab (`BrushNib::Marker`, Copic style)
/// aligned with stroke tangent `(tx, ty)`.
///
/// Crucially, caps each pixel's alpha by a **per-fiber bristle ceiling** along the cross-stroke
/// coordinate so overlapping consecutive dabs NEVER Beer-Lambert-flatten the visible felt-tip
/// bristle grooves into a solid plastic vector ribbon!
#[allow(clippy::too_many_arguments)]
pub fn stamp_chisel_marker_dab_oriented(
    layer: &mut RasterBuffer,
    cx: f64,
    cy: f64,
    radius: f64,
    distance: f64,
    flow: f64,
    concentration: f64,
    color: Rgba,
    seed: u64,
    tx: f64,
    ty: f64,
) -> DirtyRect {
    if radius <= 0.1 || concentration <= 0.0 || flow <= 0.0 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
    // Right-handed broad Copic chisel held at ~32° with crisp 3.2:1 aspect ratio.
    const M_COS: f64 = 0.848_048_096_156_426;
    const M_SIN: f64 = 0.529_919_264_233_204_9;

    let t_len = tx.hypot(ty);
    let (ux, uy) = if t_len > 1e-6 {
        (tx / t_len, ty / t_len)
    } else {
        (1.0, 0.0)
    };
    let (nx, ny) = (-uy, ux);

    let w_ref = (radius * 2.0).max(2.0);
    let n0 = ink_noise(distance, w_ref, seed, 0xC091_C001_0000_0001);
    let semi_broad = (radius * 1.62 * (1.0 + 0.08 * n0)).max(1.5);
    let semi_thin = (radius * 0.42 * (1.0 + 0.05 * n0)).max(0.85);
    let pad = semi_broad + 2.0;

    let min_x = ((cx - pad).floor().max(0.0) as u32).min(layer.width);
    let min_y = ((cy - pad).floor().max(0.0) as u32).min(layer.height);
    let max_x = ((cx + pad).ceil().max(0.0) as u32).min(layer.width);
    let max_y = ((cy + pad).ceil().max(0.0) as u32).min(layer.height);
    if min_x >= max_x || min_y >= max_y {
        return DirtyRect::EMPTY;
    }

    let phase1 = ((seed & 0xFF) as f64 / 255.0) * TAU;
    let phase2 = (((seed >> 8) & 0xFF) as f64 / 255.0) * TAU;
    let phase3 = (((seed >> 16) & 0xFF) as f64 / 255.0) * TAU;
    // Slight directional streak drift so fibers feel hand-swept along curves
    let drift = ink_noise(distance, w_ref * 6.0, seed, 0xC091_C002_0000_0007) * 0.14;

    let max_alpha = color.a as f64;
    let stride = layer.stride();
    for py in min_y..max_y {
        let dy = (py as f64 + 0.5) - cy;
        for px in min_x..max_x {
            let dx = (px as f64 + 0.5) - cx;
            // Project into slanted nib frame: u = along broad chisel blade, v = thin thickness
            let u = dx * M_SIN - dy * M_COS;
            let v = dx * M_COS + dy * M_SIN;
            let nu = (u / semi_broad).abs();
            let nv = (v / semi_thin).abs();
            if nu > 1.15 || nv > 1.45 {
                continue;
            }
            // Superellipse p=3.0 gives bold beveled marker corners!
            let se = (nu.powf(3.0) + nv.powf(3.0)).powf(1.0 / 3.0);
            let dist_px = (se - 1.0) * semi_thin.max(1.2);
            let mut edge_cov = (0.68 - dist_px).clamp(0.0, 1.0);
            if edge_cov <= 0.0 {
                continue;
            }

            // Cross-stroke bristle channel coordinate (follows the curve smoothly!)
            let across_stroke = ((dx * nx + dy * ny) / (radius * 1.18).max(1.0)).clamp(-1.1, 1.1);
            let u_nib = (u / semi_broad).clamp(-1.0, 1.0);
            let bristle_coord = (0.72 * across_stroke + 0.28 * u_nib + drift).clamp(-1.2, 1.2);

            // Multi-harmonic felt-bristle wave in [-1, 1]: produces crisp unmistakable marker channels!
            let wave = 0.52 * (bristle_coord * 15.5 + phase1).sin()
                + 0.31 * (bristle_coord * 31.0 + phase2).sin()
                + 0.17 * (bristle_coord * 53.0 + phase3).sin();
            let bristle_01 = (0.5 + 0.5 * wave).clamp(0.0, 1.0);

            // Capillary rim pooling along outer edges of the broad nib
            let rim_t = ((se - 0.66) / 0.30).clamp(0.0, 1.0);
            let rim_boost = rim_t * rim_t * (3.0 - 2.0 * rim_t);

            // Crisp dry paper-tooth breakup near outer felt border
            if se > 0.76 {
                let g = 0.5 + 0.5 * paper_grain_2d(px, py, seed ^ 0x55AA);
                edge_cov = (edge_cov * (1.0 - 0.28 * ((se - 0.76) / 0.24) * g)).clamp(0.0, 1.0);
            }

            // Per-fiber alpha ceiling prevents 9× dab overlap from flattening internal bristle texture!
            let fiber_ceiling = (0.62 + 0.34 * bristle_01 + 0.12 * rim_boost).clamp(0.54, 1.0);
            let pixel_cap = max_alpha * fiber_ceiling;

            let absorb =
                (flow * concentration * (0.78 + 0.44 * bristle_01) * (1.0 + 0.24 * rim_boost))
                    .max(0.06);
            let transmittance = (-absorb).exp();
            let idx = py as usize * stride + px as usize * 4;
            let a_old = layer.data[idx + 3] as f64 / 255.0;
            let norm_old = (a_old / pixel_cap.max(1e-6)).clamp(0.0, 1.0);
            let a_accum = (1.0 - (1.0 - norm_old) * transmittance) * pixel_cap;
            let a_new = a_old.max((edge_cov * pixel_cap).min(a_accum));
            if a_new > a_old + 1e-4 {
                let af = a_new as f32;
                // Distinct pigment richness along wet bristle ridges + subtle lighter streaks in valleys
                let shade =
                    (0.82 + 0.24 * (1.0 - bristle_01) - 0.11 * rim_boost).clamp(0.74, 1.08) as f32;
                layer.write_premul(
                    idx,
                    (color.r * shade).clamp(0.0, 1.0) * af,
                    (color.g * shade).clamp(0.0, 1.0) * af,
                    (color.b * shade).clamp(0.0, 1.0) * af,
                    af,
                );
            }
        }
    }
    DirtyRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// Rasterize an `InkStroke` with the anisotropic Copic broad-marker nib (`BrushNib::Marker`).
pub fn rasterize_marker_stroke(
    layer: &mut RasterBuffer,
    stroke: &[InkSample],
    elapsed_s: f64,
    dpr: f64,
    color: Rgba,
    seed: u64,
    concentration: f64,
) -> DirtyRect {
    if stroke.is_empty() || f64::from(stroke[0].t) > elapsed_s {
        return DirtyRect::EMPTY;
    }
    let mut dirty = DirtyRect::EMPTY;
    let mut dist = 0.0_f64;
    let p0 = stroke[0];
    let (init_tx, init_ty) = if stroke.len() >= 2 {
        (f64::from(stroke[1].x - p0.x), f64::from(stroke[1].y - p0.y))
    } else {
        (1.0, 0.0)
    };
    dirty = dirty.union(stamp_chisel_marker_dab_oriented(
        layer,
        f64::from(p0.x) * dpr,
        f64::from(p0.y) * dpr,
        (f64::from(p0.w) * 0.5 * dpr).max(0.6),
        0.0,
        1.25,
        concentration,
        color,
        seed,
        init_tx,
        init_ty,
    ));
    let mut carry = 0.0_f64;
    for seg in stroke.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let ta = f64::from(a.t);
        if ta > elapsed_s {
            break;
        }
        let tb = f64::from(b.t);
        let frac = if tb <= elapsed_s || tb <= ta {
            1.0
        } else {
            ((elapsed_s - ta) / (tb - ta)).clamp(0.0, 1.0)
        };
        let ax = f64::from(a.x) * dpr;
        let ay = f64::from(a.y) * dpr;
        let aw = f64::from(a.w) * dpr;
        let bx = ax + (f64::from(b.x) * dpr - ax) * frac;
        let by = ay + (f64::from(b.y) * dpr - ay) * frac;
        let bw = aw + (f64::from(b.w) * dpr - aw) * frac;
        let seg_len = (bx - ax).hypot(by - ay);
        if seg_len < 1e-4 {
            continue;
        }
        let tx = (bx - ax) / seg_len;
        let ty = (by - ay) / seg_len;
        let dt = ((tb - ta) * frac).max(1e-4);
        let speed_norm = ((seg_len / dpr) / dt / 1200.0).clamp(0.05, 1.6);
        let flow = (1.18 - 0.42 * speed_norm).clamp(0.45, 1.38);
        let r_avg = (0.25 * (aw + bw)).max(0.6);
        let step = (r_avg * 0.24).clamp(0.7, 2.2);
        let mut s = (step - carry).max(0.0);
        while s <= seg_len {
            let u = s / seg_len;
            dirty = dirty.union(stamp_chisel_marker_dab_oriented(
                layer,
                ax + (bx - ax) * u,
                ay + (by - ay) * u,
                (0.5 * (aw + (bw - aw) * u)).max(0.5),
                dist + s,
                flow,
                concentration,
                color,
                seed,
                tx,
                ty,
            ));
            s += step;
        }
        carry = (seg_len - (s - step)).max(0.0);
        dist += seg_len;
        if frac < 1.0 {
            dirty = dirty.union(stamp_chisel_marker_dab_oriented(
                layer,
                bx,
                by,
                (bw * 0.5).max(0.5),
                dist,
                flow,
                concentration,
                color,
                seed,
                tx,
                ty,
            ));
            break;
        }
    }
    dirty
}

/// Stamp an `InkStroke` (up to `elapsed_s`) into a single-stroke `RasterBuffer`
/// using Skydive's Beer-Lambert organic nib + subtle velocity-driven pigment flow.
pub fn rasterize_ink_stroke(
    layer: &mut RasterBuffer,
    stroke: &[InkSample],
    elapsed_s: f64,
    dpr: f64,
    color: Rgba,
    seed: u64,
    concentration: f64,
) -> DirtyRect {
    if stroke.is_empty() || f64::from(stroke[0].t) > elapsed_s {
        return DirtyRect::EMPTY;
    }
    let mut dirty = DirtyRect::EMPTY;
    let mut dist = 0.0_f64;

    if stroke.len() == 1 {
        let p = stroke[0];
        let r = (f64::from(p.w) * 0.5 * dpr).max(0.45);
        return stamp_beer_lambert_dab(
            layer,
            f64::from(p.x) * dpr,
            f64::from(p.y) * dpr,
            r,
            0.0,
            1.6,
            concentration,
            color,
            seed,
        );
    }

    let mut carry = 0.0_f64;
    // Stamp initial pen-down landing dab.
    let p0 = stroke[0];
    dirty = dirty.union(stamp_beer_lambert_dab(
        layer,
        f64::from(p0.x) * dpr,
        f64::from(p0.y) * dpr,
        (f64::from(p0.w) * 0.5 * dpr).max(0.35),
        0.0,
        1.15,
        concentration,
        color,
        seed,
    ));

    for seg in stroke.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let ta = f64::from(a.t);
        if ta > elapsed_s {
            break;
        }
        let tb = f64::from(b.t);
        let frac = if tb <= elapsed_s || tb <= ta {
            1.0
        } else {
            ((elapsed_s - ta) / (tb - ta)).clamp(0.0, 1.0)
        };
        let ax = f64::from(a.x) * dpr;
        let ay = f64::from(a.y) * dpr;
        let aw = f64::from(a.w) * dpr;
        let bx = ax + (f64::from(b.x) * dpr - ax) * frac;
        let by = ay + (f64::from(b.y) * dpr - ay) * frac;
        let bw = aw + (f64::from(b.w) * dpr - aw) * frac;

        let seg_len = (bx - ax).hypot(by - ay);
        if seg_len < 1e-4 {
            continue;
        }
        let dt = ((tb - ta) * frac).max(1e-4);
        let speed_norm = ((seg_len / dpr) / dt / 1200.0).clamp(0.05, 1.6);
        // Slower movement = richer pigment deposit; fast sweep = velvety dry flow.
        let flow = (1.35 - 0.52 * speed_norm).clamp(0.42, 1.55);

        let r_avg = (0.25 * (aw + bw)).max(0.45);
        // Dense dab spacing (~26% of radius, min 0.65 px) guarantees zero scalloping.
        let step = (r_avg * 0.26).clamp(0.65, 2.4);
        let mut s = (step - carry).max(0.0);
        while s <= seg_len {
            let u = s / seg_len;
            let x = ax + (bx - ax) * u;
            let y = ay + (by - ay) * u;
            let r = (0.5 * (aw + (bw - aw) * u)).max(0.32);
            dirty = dirty.union(stamp_beer_lambert_dab(
                layer,
                x,
                y,
                r,
                dist + s,
                flow,
                concentration,
                color,
                seed,
            ));
            s += step;
        }
        carry = (seg_len - (s - step)).max(0.0);
        dist += seg_len;
        if frac < 1.0 {
            // Stamp exact interpolated pen tip for silky sub-frame reveal.
            dirty = dirty.union(stamp_beer_lambert_dab(
                layer,
                bx,
                by,
                (bw * 0.5).max(0.32),
                dist,
                flow,
                concentration,
                color,
                seed,
            ));
            break;
        }
    }
    dirty
}

/// Incremental per-stroke ink layer.
/// Only newly revealed time slices are stamped on each animation tick, returning
/// the tight `DirtyRect` for partial `ID2D1Bitmap::CopyFromMemory` GPU upload.
#[derive(Debug, Clone)]
pub struct IncrementalInkLayer {
    pub buffer: RasterBuffer,
    last_elapsed: f64,
    carry_dist: Vec<f64>,
    carry_arc: Vec<f64>,
}

impl IncrementalInkLayer {
    pub fn new(width: u32, height: u32, format: PixelFormat) -> Self {
        Self {
            buffer: RasterBuffer::new(width, height, format),
            last_elapsed: -1.0,
            carry_dist: Vec::new(),
            carry_arc: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        self.last_elapsed = -1.0;
        self.carry_dist.clear();
        self.carry_arc.clear();
    }

    /// Advance rendering from `last_elapsed` to `elapsed_s` and return only the
    /// newly painted `DirtyRect`.
    pub fn advance(
        &mut self,
        strokes: &[InkStroke],
        elapsed_s: f64,
        dpr: f64,
        color: Rgba,
        seed: u64,
        concentration: f64,
    ) -> DirtyRect {
        if elapsed_s < self.last_elapsed {
            self.reset();
        }
        if self.carry_dist.len() != strokes.len() {
            self.carry_dist.resize(strokes.len(), 0.0);
            self.carry_arc.resize(strokes.len(), 0.0);
        }
        let prev_t = self.last_elapsed;
        let mut dirty = DirtyRect::EMPTY;
        for (idx, stroke) in strokes.iter().enumerate() {
            if stroke.is_empty() || f64::from(stroke[0].t) > elapsed_s {
                continue;
            }
            let s_seed = seed ^ ((idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let last_t = f64::from(stroke[stroke.len() - 1].t);
            if prev_t >= last_t {
                continue;
            }
            // Stamp segments intersecting `(prev_t, elapsed_s]`.
            if prev_t < f64::from(stroke[0].t) {
                let p0 = stroke[0];
                dirty = dirty.union(stamp_beer_lambert_dab(
                    &mut self.buffer,
                    f64::from(p0.x) * dpr,
                    f64::from(p0.y) * dpr,
                    (f64::from(p0.w) * 0.5 * dpr).max(0.35),
                    0.0,
                    1.15,
                    concentration,
                    color,
                    s_seed,
                ));
            }
            let mut seg_start_arc = 0.0_f64;
            for seg in stroke.windows(2) {
                let a = seg[0];
                let b = seg[1];
                let ta = f64::from(a.t);
                let tb = f64::from(b.t);
                let ax = f64::from(a.x) * dpr;
                let ay = f64::from(a.y) * dpr;
                let bx = f64::from(b.x) * dpr;
                let by = f64::from(b.y) * dpr;
                let full_len = (bx - ax).hypot(by - ay);
                if tb < prev_t {
                    seg_start_arc += full_len;
                    continue;
                }
                if ta > elapsed_s {
                    break;
                }
                let u0 = if tb <= ta || prev_t <= ta {
                    0.0
                } else {
                    ((prev_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                };
                let u1 = if tb <= ta || elapsed_s >= tb {
                    1.0
                } else {
                    ((elapsed_s - ta) / (tb - ta)).clamp(0.0, 1.0)
                };
                if u1 <= u0 {
                    seg_start_arc += full_len;
                    continue;
                }
                let aw = f64::from(a.w) * dpr;
                let bw = f64::from(b.w) * dpr;
                let sub_len = full_len * (u1 - u0);
                let dt = (tb - ta).max(1e-4);
                let speed_norm = ((full_len / dpr) / dt / 1200.0).clamp(0.05, 1.6);
                let flow = (1.35 - 0.52 * speed_norm).clamp(0.42, 1.55);
                let r_avg = (0.25 * (aw + bw)).max(0.45);
                let step = (r_avg * 0.26).clamp(0.65, 2.4);
                let n_steps = (sub_len / step).ceil().max(1.0) as usize;
                for k in 0..=n_steps {
                    let f = k as f64 / n_steps as f64;
                    let u = u0 + (u1 - u0) * f;
                    let x = ax + (bx - ax) * u;
                    let y = ay + (by - ay) * u;
                    let r = (0.5 * (aw + (bw - aw) * u)).max(0.32);
                    dirty = dirty.union(stamp_beer_lambert_dab(
                        &mut self.buffer,
                        x,
                        y,
                        r,
                        seg_start_arc + full_len * u,
                        flow,
                        concentration,
                        color,
                        s_seed,
                    ));
                }
                seg_start_arc += full_len;
            }
        }
        self.last_elapsed = elapsed_s;
        dirty
    }

    /// Advance an anisotropic Copic broad-marker (`BrushNib::Marker`) stroke
    /// from `last_elapsed` to `elapsed_s` and return only the newly painted `DirtyRect`.
    pub fn advance_marker(
        &mut self,
        strokes: &[InkStroke],
        elapsed_s: f64,
        dpr: f64,
        color: Rgba,
        seed: u64,
        concentration: f64,
    ) -> DirtyRect {
        if elapsed_s < self.last_elapsed {
            self.reset();
        }
        if self.carry_dist.len() != strokes.len() {
            self.carry_dist.resize(strokes.len(), 0.0);
            self.carry_arc.resize(strokes.len(), 0.0);
        }
        let prev_t = self.last_elapsed;
        let mut dirty = DirtyRect::EMPTY;
        for (idx, stroke) in strokes.iter().enumerate() {
            if stroke.is_empty() || f64::from(stroke[0].t) > elapsed_s {
                continue;
            }
            let s_seed = seed ^ ((idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let last_t = f64::from(stroke[stroke.len() - 1].t);
            if prev_t >= last_t {
                continue;
            }
            if prev_t < f64::from(stroke[0].t) {
                let p0 = stroke[0];
                let (itx, ity) = if stroke.len() >= 2 {
                    (f64::from(stroke[1].x - p0.x), f64::from(stroke[1].y - p0.y))
                } else {
                    (1.0, 0.0)
                };
                dirty = dirty.union(stamp_chisel_marker_dab_oriented(
                    &mut self.buffer,
                    f64::from(p0.x) * dpr,
                    f64::from(p0.y) * dpr,
                    (f64::from(p0.w) * 0.5 * dpr).max(0.6),
                    0.0,
                    1.25,
                    concentration,
                    color,
                    s_seed,
                    itx,
                    ity,
                ));
            }
            let mut seg_start_arc = 0.0_f64;
            for seg in stroke.windows(2) {
                let a = seg[0];
                let b = seg[1];
                let ta = f64::from(a.t);
                let tb = f64::from(b.t);
                let ax = f64::from(a.x) * dpr;
                let ay = f64::from(a.y) * dpr;
                let bx = f64::from(b.x) * dpr;
                let by = f64::from(b.y) * dpr;
                let full_len = (bx - ax).hypot(by - ay);
                if tb < prev_t {
                    seg_start_arc += full_len;
                    continue;
                }
                if ta > elapsed_s {
                    break;
                }
                let u0 = if tb <= ta || prev_t <= ta {
                    0.0
                } else {
                    ((prev_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                };
                let u1 = if tb <= ta || elapsed_s >= tb {
                    1.0
                } else {
                    ((elapsed_s - ta) / (tb - ta)).clamp(0.0, 1.0)
                };
                if u1 <= u0 {
                    seg_start_arc += full_len;
                    continue;
                }
                let tx = if full_len > 1e-4 {
                    (bx - ax) / full_len
                } else {
                    1.0
                };
                let ty = if full_len > 1e-4 {
                    (by - ay) / full_len
                } else {
                    0.0
                };
                let aw = f64::from(a.w) * dpr;
                let bw = f64::from(b.w) * dpr;
                let sub_len = full_len * (u1 - u0);
                let dt = (tb - ta).max(1e-4);
                let speed_norm = ((full_len / dpr) / dt / 1200.0).clamp(0.05, 1.6);
                let flow = (1.18 - 0.42 * speed_norm).clamp(0.45, 1.38);
                let r_avg = (0.25 * (aw + bw)).max(0.6);
                let step = (r_avg * 0.24).clamp(0.7, 2.2);
                let n_steps = (sub_len / step).ceil().max(1.0) as usize;
                for k in 0..=n_steps {
                    let f = k as f64 / n_steps as f64;
                    let u = u0 + (u1 - u0) * f;
                    dirty = dirty.union(stamp_chisel_marker_dab_oriented(
                        &mut self.buffer,
                        ax + (bx - ax) * u,
                        ay + (by - ay) * u,
                        (0.5 * (aw + (bw - aw) * u)).max(0.5),
                        seg_start_arc + full_len * u,
                        flow,
                        concentration,
                        color,
                        s_seed,
                        tx,
                        ty,
                    ));
                }
                seg_start_arc += full_len;
            }
        }
        self.last_elapsed = elapsed_s;
        dirty
    }
}

// ---------------------------------------------------------------------------
// 2. 4×4 MSAA Slanted Felt Chisel Highlighter (Fiber/Dwell)
// ---------------------------------------------------------------------------

/// Translucent slanted chisel-nib highlighter layer using 4×4 subpixel (16-bit)
/// coverage masks paired with a non-compounding `max` density buffer so overlapping
/// passes NEVER double-darken while displaying authentic diagonal `/` chisel cuts,
/// longitudinal felt-tip fiber striations, capillary edge wicking, and entry/exit dwell.
#[derive(Debug, Clone)]
pub struct ChiselHighlighterLayer {
    width: u32,
    height: u32,
    /// 16-bit 4×4 subpixel coverage mask per pixel.
    coverage: Vec<u16>,
    /// Quantized per-pixel physical ink density (`160` == 1.0× nominal); updated with `.max()`.
    density_q: Vec<u8>,
}

impl ChiselHighlighterLayer {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            coverage: vec![0; len],
            density_q: vec![0; len],
        }
    }

    pub fn clear(&mut self) {
        self.coverage.fill(0);
        self.density_q.fill(0);
    }

    /// Sweep a slanted chisel nib from `a` to `b` without per-stroke dwell boost
    /// (preserves exact idempotence across repeated identical passes).
    pub fn sweep_segment(
        &mut self,
        layer: &mut RasterBuffer,
        a: (f64, f64),
        b: (f64, f64),
        nib_width: f64,
        color: Rgba,
    ) -> DirtyRect {
        self.sweep_segment_textured(layer, a, b, nib_width, color, 0, false, false)
    }

    /// Sweep a slanted felt chisel highlighter segment with realistic ~25° diagonal
    /// wedge endcaps, longitudinal felt-fiber striations, capillary edge pooling,
    /// optional landing/lift-off ink dwell pooling, and subtle paper-tooth edges.
    #[allow(clippy::too_many_arguments)]
    pub fn sweep_segment_textured(
        &mut self,
        layer: &mut RasterBuffer,
        a: (f64, f64),
        b: (f64, f64),
        nib_width: f64,
        color: Rgba,
        seed: u64,
        dwell_start: bool,
        dwell_end: bool,
    ) -> DirtyRect {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let seg_len = dx.hypot(dy);
        // Consistent right-handed pen tilt (~25° off stroke normal) so both left-to-right
        // and right-to-left passes hold the chisel blade at the exact same physical hand slant.
        let (mut tx, mut ty) = if seg_len > 1e-6 {
            (dx / seg_len, dy / seg_len)
        } else {
            (1.0, 0.0)
        };
        if tx < -0.15 {
            tx = -tx;
            ty = -ty;
        }
        const SLANT_COS: f64 = 0.866_025_403_784_438_6; // cos(30°)
        const SLANT_SIN: f64 = 0.5; // sin(30°)
                                    // Flat chisel blade vector (tilted forward like a real Stabilo/Copic chisel tip)
        let blade_x = -ty * SLANT_COS + tx * SLANT_SIN;
        let blade_y = tx * SLANT_COS + ty * SLANT_SIN;
        // Thin thickness perpendicular to the blade
        let thick_x = blade_y;
        let thick_y = -blade_x;

        let hw = (nib_width * 0.085).clamp(1.1, 3.0);
        let hh = (nib_width * 0.5).max(0.5);
        let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
        let mut pts = Vec::with_capacity(8);
        for &(cx, cy) in &[a, b] {
            for &(lx, ly) in &local {
                pts.push((
                    cx + lx * thick_x + ly * blade_x,
                    cy + lx * thick_y + ly * blade_y,
                ));
            }
        }
        let hull = convex_hull_2d(&pts);
        if hull.len() < 3 {
            return DirtyRect::EMPTY;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(x, y) in &hull {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let ix0 = (min_x.floor().max(0.0) as u32).min(self.width);
        let iy0 = (min_y.floor().max(0.0) as u32).min(self.height);
        let ix1 = (max_x.ceil().max(0.0) as u32).min(self.width);
        let iy1 = (max_y.ceil().max(0.0) as u32).min(self.height);
        if ix0 >= ix1 || iy0 >= iy1 {
            return DirtyRect::EMPTY;
        }

        // Deterministic felt-fiber phases keyed to stroke seed (seed == 0 centers sin(0)==0).
        let (p1, p2, p3) = if seed == 0 {
            (0.0, 0.0, 0.0)
        } else {
            (
                ((seed & 0xFF) as f64 / 255.0) * TAU,
                (((seed >> 8) & 0xFF) as f64 / 255.0) * TAU,
                (((seed >> 16) & 0xFF) as f64 / 255.0) * TAU,
            )
        };
        let det = (tx * blade_y - ty * blade_x).abs().max(1e-5);
        let sign_det = if tx * blade_y - ty * blade_x >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let stride = layer.stride();
        let n = hull.len();

        for py in iy0..iy1 {
            let mut sub_spans = [(0i32, 0i32); 4];
            for (sub_y, span) in sub_spans.iter_mut().enumerate() {
                let sy = py as f64 + (sub_y as f64 + 0.5) * 0.25;
                let mut x_lo = f64::INFINITY;
                let mut x_hi = f64::NEG_INFINITY;
                for i in 0..n {
                    let (x0, y0) = hull[i];
                    let (x1, y1) = hull[(i + 1) % n];
                    let (ymin, ymax) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
                    if sy >= ymin && sy < ymax && (y1 - y0).abs() > 1e-9 {
                        let x = x0 + (sy - y0) * (x1 - x0) / (y1 - y0);
                        x_lo = x_lo.min(x);
                        x_hi = x_hi.max(x);
                    }
                }
                if x_lo <= x_hi {
                    let sx0 = ((x_lo * 4.0 - 0.5).ceil() as i32).clamp(0, (self.width * 4) as i32);
                    let sx1 = ((x_hi * 4.0 - 0.5).ceil() as i32).clamp(0, (self.width * 4) as i32);
                    *span = (sx0, sx1);
                }
            }

            let row_off = py as usize * self.width as usize;
            let pyc = py as f64 + 0.5;
            for px in ix0..ix1 {
                let bx0 = (px * 4) as i32;
                let bx1 = bx0 + 4;
                let mut mask: u16 = 0;
                for (sub_y, &(sx0, sx1)) in sub_spans.iter().enumerate() {
                    let c0 = sx0.max(bx0);
                    let c1 = sx1.min(bx1);
                    if c1 > c0 {
                        let bits = ((1u16 << (c1 - c0)) - 1) << (c0 - bx0);
                        mask |= bits << (sub_y * 4);
                    }
                }
                if mask == 0 {
                    continue;
                }
                // Compute normalized position across the flat chisel blade: v_norm in [-1, 1].
                let rx = (px as f64 + 0.5) - a.0;
                let ry = pyc - a.1;
                let v_px = ((tx * ry - ty * rx) / (det * sign_det)).clamp(-hh, hh);
                let v_norm = (v_px / hh).clamp(-1.0, 1.0);
                let av = v_norm.abs();

                let density = if seed == 0 && !dwell_start && !dwell_end {
                    1.0
                } else {
                    // 1. Pronounced longitudinal felt-tip bristle/fiber channels running ALONG the stroke!
                    let fiber = 1.0
                        + 0.135 * (v_norm * 13.5 + p1).sin()
                        + 0.080 * (v_norm * 29.0 + p2).sin()
                        + 0.042 * (v_norm * 47.0 + p3).sin();

                    // 2. Crisp capillary ink pooling along top/bottom rims of the flat chisel tip.
                    let edge_t = ((av - 0.62) / 0.32).clamp(0.0, 1.0);
                    let edge_pool = 1.0 + 0.26 * (edge_t * edge_t * (3.0 - 2.0 * edge_t));

                    // 3. Organic micro paper-tooth along the very outermost 16% edge.
                    let tooth = if av > 0.82 {
                        let g = 0.5 + 0.5 * paper_grain_2d(px, py, seed ^ 0x7711);
                        1.0 - 0.28 * ((av - 0.82) / 0.18) * g
                    } else {
                        1.0
                    };

                    // 4. Pen-down landing & lift-off ink dwell pooling at stroke ends!
                    let mut dwell = 1.0;
                    if dwell_start {
                        let ds = (px as f64 + 0.5 - a.0).hypot(pyc - a.1);
                        let u = (1.0 - ds / (nib_width * 0.60).max(8.0)).clamp(0.0, 1.0);
                        dwell += 0.28 * u * u;
                    }
                    if dwell_end {
                        let de = (px as f64 + 0.5 - b.0).hypot(pyc - b.1);
                        let u = (1.0 - de / (nib_width * 0.68).max(9.0)).clamp(0.0, 1.0);
                        dwell += 0.32 * u * u;
                    }

                    (fiber * edge_pool * tooth * dwell).clamp(0.50, 1.56)
                };
                let new_q = ((density * 160.0).round() as u32).clamp(1, 255) as u8;

                let cell_idx = row_off + px as usize;
                let merged_mask = self.coverage[cell_idx] | mask;
                let merged_q = self.density_q[cell_idx].max(new_q);
                if merged_mask != self.coverage[cell_idx] || merged_q != self.density_q[cell_idx] {
                    self.coverage[cell_idx] = merged_mask;
                    self.density_q[cell_idx] = merged_q;
                    let cov = merged_mask.count_ones() as f32 / 16.0;
                    let d_mul = merged_q as f32 / 160.0;
                    let a = (color.a * cov * d_mul).clamp(0.0, 0.92);
                    // Slightly richer warmer tone where translucent highlighter ink pools
                    let pool_enrich = (1.0 - 0.08 * (d_mul - 1.0).max(0.0)).clamp(0.86, 1.0);
                    let r = (color.r * (0.97 + 0.03 * pool_enrich)).clamp(0.0, 1.0);
                    let g = (color.g * pool_enrich).clamp(0.0, 1.0);
                    let b_col = (color.b * pool_enrich * pool_enrich).clamp(0.0, 1.0);
                    let idx = py as usize * stride + px as usize * 4;
                    layer.write_premul(idx, r * a, g * a, b_col * a, a);
                }
            }
        }

        DirtyRect {
            x: ix0,
            y: iy0,
            width: ix1 - ix0,
            height: iy1 - iy0,
        }
    }
}

fn convex_hull_2d(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
    if pts.len() <= 2 {
        return pts;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

// ---------------------------------------------------------------------------
// 3. Geometric Primitives, Glass Shadows & Two-Pass Marching-Ants Marquee
// ---------------------------------------------------------------------------

/// Signed distance to a rounded rectangle centered at `(cx, cy)` with half-extents `(hx, hy)`.
#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let r = r.min(hx).min(hy).max(0.0);
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

pub fn fill_rounded_rect(
    buf: &mut RasterBuffer,
    bounds: Bounds,
    radius: f32,
    color: Rgba,
) -> DirtyRect {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
    let x0 = ((bounds.x - 1.5).floor().max(0.0) as u32).min(buf.width);
    let y0 = ((bounds.y - 1.5).floor().max(0.0) as u32).min(buf.height);
    let x1 = ((bounds.x + bounds.width + 1.5).ceil().max(0.0) as u32).min(buf.width);
    let y1 = ((bounds.y + bounds.height + 1.5).ceil().max(0.0) as u32).min(buf.height);
    if x0 >= x1 || y0 >= y1 {
        return DirtyRect::EMPTY;
    }
    let cx = bounds.x + bounds.width * 0.5;
    let cy = bounds.y + bounds.height * 0.5;
    let hx = bounds.width * 0.5;
    let hy = bounds.height * 0.5;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hx, hy, radius);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                buf.blend_pixel(px, py, color, cov);
            }
        }
    }
    DirtyRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

pub fn stroke_rounded_rect(
    buf: &mut RasterBuffer,
    bounds: Bounds,
    radius: f32,
    stroke_width: f32,
    color: Rgba,
) -> DirtyRect {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || stroke_width <= 0.0 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
    let hw = stroke_width * 0.5;
    let pad = hw + 1.5;
    let x0 = ((bounds.x - pad).floor().max(0.0) as u32).min(buf.width);
    let y0 = ((bounds.y - pad).floor().max(0.0) as u32).min(buf.height);
    let x1 = ((bounds.x + bounds.width + pad).ceil().max(0.0) as u32).min(buf.width);
    let y1 = ((bounds.y + bounds.height + pad).ceil().max(0.0) as u32).min(buf.height);
    if x0 >= x1 || y0 >= y1 {
        return DirtyRect::EMPTY;
    }
    let cx = bounds.x + bounds.width * 0.5;
    let cy = bounds.y + bounds.height * 0.5;
    let hx = bounds.width * 0.5;
    let hy = bounds.height * 0.5;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hx, hy, radius).abs() - hw;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                buf.blend_pixel(px, py, color, cov);
            }
        }
    }
    DirtyRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// 6-layer geometric Gaussian shadow
/// (`[0.08, 0.24, 0.41, 0.61, 0.86, 1.30]`, `offset_y = 0.2 * blur_radius`).
pub fn draw_gaussian_box_shadow(
    buf: &mut RasterBuffer,
    bounds: Bounds,
    radius: f32,
    blur_radius: f32,
    alpha: f32,
) -> DirtyRect {
    const WEIGHTS: [f32; 6] = [0.08, 0.24, 0.41, 0.61, 0.86, 1.30];
    let offset_y = blur_radius * 0.2;
    let layer_alpha = (alpha * 0.22 / WEIGHTS.len() as f32).clamp(0.0, 0.16);
    let shade = Rgba {
        r: 0.02,
        g: 0.05,
        b: 0.10,
        a: layer_alpha,
    };
    let mut dirty = DirtyRect::EMPTY;
    for &w in WEIGHTS.iter().rev() {
        let expand = ((blur_radius * w - offset_y) * 0.5).max(0.0);
        let r = Bounds {
            x: bounds.x - expand,
            y: bounds.y - expand + offset_y,
            width: bounds.width + expand * 2.0,
            height: bounds.height + expand * 2.0,
        };
        dirty = dirty.union(fill_rounded_rect(buf, r, radius + expand, shade));
    }
    dirty
}

/// Draw a smooth antialiased line segment (optionally dashed with `[dash, gap]` and `phase`).
#[allow(clippy::too_many_arguments)]
pub fn stroke_segment(
    buf: &mut RasterBuffer,
    a: Point,
    b: Point,
    width: f32,
    color: Rgba,
    dash: Option<(f32, f32, f32)>,
) -> DirtyRect {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    let hw = (width * 0.5).max(0.35);
    let pad = hw + 1.5;
    let x0 = ((a.x.min(b.x) - pad).floor().max(0.0) as u32).min(buf.width);
    let y0 = ((a.y.min(b.y) - pad).floor().max(0.0) as u32).min(buf.height);
    let x1 = ((a.x.max(b.x) + pad).ceil().max(0.0) as u32).min(buf.width);
    let y1 = ((a.y.max(b.y) + pad).ceil().max(0.0) as u32).min(buf.height);
    if x0 >= x1 || y0 >= y1 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
    let inv_len2 = if len > 1e-5 { 1.0 / (len * len) } else { 0.0 };
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let t = if len > 1e-5 {
                (((fx - a.x) * dx + (fy - a.y) * dy) * inv_len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = a.x + dx * t;
            let cy = a.y + dy * t;
            let d = (fx - cx).hypot(fy - cy) - hw;
            let mut cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            if let Some((on, off, phase)) = dash {
                let period = (on + off).max(1.0);
                let s = (t * len + phase).rem_euclid(period);
                // Soft 0.75 px transition at dash ends
                let dash_cov = if s < on {
                    (s + 0.35).min(on - s + 0.35).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                cov *= dash_cov;
                if cov <= 0.0 {
                    continue;
                }
            }
            buf.blend_pixel(px, py, color, cov);
        }
    }
    DirtyRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// Draw a polyline with continuous dash phase across segments (for marching ants).
pub fn stroke_polyline_dashed(
    buf: &mut RasterBuffer,
    pts: &[Point],
    closed: bool,
    width: f32,
    color: Rgba,
    dash: Option<(f32, f32, f32)>,
) -> DirtyRect {
    if pts.len() < 2 {
        return DirtyRect::EMPTY;
    }
    let mut dirty = DirtyRect::EMPTY;
    let mut arc = 0.0_f32;
    let count = if closed { pts.len() } else { pts.len() - 1 };
    for i in 0..count {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let seg_dash = dash.map(|(on, off, phase)| (on, off, phase + arc));
        dirty = dirty.union(stroke_segment(buf, a, b, width, color, seg_dash));
        arc += (b.x - a.x).hypot(b.y - a.y);
    }
    dirty
}

/// Draw a high-contrast marquee selection: optional outside dim scrim, diagonal
/// critically-damped drag-sweep reveal, two-pass white-under-black `[4.0, 4.0]`
/// animated marching ants, 8 square resize handles, and optional `W × H` / label pill.
#[allow(clippy::too_many_arguments)]
pub fn draw_marquee(
    buf: &mut RasterBuffer,
    bounds: Bounds,
    lasso: &[Point],
    radius: f32,
    marching_ants: bool,
    handles: bool,
    dim_outside: f32,
    drag_sweep: bool,
    size_badge: bool,
    label: Option<&str>,
    accent: Rgba,
    elapsed_s: f64,
    dpr: f32,
    scale: f32,
) -> DirtyRect {
    let sweep = if drag_sweep {
        critically_damped_ease((elapsed_s / 0.42).clamp(0.0, 1.0), 7.0) as f32
    } else {
        1.0
    };
    let active = Bounds {
        x: bounds.x * dpr,
        y: bounds.y * dpr,
        width: (bounds.width * sweep.max(0.04)) * dpr,
        height: (bounds.height * sweep.max(0.04)) * dpr,
    };
    let r = radius * dpr;
    let mut dirty = DirtyRect::EMPTY;

    // 1. Optional outside scrim dimming everything outside the selection aperture.
    if dim_outside > 0.005 {
        let scrim = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: (dim_outside * sweep.min(1.0)).clamp(0.0, 0.85),
        };
        let cx = active.x + active.width * 0.5;
        let cy = active.y + active.height * 0.5;
        let hx = active.width * 0.5;
        let hy = active.height * 0.5;
        for py in 0..buf.height {
            let fy = py as f32 + 0.5;
            for px in 0..buf.width {
                let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
                let out_cov = (d + 0.5).clamp(0.0, 1.0);
                if out_cov > 0.0 {
                    buf.blend_pixel(px, py, scrim, out_cov);
                }
            }
        }
        dirty = DirtyRect {
            x: 0,
            y: 0,
            width: buf.width,
            height: buf.height,
        };
    }

    // 2. Subtle translucent interior tint.
    dirty = dirty.union(fill_rounded_rect(
        buf,
        active,
        r,
        accent.with_alpha(0.09 * sweep),
    ));

    // 3. Two-pass high-contrast marching ants (white solid + black [4,4] animated dash).
    let stroke_w = (1.6 * scale * dpr).max(1.25);
    let dash_len = 4.0 * scale * dpr;
    let march_phase = if marching_ants {
        -((elapsed_s * 24.0) as f32 * scale * dpr)
    } else {
        0.0
    };
    let outline_pts: Vec<Point> = if lasso.len() >= 3 {
        lasso
            .iter()
            .map(|p| Point {
                x: p.x * dpr,
                y: p.y * dpr,
            })
            .collect()
    } else {
        rounded_rect_polyline(active, r)
    };
    // Pass 1: crisp white base
    dirty = dirty.union(stroke_polyline_dashed(
        buf,
        &outline_pts,
        true,
        stroke_w + 0.8 * dpr,
        Rgba::WHITE.with_alpha(0.96),
        None,
    ));
    // Pass 2: black (or accent-tinted) [4.0, 4.0] marching dashes
    if marching_ants {
        dirty = dirty.union(stroke_polyline_dashed(
            buf,
            &outline_pts,
            true,
            stroke_w,
            Rgba::BLACK.with_alpha(0.95),
            Some((dash_len, dash_len, march_phase)),
        ));
    } else {
        dirty = dirty.union(stroke_polyline_dashed(
            buf,
            &outline_pts,
            true,
            stroke_w,
            accent,
            None,
        ));
    }

    // 4. 8-point selection handle squares (4 corners + 4 midpoints, double-pass).
    if handles && sweep >= 0.85 {
        let h_alpha = ((sweep - 0.85) / 0.15).clamp(0.0, 1.0);
        for (_, hrect) in selection_handle_rects(active, scale * dpr) {
            dirty = dirty.union(fill_rounded_rect(
                buf,
                hrect,
                1.5 * dpr,
                Rgba::WHITE.with_alpha(h_alpha),
            ));
            dirty = dirty.union(stroke_rounded_rect(
                buf,
                hrect,
                1.5 * dpr,
                (1.25 * dpr).max(1.0),
                accent.with_alpha(0.95 * h_alpha),
            ));
        }
    }

    // 5. Optional live `W × H` / label badge positioned cleanly above or below selection.
    if size_badge || label.is_some() {
        let dim_text = format!(
            "{}x{}",
            (bounds.width * sweep.max(0.04)).round() as u32,
            (bounds.height * sweep.max(0.04)).round() as u32
        );
        let text = match label {
            Some(l) if size_badge => format!("{l}  {dim_text}"),
            Some(l) => l.to_string(),
            None => dim_text,
        };
        let px_scale = (scale * dpr * 1.4).round().max(1.0) as u32;
        let pad_x = (8.0 * scale * dpr).round();
        let pad_y = (4.0 * scale * dpr).round();
        let tw = text.chars().count() as f32 * (6.0 * px_scale as f32);
        let th = 7.0 * px_scale as f32;
        let pill_w = tw + pad_x * 2.0;
        let pill_h = th + pad_y * 2.0;
        let pill_x = active.x.min((buf.width as f32 - pill_w - 4.0).max(0.0));
        let pill_y = if active.y >= pill_h + 8.0 * dpr {
            active.y - pill_h - 6.0 * dpr
        } else {
            (active.y + active.height + 6.0 * dpr).min((buf.height as f32 - pill_h - 4.0).max(0.0))
        };
        let pill = Bounds {
            x: pill_x,
            y: pill_y,
            width: pill_w,
            height: pill_h,
        };
        dirty = dirty.union(draw_gaussian_box_shadow(
            buf,
            pill,
            pill_h * 0.45,
            8.0 * dpr,
            0.8,
        ));
        dirty = dirty.union(fill_rounded_rect(
            buf,
            pill,
            pill_h * 0.45,
            Rgba::from_rgba8(18, 22, 30, 232),
        ));
        dirty = dirty.union(stroke_rounded_rect(
            buf,
            pill,
            pill_h * 0.45,
            (1.0 * dpr).max(1.0),
            accent.with_alpha(0.75),
        ));
        dirty = dirty.union(draw_bitmap_text(
            buf,
            &text,
            (pill.x + pad_x) as i32,
            (pill.y + pad_y) as i32,
            px_scale,
            Rgba::WHITE,
        ));
    }

    dirty
}

fn rounded_rect_polyline(b: Bounds, radius: f32) -> Vec<Point> {
    let r = radius.min(b.width * 0.5).min(b.height * 0.5).max(0.0);
    if r < 0.75 {
        return vec![
            Point { x: b.x, y: b.y },
            Point {
                x: b.x + b.width,
                y: b.y,
            },
            Point {
                x: b.x + b.width,
                y: b.y + b.height,
            },
            Point {
                x: b.x,
                y: b.y + b.height,
            },
        ];
    }
    let mut pts = Vec::with_capacity(28);
    let corners = [
        (b.x + b.width - r, b.y + r, -PI * 0.5, 0.0),
        (b.x + b.width - r, b.y + b.height - r, 0.0, PI * 0.5),
        (b.x + r, b.y + b.height - r, PI * 0.5, PI),
        (b.x + r, b.y + r, PI, PI * 1.5),
    ];
    for &(cx, cy, a0, a1) in &corners {
        for k in 0..=6 {
            let a = a0 + (a1 - a0) * (k as f64 / 6.0);
            pts.push(Point {
                x: cx + r * a.cos() as f32,
                y: cy + r * a.sin() as f32,
            });
        }
    }
    pts
}

// ---------------------------------------------------------------------------
// 4. Full Deterministic Frame Renderer (shared by StageCut, DComp Host & Tests)
// ---------------------------------------------------------------------------

/// Short natural pen-lift pause between sequential ink marks (fluid, one-sweep rhythm).
pub const INTER_MARK_GAP_S: f64 = 0.045;

/// Compute total sequential pen duration of all ink-bearing marks in `frame`.
pub fn frame_ink_duration(frame: &RenderFrame) -> f64 {
    let mut cursor = 0.0_f64;
    for item in &frame.items {
        if matches!(item, RenderedMark::Whiteboard { pull_out: true, .. }) && cursor < 0.22 {
            cursor = 0.22;
        }
        let d = mark_ink_duration(item);
        if d > 0.0 {
            if cursor > 0.0 {
                cursor += INTER_MARK_GAP_S;
            }
            cursor += d;
        }
    }
    cursor
}

/// Duration in seconds of one mark's `ink` strokes.
pub fn mark_ink_duration(item: &RenderedMark) -> f64 {
    let strokes = mark_ink_strokes(item);
    strokes
        .iter()
        .filter_map(|s| s.last().map(|p| f64::from(p.t)))
        .fold(0.0_f64, f64::max)
}

fn mark_ink_strokes(item: &RenderedMark) -> &[InkStroke] {
    match item {
        RenderedMark::Circle { ink, .. }
        | RenderedMark::Arrow { ink, .. }
        | RenderedMark::Underline { ink, .. }
        | RenderedMark::Freehand { ink, .. }
        | RenderedMark::Polyline { ink, .. }
        | RenderedMark::Brush { ink, .. }
        | RenderedMark::Rect { ink, .. }
        | RenderedMark::Line { ink, .. }
        | RenderedMark::Arc { ink, .. }
        | RenderedMark::Callout { ink, .. }
        | RenderedMark::Box3d { ink, .. } => ink,
        _ => &[],
    }
}

/// Active physical eraser tip currently wiping ink on screen (used by CPU and GPU hosts
/// to render a tactile tilted pink/white rubber eraser head instead of an invisible cut).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveEraserTip {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub angle_rad: f32,
}

fn eval_stroke_tip(strokes: &[InkStroke], local_t: f64, dpr: f64) -> Option<ActiveEraserTip> {
    for stroke in strokes {
        if stroke.is_empty() {
            continue;
        }
        let t0 = f64::from(stroke[0].t);
        let t_end = f64::from(stroke[stroke.len() - 1].t);
        if local_t < t0 || local_t > t_end + 0.08 {
            continue;
        }
        if stroke.len() == 1 || local_t >= t_end {
            let p = stroke[stroke.len() - 1];
            let prev = stroke[stroke.len().saturating_sub(2)];
            let ang = (f64::from(p.y - prev.y)).atan2(f64::from(p.x - prev.x));
            return Some(ActiveEraserTip {
                x: (f64::from(p.x) * dpr) as f32,
                y: (f64::from(p.y) * dpr) as f32,
                radius: ((f64::from(p.w) * 0.5 * dpr).max(6.0)) as f32,
                angle_rad: ang as f32,
            });
        }
        for pair in stroke.windows(2) {
            let ta = f64::from(pair[0].t);
            let tb = f64::from(pair[1].t);
            if local_t >= ta && local_t <= tb {
                let f = if tb <= ta {
                    1.0
                } else {
                    ((local_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                };
                let x = (f64::from(pair[0].x) + f64::from(pair[1].x - pair[0].x) * f) * dpr;
                let y = (f64::from(pair[0].y) + f64::from(pair[1].y - pair[0].y) * f) * dpr;
                let w = (f64::from(pair[0].w) + f64::from(pair[1].w - pair[0].w) * f) * dpr;
                let ang =
                    (f64::from(pair[1].y - pair[0].y)).atan2(f64::from(pair[1].x - pair[0].x));
                return Some(ActiveEraserTip {
                    x: x as f32,
                    y: y as f32,
                    radius: ((w * 0.5).max(6.0)) as f32,
                    angle_rad: ang as f32,
                });
            }
        }
    }
    None
}

fn draw_eraser_head(buf: &mut RasterBuffer, tip: ActiveEraserTip, dpr: f32) -> DirtyRect {
    let mut dirty = DirtyRect::EMPTY;
    let r = tip.radius.max(7.0 * dpr);
    // 1. Subtle dashed wipe halo showing exact erase footprint
    let ring_pts: Vec<Point> = (0..32)
        .map(|k| {
            let a = TAU * (k as f64 / 32.0);
            Point {
                x: tip.x + r * a.cos() as f32,
                y: tip.y + r * a.sin() as f32,
            }
        })
        .collect();
    dirty = dirty.union(stroke_polyline_dashed(
        buf,
        &ring_pts,
        true,
        (1.4 * dpr).max(1.0),
        Rgba::from_rgba8(236, 72, 153, 185),
        Some((4.0 * dpr, 3.0 * dpr, 0.0)),
    ));
    // 2. Tactile tilted dual-tone rubber eraser block (pink tip + paper sleeve)
    let ang = -0.58_f32; // natural right-hand tilt
    let (sa, ca) = ang.sin_cos();
    let xf = |lx: f32, ly: f32| Point {
        x: tip.x + lx * ca - ly * sa,
        y: tip.y + lx * sa + ly * ca,
    };
    let bw = (r * 1.15).clamp(11.0 * dpr, 24.0 * dpr);
    let bh = bw * 1.85;
    let pink = [
        xf(-bw * 0.5, 0.0),
        xf(bw * 0.5, 0.0),
        xf(bw * 0.5, -bh * 0.45),
        xf(-bw * 0.5, -bh * 0.45),
    ];
    let sleeve = [
        xf(-bw * 0.5, -bh * 0.45),
        xf(bw * 0.5, -bh * 0.45),
        xf(bw * 0.5, -bh),
        xf(-bw * 0.5, -bh),
    ];
    let full = [
        xf(-bw * 0.5, 0.0),
        xf(bw * 0.5, 0.0),
        xf(bw * 0.5, -bh),
        xf(-bw * 0.5, -bh),
    ];
    let shadow: Vec<Point> = full
        .iter()
        .map(|p| Point {
            x: p.x + 2.5 * dpr,
            y: p.y + 3.5 * dpr,
        })
        .collect();
    dirty = dirty.union(fill_polygon(buf, &shadow, Rgba::from_rgba8(0, 0, 0, 68)));
    dirty = dirty.union(fill_polygon(
        buf,
        &pink,
        Rgba::from_rgba8(244, 114, 182, 245),
    ));
    dirty = dirty.union(fill_polygon(
        buf,
        &sleeve,
        Rgba::from_rgba8(248, 250, 252, 248),
    ));
    dirty = dirty.union(stroke_polyline_dashed(
        buf,
        &full,
        true,
        (1.3 * dpr).max(1.0),
        Rgba::from_rgba8(30, 41, 59, 210),
        None,
    ));
    dirty
}

/// Exact unified geometry for a `RenderedMark::Callout` pill, shared across the
/// pure-Rust rasterizer, Windows Direct2D1 GPU overlay, and StageCut renderer so
/// pills, nested step circles, typography, and curved leaders align pixel-for-pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalloutLayout {
    pub pill: Bounds,
    pub badge_center: Point,
    pub badge_radius: f32,
    pub text_x: f32,
    pub text_right: f32,
    pub leader_start: Point,
    pub leader_control: Point,
}

/// Compute unified glass-pill placement for a `Callout` so `Left` / `Right` /
/// `Top` / `Bottom` pills stay completely clear of the anchored target UI.
#[allow(clippy::too_many_arguments)]
pub fn callout_pill_layout(
    anchor: Point,
    badge_center: Point,
    placement: Placement,
    label_chars: usize,
    scale: f32,
    dpr: f32,
    canvas_w: f32,
    canvas_h: f32,
) -> CalloutLayout {
    let s = scale.max(0.5) * dpr.max(0.5);
    let ax = anchor.x * dpr;
    let ay = anchor.y * dpr;
    let bx = badge_center.x * dpr;
    let by = badge_center.y * dpr;

    let ph = 34.0 * s;
    let badge_r = if label_chars > 0 { 11.5 * s } else { 15.0 * s };
    let pw = if label_chars > 0 {
        (ph + 16.0 * s + label_chars as f32 * 7.6 * s).max(86.0 * s)
    } else {
        ph
    };

    let (raw_x, raw_y) = match placement {
        Placement::Left => (bx - pw, by - ph * 0.5),
        Placement::Right => (bx, by - ph * 0.5),
        Placement::Top => (bx - pw * 0.5, by - ph * 0.5),
        Placement::Bottom => (bx - pw * 0.5, by - ph * 0.5),
    };
    let margin = 8.0 * dpr;
    let px = raw_x.clamp(margin, (canvas_w - pw - margin).max(margin));
    let py = raw_y.clamp(margin, (canvas_h - ph - margin).max(margin));
    let pill = Bounds {
        x: px,
        y: py,
        width: pw,
        height: ph,
    };
    let nested_badge = Point {
        x: px + ph * 0.5,
        y: py + ph * 0.5,
    };

    let leader_start = match placement {
        Placement::Left => Point {
            x: px + pw,
            y: py + ph * 0.5,
        },
        Placement::Right => Point {
            x: px,
            y: py + ph * 0.5,
        },
        Placement::Top => Point {
            x: ax.clamp(px + ph * 0.5, px + pw - ph * 0.5),
            y: py + ph,
        },
        Placement::Bottom => Point {
            x: ax.clamp(px + ph * 0.5, px + pw - ph * 0.5),
            y: py,
        },
    };
    let dx = ax - leader_start.x;
    let dy = ay - leader_start.y;
    let len = dx.hypot(dy).max(1.0);
    let lift = (len * 0.14).min(16.0 * s);
    let leader_control = Point {
        x: (leader_start.x + ax) * 0.5 - (dy / len) * lift,
        y: (leader_start.y + ay) * 0.5 + (dx / len) * lift,
    };

    CalloutLayout {
        pill,
        badge_center: nested_badge,
        badge_radius: badge_r,
        text_x: px + ph + 3.0 * s,
        text_right: px + pw - 12.0 * s,
        leader_start,
        leader_control,
    }
}

fn draw_feathered_spotlight(
    buf: &mut RasterBuffer,
    hole: Bounds,
    radius: f32,
    dim: f32,
    dpr: f32,
) -> DirtyRect {
    let h = Bounds {
        x: hole.x * dpr,
        y: hole.y * dpr,
        width: hole.width * dpr,
        height: hole.height * dpr,
    };
    let cx = h.x + h.width * 0.5;
    let cy = h.y + h.height * 0.5;
    let hx = h.width * 0.5;
    let hy = h.height * 0.5;
    let r = radius * dpr;
    let feather = (38.0 * dpr).max(20.0);
    let scrim = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: dim.clamp(0.0, 0.9),
    };
    let rim_col = Rgba::WHITE.with_alpha(0.06);
    for py in 0..buf.height {
        let fy = py as f32 + 0.5;
        for px in 0..buf.width {
            let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
            if d > -feather * 0.20 {
                let u = ((d + feather * 0.20) / feather).clamp(0.0, 1.0);
                let cov = u * u * (3.0 - 2.0 * u);
                if cov > 0.002 {
                    buf.blend_pixel(px, py, scrim, cov);
                }
            }
            let rim_d = d.abs();
            if rim_d < 1.25 * dpr {
                let rc = (1.0 - rim_d / (1.25 * dpr)).clamp(0.0, 1.0);
                buf.blend_pixel(px, py, rim_col, rc);
            }
        }
    }
    DirtyRect {
        x: 0,
        y: 0,
        width: buf.width,
        height: buf.height,
    }
}

#[inline]
fn quad_bezier(p0: Point, p1: Point, p2: Point, u: f32) -> Point {
    let inv = 1.0 - u;
    Point {
        x: inv * inv * p0.x + 2.0 * inv * u * p1.x + u * u * p2.x,
        y: inv * inv * p0.y + 2.0 * inv * u * p1.y + u * u * p2.y,
    }
}

/// Render an entire `RenderFrame` deterministically at `elapsed_s` into `buf`
/// (with scale factor `dpr` mapping logical surface coordinates to buffer pixels).
///
/// Marks with hand-drawn `ink` strokes replay sequentially one after another
/// with Beer-Lambert organic pigment absorption, while `chisel_highlighter`
/// brushes use 4×4 MSAA slanted felt chisel hulls and `marquee` marks render
/// diagonal drag-sweep + two-pass marching ants + 8 resize handles.
pub fn render_frame_at(
    frame: &RenderFrame,
    elapsed_s: f64,
    dpr: f32,
    buf: &mut RasterBuffer,
) -> DirtyRect {
    let mut dirty = DirtyRect::EMPTY;
    let dpr64 = f64::from(dpr);
    let accent_default = Rgba::from_hex(&frame.tokens.accent, 1.0);
    let stroke_default = Rgba::from_hex(&frame.tokens.stroke, 1.0);
    let mut seq_cursor = 0.0_f64;
    // Separate ink buffer active after a Whiteboard so `BrushNib::Eraser` wipes ink
    // without punching a hole through the whiteboard paper beneath it.
    let mut board_ink: Option<(RasterBuffer, DirtyRect)> = None;
    let mut active_eraser: Option<ActiveEraserTip> = None;

    // Pass 1: Silky feathered spotlights underneath everything else.
    for item in &frame.items {
        if let RenderedMark::Spotlight {
            hole, radius, dim, ..
        } = item
        {
            dirty = dirty.union(draw_feathered_spotlight(buf, *hole, *radius, *dim, dpr));
        }
    }

    // Pass 2: All foreground marks in z-order.
    for item in &frame.items {
        match item {
            RenderedMark::Spotlight { .. } => {}
            RenderedMark::Marquee {
                bounds,
                points,
                radius,
                marching_ants,
                handles,
                dim_outside,
                drag_sweep,
                size_badge,
                label,
                color,
                ..
            } => {
                let c = Rgba::from_hex(color, 1.0);
                dirty = dirty.union(draw_marquee(
                    buf,
                    *bounds,
                    points,
                    *radius,
                    *marching_ants,
                    *handles,
                    *dim_outside,
                    *drag_sweep,
                    *size_badge,
                    label.as_deref(),
                    c,
                    elapsed_s,
                    dpr,
                    frame.scale,
                ));
            }
            RenderedMark::Brush {
                id,
                segments,
                stroke_width,
                stroke_color,
                opacity,
                nib,
                ink,
                ..
            } => {
                let c = Rgba::from_hex(stroke_color, *opacity);
                let dur = mark_ink_duration(item);
                let local_t = if dur > 0.0 {
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    elapsed_s - start
                } else {
                    elapsed_s
                };
                if local_t < 0.0 {
                    continue;
                }
                if *nib == BrushNib::Eraser {
                    let target_buf: &mut RasterBuffer = if let Some((ref mut bi, _)) = board_ink {
                        bi
                    } else {
                        buf
                    };
                    let mut ed = DirtyRect::EMPTY;
                    if !ink.is_empty() {
                        for st in ink {
                            ed = ed.union(erase_ink_stroke(target_buf, st, local_t, dpr64));
                        }
                        if let Some(tip) = eval_stroke_tip(ink, local_t, dpr64) {
                            active_eraser = Some(tip);
                        }
                    } else {
                        let rad = (f64::from(*stroke_width) * 0.5 * dpr64).max(1.5);
                        for seg in segments {
                            for pair in seg.windows(2) {
                                ed = ed.union(erase_segment(
                                    target_buf,
                                    (f64::from(pair[0].x) * dpr64, f64::from(pair[0].y) * dpr64),
                                    (f64::from(pair[1].x) * dpr64, f64::from(pair[1].y) * dpr64),
                                    rad,
                                ));
                            }
                        }
                    }
                    if let Some((_, ref mut bd)) = board_ink {
                        *bd = bd.union(ed);
                    }
                    dirty = dirty.union(ed);
                } else if *nib == BrushNib::ChiselHighlighter {
                    let mut hi = ChiselHighlighterLayer::new(buf.width, buf.height);
                    let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                    let mut ld = DirtyRect::EMPTY;
                    let base_seed = seed_from_id(id);
                    if !ink.is_empty() {
                        for (si, stroke) in ink.iter().enumerate() {
                            let s_seed = base_seed ^ (si as u64 + 1);
                            let seg_count = stroke.len().saturating_sub(1);
                            for (pi, pair) in stroke.windows(2).enumerate() {
                                if f64::from(pair[0].t) > local_t {
                                    break;
                                }
                                let ta = f64::from(pair[0].t);
                                let tb = f64::from(pair[1].t);
                                let f = if tb <= local_t || tb <= ta {
                                    1.0
                                } else {
                                    ((local_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                                };
                                let ax = f64::from(pair[0].x) * dpr64;
                                let ay = f64::from(pair[0].y) * dpr64;
                                let bx = ax + (f64::from(pair[1].x) * dpr64 - ax) * f;
                                let by = ay + (f64::from(pair[1].y) * dpr64 - ay) * f;
                                ld = ld.union(hi.sweep_segment_textured(
                                    &mut layer,
                                    (ax, ay),
                                    (bx, by),
                                    f64::from(*stroke_width) * dpr64,
                                    c,
                                    s_seed,
                                    pi == 0,
                                    pi + 1 == seg_count && f >= 0.99,
                                ));
                            }
                        }
                    } else {
                        for (si, seg) in segments.iter().enumerate() {
                            let s_seed = base_seed ^ (si as u64 + 1);
                            let seg_count = seg.len().saturating_sub(1);
                            for (pi, pair) in seg.windows(2).enumerate() {
                                ld = ld.union(hi.sweep_segment_textured(
                                    &mut layer,
                                    (f64::from(pair[0].x) * dpr64, f64::from(pair[0].y) * dpr64),
                                    (f64::from(pair[1].x) * dpr64, f64::from(pair[1].y) * dpr64),
                                    f64::from(*stroke_width) * dpr64,
                                    c,
                                    s_seed,
                                    pi == 0,
                                    pi + 1 == seg_count,
                                ));
                            }
                        }
                    }
                    if let Some((ref mut bi, ref mut bd)) = board_ink {
                        layer.composite_onto(bi, ld);
                        *bd = bd.union(ld);
                    } else {
                        layer.composite_onto(buf, ld);
                    }
                    dirty = dirty.union(ld);
                } else if !ink.is_empty() {
                    let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                    let mut ld = DirtyRect::EMPTY;
                    let base_seed = seed_from_id(id);
                    for (si, stroke) in ink.iter().enumerate() {
                        let s_seed = base_seed ^ (si as u64 + 1);
                        let sd = if *nib == BrushNib::Marker {
                            rasterize_marker_stroke(
                                &mut layer, stroke, local_t, dpr64, c, s_seed, 1.38,
                            )
                        } else {
                            rasterize_ink_stroke(
                                &mut layer, stroke, local_t, dpr64, c, s_seed, 1.15,
                            )
                        };
                        ld = ld.union(sd);
                    }
                    if let Some((ref mut bi, ref mut bd)) = board_ink {
                        layer.composite_onto(bi, ld);
                        *bd = bd.union(ld);
                    } else {
                        layer.composite_onto(buf, ld);
                    }
                    dirty = dirty.union(ld);
                } else {
                    let mut sd_all = DirtyRect::EMPTY;
                    {
                        let target_buf: &mut RasterBuffer = if let Some((ref mut bi, _)) = board_ink
                        {
                            bi
                        } else {
                            buf
                        };
                        for seg in segments {
                            let scaled: Vec<Point> = seg
                                .iter()
                                .map(|p| Point {
                                    x: p.x * dpr,
                                    y: p.y * dpr,
                                })
                                .collect();
                            sd_all = sd_all.union(stroke_polyline_dashed(
                                target_buf,
                                &scaled,
                                false,
                                *stroke_width * dpr,
                                c,
                                None,
                            ));
                        }
                    }
                    if let Some((_, ref mut bd)) = board_ink {
                        *bd = bd.union(sd_all);
                    }
                    dirty = dirty.union(sd_all);
                }
            }
            RenderedMark::Rect {
                id,
                bounds,
                radius,
                fill,
                stroke,
                stroke_width,
                opacity,
                ink,
            } => {
                let b = Bounds {
                    x: bounds.x * dpr,
                    y: bounds.y * dpr,
                    width: bounds.width * dpr,
                    height: bounds.height * dpr,
                };
                if let Some(hex) = fill {
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        b,
                        *radius * dpr,
                        Rgba::from_hex(hex, *opacity),
                    ));
                }
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let c = stroke
                            .as_deref()
                            .map(|s| Rgba::from_hex(s, *opacity))
                            .unwrap_or(accent_default);
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        let base_seed = seed_from_id(id);
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                base_seed ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else if let Some(hex) = stroke {
                    dirty = dirty.union(stroke_rounded_rect(
                        buf,
                        b,
                        *radius * dpr,
                        *stroke_width * dpr,
                        Rgba::from_hex(hex, *opacity),
                    ));
                }
            }
            RenderedMark::Circle {
                id,
                bounds,
                stroke_width,
                perspective_tilt,
                color,
                ink,
            } => {
                let c = color
                    .as_deref()
                    .map(|hex| Rgba::from_hex(hex, 1.0))
                    .unwrap_or(accent_default);
                let tilt = perspective_tilt.clamp(0.0, 0.80);
                // When tilted in 3D space, cast a soft grounded contact shadow ellipse below!
                if tilt > 0.04 {
                    let cx = (bounds.x + bounds.width * 0.5) * dpr;
                    let cy = (bounds.y + bounds.height * (0.5 + 0.22 * tilt)) * dpr;
                    let rx = (bounds.width * 0.5 * (1.0 + 0.12 * tilt)) * dpr;
                    let ry =
                        ((bounds.height * (1.0 - 0.62 * tilt)).max(12.0 * frame.scale) * 0.5) * dpr;
                    let shadow_pts: Vec<Point> = (0..56)
                        .map(|k| {
                            let a = TAU * (k as f64 / 56.0);
                            Point {
                                x: cx + rx * 1.02 * a.cos() as f32,
                                y: cy + 8.0 * dpr + ry * 0.96 * a.sin() as f32,
                            }
                        })
                        .collect();
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &shadow_pts,
                        true,
                        (*stroke_width * 2.6 * dpr).max(4.0 * dpr),
                        Rgba::from_rgba8(0, 0, 0, 52),
                        None,
                    ));
                }
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else if tilt > 0.04 {
                    // Clean 3D perspective orbit ring: far/back arc thinner & faded, near/front bold & bright!
                    let cx = (bounds.x + bounds.width * 0.5) * dpr;
                    let cy = (bounds.y + bounds.height * (0.5 + 0.22 * tilt)) * dpr;
                    let rx = (bounds.width * 0.5 * (1.0 + 0.12 * tilt)) * dpr;
                    let ry =
                        ((bounds.height * (1.0 - 0.62 * tilt)).max(12.0 * frame.scale) * 0.5) * dpr;
                    let steps = 72usize;
                    for k in 0..steps {
                        let a0 = TAU * (k as f64 / steps as f64);
                        let a1 = TAU * ((k + 1) as f64 / steps as f64);
                        let amid = 0.5 * (a0 + a1);
                        // sin(amid) > 0 is the front/near bottom half; < 0 is the far/back top half.
                        let depth_01 = (0.5 + 0.5 * amid.sin()) as f32;
                        let seg_w = (*stroke_width * dpr * (0.62 + 0.88 * depth_01)).max(1.2);
                        let seg_a = 0.42 + 0.58 * depth_01;
                        dirty = dirty.union(stroke_segment(
                            buf,
                            Point {
                                x: cx + rx * a0.cos() as f32,
                                y: cy + ry * a0.sin() as f32,
                            },
                            Point {
                                x: cx + rx * a1.cos() as f32,
                                y: cy + ry * a1.sin() as f32,
                            },
                            seg_w,
                            c.with_alpha(c.a * seg_a),
                            None,
                        ));
                    }
                } else {
                    let cx = (bounds.x + bounds.width * 0.5) * dpr;
                    let cy = (bounds.y + bounds.height * 0.5) * dpr;
                    let rx = (bounds.width * 0.5) * dpr;
                    let ry = (bounds.height * 0.5) * dpr;
                    let steps = 72usize;
                    let pts: Vec<Point> = (0..steps)
                        .map(|k| {
                            let a = TAU * (k as f64 / steps as f64);
                            Point {
                                x: cx + rx * a.cos() as f32,
                                y: cy + ry * a.sin() as f32,
                            }
                        })
                        .collect();
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &pts,
                        true,
                        *stroke_width * dpr,
                        c,
                        None,
                    ));
                }
            }
            RenderedMark::Arrow {
                id,
                from,
                to,
                stroke_width,
                elevation,
                color,
                ink,
            } => {
                let c = color
                    .as_deref()
                    .map(|hex| Rgba::from_hex(hex, 1.0))
                    .unwrap_or(accent_default);
                let a = Point {
                    x: from.x * dpr,
                    y: from.y * dpr,
                };
                let b = Point {
                    x: to.x * dpr,
                    y: to.y * dpr,
                };
                // 3D soaring ground shadow along the base chord whenever `elevation > 0.5`!
                if *elevation > 0.5 {
                    let shadow_a = Point {
                        x: a.x + 2.0 * dpr,
                        y: a.y + 6.0 * dpr,
                    };
                    let shadow_b = Point {
                        x: b.x + 2.0 * dpr,
                        y: b.y + 6.0 * dpr,
                    };
                    dirty = dirty.union(stroke_segment(
                        buf,
                        shadow_a,
                        shadow_b,
                        (*stroke_width * 2.8 * dpr).max(6.0 * dpr),
                        Rgba::from_rgba8(0, 0, 0, 44),
                        None,
                    ));
                    dirty = dirty.union(stroke_segment(
                        buf,
                        shadow_a,
                        shadow_b,
                        (*stroke_width * 1.4 * dpr).max(3.0 * dpr),
                        Rgba::from_rgba8(0, 0, 0, 42),
                        None,
                    ));
                }
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        if let Some((ref mut bi, ref mut bd)) = board_ink {
                            layer.composite_onto(bi, ld);
                            *bd = bd.union(ld);
                        } else {
                            layer.composite_onto(buf, ld);
                        }
                        dirty = dirty.union(ld);
                    }
                } else {
                    // Sleek solid notched dart arrow with ambient drop shadow & crisp filled head!
                    let dist = (b.x - a.x).hypot(b.y - a.y).max(1.0);
                    let lift = if *elevation > 0.5 {
                        *elevation * dpr
                    } else {
                        0.0
                    };
                    let ctrl = Point {
                        x: (a.x + b.x) * 0.5,
                        y: (a.y + b.y) * 0.5 - lift,
                    };
                    let head_len = ((*stroke_width * 5.2 * dpr).clamp(16.0 * dpr, 32.0 * dpr))
                        .min(dist * 0.42);
                    let head_half_w = head_len * 0.46;
                    let notch_depth = head_len * 0.74;

                    // Compute arrival tangent at tip `b`
                    let prev_pt = if lift > 0.5 {
                        quad_bezier(a, ctrl, b, 0.92)
                    } else {
                        a
                    };
                    let tdx = b.x - prev_pt.x;
                    let tdy = b.y - prev_pt.y;
                    let tlen = tdx.hypot(tdy).max(1.0);
                    let (ux, uy) = (tdx / tlen, tdy / tlen);
                    let (px, py) = (-uy, ux);

                    // Stop shaft cleanly inside the notched arrowhead base so shaft never pokes through tip
                    let shaft_end = Point {
                        x: b.x - ux * (notch_depth * 0.92),
                        y: b.y - uy * (notch_depth * 0.92),
                    };
                    let steps = if lift > 0.5 { 36usize } else { 2usize };
                    let shaft_pts: Vec<Point> = (0..=steps)
                        .map(|k| {
                            let u = k as f32 / steps as f32;
                            if lift > 0.5 {
                                quad_bezier(a, ctrl, shaft_end, u)
                            } else {
                                Point {
                                    x: a.x + (shaft_end.x - a.x) * u,
                                    y: a.y + (shaft_end.y - a.y) * u,
                                }
                            }
                        })
                        .collect();

                    let head_poly = [
                        b,
                        Point {
                            x: b.x - ux * head_len + px * head_half_w,
                            y: b.y - uy * head_len + py * head_half_w,
                        },
                        Point {
                            x: b.x - ux * notch_depth,
                            y: b.y - uy * notch_depth,
                        },
                        Point {
                            x: b.x - ux * head_len - px * head_half_w,
                            y: b.y - uy * head_len - py * head_half_w,
                        },
                    ];
                    let shaft_w = (*stroke_width * 1.45 * dpr).max(2.6 * dpr);

                    // Subtle dark shadow + luminous halo for crisp separation on any background
                    let sh_pts: Vec<Point> = shaft_pts
                        .iter()
                        .map(|p| Point {
                            x: p.x + 1.5 * dpr,
                            y: p.y + 2.5 * dpr,
                        })
                        .collect();
                    let sh_head: Vec<Point> = head_poly
                        .iter()
                        .map(|p| Point {
                            x: p.x + 1.5 * dpr,
                            y: p.y + 2.5 * dpr,
                        })
                        .collect();
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &sh_pts,
                        false,
                        shaft_w + 2.0 * dpr,
                        Rgba::from_rgba8(0, 0, 0, 88),
                        None,
                    ));
                    dirty = dirty.union(fill_polygon(buf, &sh_head, Rgba::from_rgba8(0, 0, 0, 96)));
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &shaft_pts,
                        false,
                        shaft_w + 4.5 * dpr,
                        c.with_alpha(c.a * 0.18),
                        None,
                    ));
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf, &shaft_pts, false, shaft_w, c, None,
                    ));
                    dirty = dirty.union(fill_polygon(buf, &head_poly, c));
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &head_poly,
                        true,
                        (1.1 * dpr).max(1.0),
                        Rgba::WHITE.with_alpha(0.32),
                        None,
                    ));
                }
            }
            RenderedMark::Underline {
                id,
                from,
                to,
                stroke_width,
                color,
                ink,
            } => {
                let c = color
                    .as_deref()
                    .map(|hex| Rgba::from_hex(hex, 1.0))
                    .unwrap_or(accent_default);
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else {
                    dirty = dirty.union(stroke_segment(
                        buf,
                        Point {
                            x: from.x * dpr,
                            y: from.y * dpr,
                        },
                        Point {
                            x: to.x * dpr,
                            y: to.y * dpr,
                        },
                        *stroke_width * dpr,
                        c,
                        None,
                    ));
                }
            }
            RenderedMark::Line {
                id,
                from,
                to,
                stroke_width,
                color,
                opacity,
                dashed,
                ink,
                ..
            } => {
                let c = Rgba::from_hex(color, *opacity);
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else {
                    let p0 = Point {
                        x: from.x * dpr,
                        y: from.y * dpr,
                    };
                    let p1 = Point {
                        x: to.x * dpr,
                        y: to.y * dpr,
                    };
                    let dash = dashed.then_some((6.5 * dpr, 5.0 * dpr, 0.0));
                    dirty = dirty.union(stroke_segment(
                        buf,
                        p0,
                        p1,
                        (*stroke_width + 4.0) * dpr,
                        c.with_alpha(c.a * 0.14),
                        dash,
                    ));
                    dirty = dirty.union(stroke_segment(buf, p0, p1, *stroke_width * dpr, c, dash));
                    // Precision redline end-cap ticks (|--- ---|)
                    let dx = p1.x - p0.x;
                    let dy = p1.y - p0.y;
                    let len = dx.hypot(dy).max(1.0);
                    let nx = -dy / len * (5.5 * frame.scale * dpr);
                    let ny = dx / len * (5.5 * frame.scale * dpr);
                    for end in [p0, p1] {
                        dirty = dirty.union(stroke_segment(
                            buf,
                            Point {
                                x: end.x - nx,
                                y: end.y - ny,
                            },
                            Point {
                                x: end.x + nx,
                                y: end.y + ny,
                            },
                            (*stroke_width * 0.85 * dpr).max(1.2),
                            c.with_alpha(c.a * 0.9),
                            None,
                        ));
                    }
                }
            }
            RenderedMark::Arc {
                id,
                center,
                radius,
                start_degrees,
                end_degrees,
                stroke_width,
                color,
                opacity,
                ink,
                ..
            } => {
                let c = Rgba::from_hex(color, *opacity);
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else {
                    let reveal =
                        critically_damped_ease((elapsed_s / 0.36).clamp(0.0, 1.0), 7.0) as f32;
                    let a0 = start_degrees.to_radians();
                    let a1 = (start_degrees + (end_degrees - start_degrees) * reveal).to_radians();
                    let steps = 56usize;
                    let pts: Vec<Point> = (0..=steps)
                        .map(|k| {
                            let a = a0 + (a1 - a0) * (k as f32 / steps as f32);
                            Point {
                                x: (center.x + radius * a.cos()) * dpr,
                                y: (center.y + radius * a.sin()) * dpr,
                            }
                        })
                        .collect();
                    // Soft ambient bloom + crisp core arc + glowing tip dot
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &pts,
                        false,
                        (*stroke_width + 5.5) * dpr,
                        c.with_alpha(c.a * 0.16),
                        None,
                    ));
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &pts,
                        false,
                        *stroke_width * dpr,
                        c,
                        None,
                    ));
                    if let Some(&tip) = pts.last() {
                        let tr = (*stroke_width * 0.95 * dpr).max(3.0 * dpr);
                        dirty = dirty.union(fill_rounded_rect(
                            buf,
                            Bounds {
                                x: tip.x - tr,
                                y: tip.y - tr,
                                width: tr * 2.0,
                                height: tr * 2.0,
                            },
                            tr,
                            Rgba::WHITE.with_alpha(0.95),
                        ));
                    }
                }
            }
            RenderedMark::Freehand {
                id,
                segments,
                stroke_width,
                ink,
            }
            | RenderedMark::Polyline {
                id,
                segments,
                stroke_width,
                ink,
            } => {
                let c = stroke_default;
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else {
                    for seg in segments {
                        let pts: Vec<Point> = seg
                            .iter()
                            .map(|p| Point {
                                x: p.x * dpr,
                                y: p.y * dpr,
                            })
                            .collect();
                        dirty = dirty.union(stroke_polyline_dashed(
                            buf,
                            &pts,
                            false,
                            *stroke_width * dpr,
                            c,
                            None,
                        ));
                    }
                }
            }
            RenderedMark::Ripple {
                center,
                radius,
                duration_ms,
                animated,
                color,
                stroke_width,
                ..
            } => {
                let c = Rgba::from_hex(color, 1.0);
                let dur = (*duration_ms as f64 / 1000.0).max(0.15);
                let u = if *animated {
                    (elapsed_s % (dur + 0.35)) / dur
                } else {
                    0.45
                };
                if u < 1.0 || !*animated {
                    let pop = spring_pop_scale(u.min(1.0)) as f32;
                    let r = (*radius * (0.28 + 0.72 * pop)) * dpr;
                    let alpha = (1.0 - u.min(1.0) as f32).powf(1.2);
                    // Soft luminous radial pulse fill
                    let fill_a = alpha * 0.20;
                    if fill_a > 0.01 {
                        dirty = dirty.union(fill_rounded_rect(
                            buf,
                            Bounds {
                                x: center.x * dpr - r,
                                y: center.y * dpr - r,
                                width: r * 2.0,
                                height: r * 2.0,
                            },
                            r,
                            c.with_alpha(fill_a),
                        ));
                    }
                    // Primary expanding ring + delayed secondary echo ring
                    for (phase_shift, w_mul, a_mul) in [(0.0_f64, 1.3, 1.0_f32), (0.18, 0.8, 0.55)]
                    {
                        let uu = u - phase_shift;
                        if uu > 0.0 && uu < 1.0 {
                            let rr = (*radius * (0.28 + 0.72 * spring_pop_scale(uu) as f32)) * dpr;
                            let aa = (1.0 - uu as f32).powf(1.2) * a_mul;
                            let pts: Vec<Point> = (0..56)
                                .map(|k| {
                                    let a = TAU * (k as f64 / 56.0);
                                    Point {
                                        x: center.x * dpr + rr * a.cos() as f32,
                                        y: center.y * dpr + rr * a.sin() as f32,
                                    }
                                })
                                .collect();
                            dirty = dirty.union(stroke_polyline_dashed(
                                buf,
                                &pts,
                                true,
                                (*stroke_width * w_mul * dpr).max(1.2),
                                c.with_alpha(aa),
                                None,
                            ));
                        }
                    }
                    let ray_opacity = (1.0 - (u / 0.85).clamp(0.0, 1.0)).powf(1.4) as f32;
                    if ray_opacity > 0.02 {
                        let r0 = (*radius * (0.38 + 0.44 * u as f32)) * dpr;
                        let r1 = (*radius * (0.60 + 0.44 * u as f32)) * dpr;
                        for k in 0..8 {
                            let ang = TAU * (k as f64 / 8.0) + 0.25;
                            let (sa, ca) = ang.sin_cos();
                            dirty = dirty.union(stroke_segment(
                                buf,
                                Point {
                                    x: center.x * dpr + r0 * ca as f32,
                                    y: center.y * dpr + r0 * sa as f32,
                                },
                                Point {
                                    x: center.x * dpr + r1 * ca as f32,
                                    y: center.y * dpr + r1 * sa as f32,
                                },
                                (*stroke_width * 0.9 * dpr).max(1.2),
                                c.with_alpha(ray_opacity * 0.9),
                                None,
                            ));
                        }
                    }
                }
            }
            RenderedMark::Platter {
                bounds,
                tint,
                radius,
                ..
            } => {
                let pop = {
                    let decay = (-SKYDIVE_SPRING_ALPHA * elapsed_s.max(0.0)).exp();
                    let s =
                        1.0 - decay * (SKYDIVE_SPRING_OMEGA_D * elapsed_s.max(0.0)).cos() * 0.06;
                    s.clamp(0.92, 1.04) as f32
                };
                let b = Bounds {
                    x: (bounds.x + bounds.width * (1.0 - pop) * 0.5) * dpr,
                    y: (bounds.y + bounds.height * (1.0 - pop) * 0.5) * dpr,
                    width: bounds.width * pop * dpr,
                    height: bounds.height * pop * dpr,
                };
                dirty = dirty.union(draw_gaussian_box_shadow(
                    buf,
                    b,
                    *radius * dpr,
                    16.0 * dpr,
                    0.92,
                ));
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    b,
                    *radius * dpr,
                    Rgba::from_hex(tint, 0.92),
                ));
                dirty = dirty.union(stroke_rounded_rect(
                    buf,
                    b,
                    *radius * dpr,
                    (1.0 * dpr).max(1.0),
                    Rgba::WHITE.with_alpha(0.22),
                ));
            }
            RenderedMark::Pointer {
                position,
                angle,
                color,
                state,
                ..
            } => {
                let sc = frame.scale
                    * dpr
                    * if matches!(state, crate::presentation::PointerState::Press) {
                        0.91
                    } else {
                        1.0
                    };
                let rad = angle.to_radians();
                let (sa, ca) = rad.sin_cos();
                let raw = [
                    (0.0_f32, 0.0_f32),
                    (0.0, 22.0),
                    (6.0, 17.0),
                    (10.5, 26.0),
                    (14.5, 24.2),
                    (10.0, 15.2),
                    (17.8, 15.2),
                ];
                let pts: Vec<Point> = raw
                    .iter()
                    .map(|&(lx, ly)| Point {
                        x: position.x * dpr + (lx * ca - ly * sa) * sc,
                        y: position.y * dpr + (lx * sa + ly * ca) * sc,
                    })
                    .collect();
                dirty = dirty.union(fill_polygon(buf, &pts, Rgba::from_hex(color, 1.0)));
                dirty = dirty.union(stroke_polyline_dashed(
                    buf,
                    &pts,
                    true,
                    (1.6 * dpr).max(1.0),
                    Rgba::from_rgba8(11, 13, 18, 235),
                    None,
                ));
            }
            RenderedMark::Gesture {
                from,
                to,
                duration_ms,
                animated,
                stroke_width,
                ghost_pointer,
                ..
            } => {
                let p0 = Point {
                    x: from.x * dpr,
                    y: from.y * dpr,
                };
                let p2 = Point {
                    x: to.x * dpr,
                    y: to.y * dpr,
                };
                let dx = p2.x - p0.x;
                let dy = p2.y - p0.y;
                let dist = dx.hypot(dy).max(1.0);
                let lift = (dist * 0.16).min(54.0 * frame.scale * dpr);
                // Arch naturally upward on screen (negative Y)
                let (mut nx, mut ny) = (-dy / dist, dx / dist);
                if ny > 0.0 {
                    nx = -nx;
                    ny = -ny;
                }
                let ctrl = Point {
                    x: (p0.x + p2.x) * 0.5 + nx * lift,
                    y: (p0.y + p2.y) * 0.5 + ny * lift,
                };
                let steps = 36usize;
                let pts: Vec<Point> = (0..=steps)
                    .map(|k| quad_bezier(p0, ctrl, p2, k as f32 / steps as f32))
                    .collect();
                // Soft luminous guide curve + subtle dashed track
                dirty = dirty.union(stroke_polyline_dashed(
                    buf,
                    &pts,
                    false,
                    (*stroke_width * 2.4 * dpr).max(4.0 * dpr),
                    accent_default.with_alpha(0.14),
                    None,
                ));
                dirty = dirty.union(stroke_polyline_dashed(
                    buf,
                    &pts,
                    false,
                    (*stroke_width * 0.95 * dpr).max(1.8 * dpr),
                    accent_default.with_alpha(0.72),
                    Some((6.0 * dpr, 5.0 * dpr, -(elapsed_s * 18.0) as f32)),
                ));
                // Clean directional chevron at destination
                let prev = pts[steps.saturating_sub(2)];
                let tdx = p2.x - prev.x;
                let tdy = p2.y - prev.y;
                let tlen = tdx.hypot(tdy).max(1.0);
                let (ux, uy) = (tdx / tlen, tdy / tlen);
                let head = (9.5 * frame.scale * dpr).max(7.0);
                for side in [-1.0_f32, 1.0] {
                    let (sa, ca) = (side * 0.52_f32).sin_cos();
                    let hx = p2.x - (ux * ca - uy * sa) * head;
                    let hy = p2.y - (ux * sa + uy * ca) * head;
                    dirty = dirty.union(stroke_segment(
                        buf,
                        p2,
                        Point { x: hx, y: hy },
                        (*stroke_width * 1.05 * dpr).max(1.8 * dpr),
                        accent_default,
                        None,
                    ));
                }
                // Animated frosted drag puck gliding along the curved arc
                let puck_pt = if *animated {
                    let dur = (*duration_ms as f64 / 1000.0).max(0.4);
                    let u = critically_damped_ease((elapsed_s % (dur + 0.5)) / dur, 7.0) as f32;
                    Some(quad_bezier(p0, ctrl, p2, u))
                } else {
                    ghost_pointer.map(|gp| Point {
                        x: gp.x * dpr,
                        y: gp.y * dpr,
                    })
                };
                if let Some(gp) = puck_pt {
                    let r = 8.5 * frame.scale * dpr;
                    let gb = Bounds {
                        x: gp.x - r,
                        y: gp.y - r,
                        width: r * 2.0,
                        height: r * 2.0,
                    };
                    dirty = dirty.union(draw_gaussian_box_shadow(buf, gb, r, 7.0 * dpr, 0.75));
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        gb,
                        r,
                        Rgba::from_rgba8(18, 24, 36, 232),
                    ));
                    dirty = dirty.union(stroke_rounded_rect(
                        buf,
                        gb,
                        r,
                        (2.0 * dpr).max(1.4),
                        accent_default,
                    ));
                    let inner_r = 3.2 * frame.scale * dpr;
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        Bounds {
                            x: gp.x - inner_r,
                            y: gp.y - inner_r,
                            width: inner_r * 2.0,
                            height: inner_r * 2.0,
                        },
                        inner_r,
                        Rgba::WHITE,
                    ));
                }
            }
            RenderedMark::Whiteboard {
                bounds,
                title,
                paper,
                background,
                border,
                radius,
                pull_out,
                dim_outside,
                ..
            } => {
                if let Some((bi, bd)) = board_ink.take() {
                    bi.composite_onto(buf, bd);
                    dirty = dirty.union(bd);
                }
                dirty = dirty.union(draw_whiteboard(
                    buf,
                    *bounds,
                    title.is_some(),
                    *paper,
                    Rgba::from_hex(background, 1.0),
                    Rgba::from_hex(border, 1.0),
                    *radius,
                    *pull_out,
                    *dim_outside,
                    elapsed_s,
                    dpr,
                    frame.scale,
                ));
                // Give subsequent strokes on this whiteboard a clean erasable ink layer.
                board_ink = Some((
                    RasterBuffer::new(buf.width, buf.height, buf.format),
                    DirtyRect::EMPTY,
                ));
                // Delay subsequent strokes slightly until whiteboard pull-out opens.
                if *pull_out && seq_cursor < 0.22 {
                    seq_cursor = 0.22;
                }
            }
            RenderedMark::Reply {
                bounds,
                title,
                lines,
                interval_ms,
                instant,
                tint,
                accent,
                radius,
                ..
            } => {
                let pop = {
                    let decay = (-SKYDIVE_SPRING_ALPHA * elapsed_s.max(0.0)).exp();
                    let s =
                        1.0 - decay * (SKYDIVE_SPRING_OMEGA_D * elapsed_s.max(0.0)).cos() * 0.05;
                    s.clamp(0.93, 1.03) as f32
                };
                let b = Bounds {
                    x: (bounds.x + bounds.width * (1.0 - pop) * 0.5) * dpr,
                    y: (bounds.y + bounds.height * (1.0 - pop) * 0.5) * dpr,
                    width: bounds.width * pop * dpr,
                    height: bounds.height * pop * dpr,
                };
                let ac = Rgba::from_hex(accent, 1.0);
                dirty = dirty.union(draw_gaussian_box_shadow(
                    buf,
                    b,
                    *radius * dpr,
                    18.0 * dpr,
                    0.94,
                ));
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    b,
                    *radius * dpr,
                    Rgba::from_hex(tint, 0.94),
                ));
                dirty = dirty.union(stroke_rounded_rect(
                    buf,
                    b,
                    *radius * dpr,
                    (1.25 * dpr).max(1.0),
                    ac.with_alpha(0.55),
                ));
                // Header status dot + subtle hairline divider when titled.
                if title.is_some() {
                    let dot_r = 4.5 * frame.scale * dpr;
                    let dot = Bounds {
                        x: b.x + 14.0 * frame.scale * dpr,
                        y: b.y + 15.0 * frame.scale * dpr,
                        width: dot_r * 2.0,
                        height: dot_r * 2.0,
                    };
                    dirty = dirty.union(fill_rounded_rect(buf, dot, dot_r, ac));
                    let div_y = b.y + 34.0 * frame.scale * dpr;
                    dirty = dirty.union(stroke_segment(
                        buf,
                        Point {
                            x: b.x + 12.0 * dpr,
                            y: div_y,
                        },
                        Point {
                            x: b.x + b.width - 12.0 * dpr,
                            y: div_y,
                        },
                        (1.0 * dpr).max(1.0),
                        Rgba::WHITE.with_alpha(0.14),
                        None,
                    ));
                }
                // Progressive reveal progress accent bar at the bottom edge.
                let total_s = if *instant {
                    0.0
                } else {
                    (lines.len() as f64) * (f64::from(*interval_ms) / 1000.0)
                };
                let frac = if total_s <= 0.001 {
                    1.0_f32
                } else {
                    (elapsed_s / total_s).clamp(0.05, 1.0) as f32
                };
                let bar = Bounds {
                    x: b.x + 14.0 * dpr,
                    y: b.y + b.height - 4.0 * dpr,
                    width: ((b.width - 28.0 * dpr) * frac).max(6.0),
                    height: (2.5 * dpr).max(2.0),
                };
                dirty = dirty.union(fill_rounded_rect(buf, bar, 1.5 * dpr, ac.with_alpha(0.85)));
            }
            RenderedMark::Callout {
                anchor,
                badge_center,
                step,
                label,
                placement,
                color,
                ..
            } => {
                let ac = Rgba::from_hex(color, 1.0);
                let ax = anchor.x * dpr;
                let ay = anchor.y * dpr;
                let layout = callout_pill_layout(
                    *anchor,
                    *badge_center,
                    *placement,
                    label.as_ref().map(|s| s.chars().count()).unwrap_or(0),
                    frame.scale,
                    dpr,
                    buf.width as f32,
                    buf.height as f32,
                );
                // Smooth curved quadratic Bézier leader from pill edge cleanly to anchor
                let l_steps = 20usize;
                let l_pts: Vec<Point> = (0..=l_steps)
                    .map(|k| {
                        quad_bezier(
                            layout.leader_start,
                            layout.leader_control,
                            Point { x: ax, y: ay },
                            k as f32 / l_steps as f32,
                        )
                    })
                    .collect();
                dirty = dirty.union(stroke_polyline_dashed(
                    buf,
                    &l_pts,
                    false,
                    (4.5 * frame.scale * dpr).max(3.0),
                    ac.with_alpha(0.18),
                    None,
                ));
                dirty = dirty.union(stroke_polyline_dashed(
                    buf,
                    &l_pts,
                    false,
                    (2.0 * frame.scale * dpr).max(1.5),
                    ac.with_alpha(0.92),
                    None,
                ));
                // Double-halo target anchor pin
                let halo_r = 8.5 * frame.scale * dpr;
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    Bounds {
                        x: ax - halo_r,
                        y: ay - halo_r,
                        width: halo_r * 2.0,
                        height: halo_r * 2.0,
                    },
                    halo_r,
                    ac.with_alpha(0.24),
                ));
                let pin_r = 4.2 * frame.scale * dpr;
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    Bounds {
                        x: ax - pin_r,
                        y: ay - pin_r,
                        width: pin_r * 2.0,
                        height: pin_r * 2.0,
                    },
                    pin_r,
                    ac,
                ));
                let core_r = 1.7 * frame.scale * dpr;
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    Bounds {
                        x: ax - core_r,
                        y: ay - core_r,
                        width: core_r * 2.0,
                        height: core_r * 2.0,
                    },
                    core_r,
                    Rgba::WHITE,
                ));

                // Unified sleek frosted glass pill with nested numbered step badge
                let pop = spring_pop_scale((elapsed_s / 0.30).clamp(0.0, 1.0)) as f32;
                let pill_r = layout.pill.height * 0.5;
                dirty = dirty.union(draw_gaussian_box_shadow(
                    buf,
                    layout.pill,
                    pill_r,
                    12.0 * dpr,
                    0.88,
                ));
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    layout.pill,
                    pill_r,
                    Rgba::from_rgba8(15, 20, 30, 238),
                ));
                dirty = dirty.union(stroke_rounded_rect(
                    buf,
                    layout.pill,
                    pill_r,
                    (1.25 * dpr).max(1.0),
                    ac.with_alpha(0.58),
                ));
                let br = layout.badge_radius * pop;
                let b_rect = Bounds {
                    x: layout.badge_center.x - br,
                    y: layout.badge_center.y - br,
                    width: br * 2.0,
                    height: br * 2.0,
                };
                dirty = dirty.union(fill_rounded_rect(buf, b_rect, br, ac));
                let num = step.to_string();
                let sc = (frame.scale * dpr * 1.55).round().max(1.0) as u32;
                let nw = num.len() as f32 * (6.0 * sc as f32) - sc as f32;
                let nh = 7.0 * sc as f32;
                dirty = dirty.union(draw_bitmap_text(
                    buf,
                    &num,
                    (layout.badge_center.x - nw * 0.5).round() as i32,
                    (layout.badge_center.y - nh * 0.5).round() as i32,
                    sc,
                    Rgba::WHITE,
                ));
            }
            RenderedMark::Note {
                anchor,
                placement,
                heading,
                appearance,
                color,
                ..
            } => {
                if *appearance == NoteAppearance::Margin {
                    // Borderless Skydive webpage reading margin note: typography pass draws text cleanly with zero heavy card box!
                } else {
                    let note_accent = color
                        .as_deref()
                        .map(|hex| Rgba::from_hex(hex, 1.0))
                        .unwrap_or(accent_default);
                    // Draw tactile pin dot + curved connector from anchor to the note card edge.
                    let card_w = 276.0 * frame.scale * dpr;
                    let card_h = (if heading.is_some() { 94.0 } else { 66.0 }) * frame.scale * dpr;
                    let gap = 20.0 * frame.scale * dpr;
                    let ax = anchor.x * dpr;
                    let ay = anchor.y * dpr;
                    let (mut cx, mut cy) = match placement {
                        Placement::Right => (ax + gap, ay - card_h * 0.5),
                        Placement::Left => (ax - gap - card_w, ay - card_h * 0.5),
                        Placement::Top => (ax - card_w * 0.5, ay - gap - card_h),
                        Placement::Bottom => (ax - card_w * 0.5, ay + gap),
                    };
                    cx = cx.clamp(
                        12.0 * dpr,
                        (buf.width as f32 - card_w - 12.0 * dpr).max(0.0),
                    );
                    cy = cy.clamp(
                        12.0 * dpr,
                        (buf.height as f32 - card_h - 12.0 * dpr).max(0.0),
                    );
                    let target_edge = Point {
                        x: ax.clamp(cx, cx + card_w),
                        y: ay.clamp(cy, cy + card_h),
                    };
                    let pin_r = 4.5 * frame.scale * dpr;
                    dirty = dirty.union(stroke_segment(
                        buf,
                        Point { x: ax, y: ay },
                        target_edge,
                        (2.2 * frame.scale * dpr).max(1.5),
                        note_accent,
                        None,
                    ));
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        Bounds {
                            x: ax - pin_r,
                            y: ay - pin_r,
                            width: pin_r * 2.0,
                            height: pin_r * 2.0,
                        },
                        pin_r,
                        note_accent,
                    ));
                    let card = Bounds {
                        x: cx,
                        y: cy,
                        width: card_w,
                        height: card_h,
                    };
                    dirty = dirty.union(draw_gaussian_box_shadow(
                        buf,
                        card,
                        12.0 * dpr,
                        14.0 * dpr,
                        0.88,
                    ));
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        card,
                        12.0 * dpr,
                        Rgba::from_hex(&frame.tokens.note_bg, 0.95),
                    ));
                    dirty = dirty.union(stroke_rounded_rect(
                        buf,
                        card,
                        12.0 * dpr,
                        (1.5 * dpr).max(1.0),
                        note_accent.with_alpha(0.75),
                    ));
                }
            }
            RenderedMark::Box3d {
                id,
                front,
                back,
                stroke_width,
                color,
                fill_opacity,
                show_axes,
                ink,
                ..
            } => {
                let c = Rgba::from_hex(color, 1.0);
                let f = front.map(|p| Point {
                    x: p.x * dpr,
                    y: p.y * dpr,
                });
                let b = back.map(|p| Point {
                    x: p.x * dpr,
                    y: p.y * dpr,
                });
                // 1. Soft grounded ambient shadow beneath the bottom 3D footprint
                let shadow_floor = [
                    Point {
                        x: f[3].x + 4.0 * dpr,
                        y: f[3].y + 8.0 * dpr,
                    },
                    Point {
                        x: f[2].x + 6.0 * dpr,
                        y: f[2].y + 8.0 * dpr,
                    },
                    Point {
                        x: b[2].x + 6.0 * dpr,
                        y: b[2].y + 8.0 * dpr,
                    },
                    Point {
                        x: b[3].x + 4.0 * dpr,
                        y: b[3].y + 8.0 * dpr,
                    },
                ];
                dirty = dirty.union(fill_polygon(
                    buf,
                    &shadow_floor,
                    Rgba::from_rgba8(0, 0, 0, 56),
                ));
                // 2. Translucent sunlit top & side faces for immediate 3D volume depth
                if *fill_opacity > 0.005 {
                    let top_face = [f[0], f[1], b[1], b[0]];
                    let side_face = if b[0].x >= f[0].x {
                        [f[1], b[1], b[2], f[2]]
                    } else {
                        [f[0], b[0], b[3], f[3]]
                    };
                    let top_c = Rgba {
                        r: (c.r * 1.15).min(1.0),
                        g: (c.g * 1.15).min(1.0),
                        b: (c.b * 1.15).min(1.0),
                        a: (*fill_opacity * 1.25).clamp(0.0, 0.55),
                    };
                    let side_c = Rgba {
                        r: c.r * 0.78,
                        g: c.g * 0.78,
                        b: c.b * 0.78,
                        a: (*fill_opacity * 1.05).clamp(0.0, 0.50),
                    };
                    dirty = dirty.union(fill_polygon(buf, &top_face, top_c));
                    dirty = dirty.union(fill_polygon(buf, &side_face, side_c));
                    dirty = dirty.union(fill_polygon(buf, &f, c.with_alpha(*fill_opacity * 0.45)));
                }
                // 3. Dashed translucent hidden interior edges (classic 3D viewport depth cue!)
                let hidden_edges = [(b[3], b[2]), (b[3], b[0]), (f[3], b[3])];
                let dash = Some((5.0 * dpr, 4.5 * dpr, 0.0));
                for (p0, p1) in hidden_edges {
                    dirty = dirty.union(stroke_segment(
                        buf,
                        p0,
                        p1,
                        (*stroke_width * 0.75 * dpr).max(1.2),
                        c.with_alpha(0.38),
                        dash,
                    ));
                }
                // 4. Bold visible front & silhouette edges (hand-ink or crisp vector)
                if !ink.is_empty() {
                    let dur = mark_ink_duration(item);
                    let start = seq_cursor;
                    seq_cursor += dur + INTER_MARK_GAP_S;
                    let local_t = elapsed_s - start;
                    if local_t >= 0.0 {
                        let mut layer = RasterBuffer::new(buf.width, buf.height, buf.format);
                        let mut ld = DirtyRect::EMPTY;
                        for (si, st) in ink.iter().enumerate() {
                            ld = ld.union(rasterize_ink_stroke(
                                &mut layer,
                                st,
                                local_t,
                                dpr64,
                                c,
                                seed_from_id(id) ^ (si as u64 + 1),
                                1.15,
                            ));
                        }
                        layer.composite_onto(buf, ld);
                        dirty = dirty.union(ld);
                    }
                } else {
                    let back_visible = [
                        (b[0], b[1]),
                        (b[1], b[2]),
                        (f[0], b[0]),
                        (f[1], b[1]),
                        (f[2], b[2]),
                    ];
                    for (p0, p1) in back_visible {
                        dirty = dirty.union(stroke_segment(
                            buf,
                            p0,
                            p1,
                            (*stroke_width * 0.92 * dpr).max(1.5),
                            c.with_alpha(0.76),
                            None,
                        ));
                    }
                    // Glowing bold front face edges
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &f,
                        true,
                        (*stroke_width + 4.5) * dpr,
                        c.with_alpha(0.16),
                        None,
                    ));
                    dirty = dirty.union(stroke_polyline_dashed(
                        buf,
                        &f,
                        true,
                        (*stroke_width * 1.18 * dpr).max(2.0),
                        c,
                        None,
                    ));
                }
                // Crisp corner vertex pins on front face
                let vr = (3.2 * frame.scale * dpr).max(2.4);
                for pt in f {
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        Bounds {
                            x: pt.x - vr,
                            y: pt.y - vr,
                            width: vr * 2.0,
                            height: vr * 2.0,
                        },
                        vr,
                        Rgba::WHITE.with_alpha(0.92),
                    ));
                }
                // 5. Optional RGB X/Y/Z 3D spatial axis triad anchored at front-bottom-left!
                if *show_axes {
                    let o = f[3];
                    let axis_len = ((f[1].x - f[0].x).min(f[3].y - f[0].y) * 0.30)
                        .clamp(24.0 * dpr, 56.0 * dpr);
                    let z_dx = b[3].x - f[3].x;
                    let z_dy = b[3].y - f[3].y;
                    let z_len = z_dx.hypot(z_dy).max(1.0);
                    let axes = [
                        (
                            Point {
                                x: o.x + axis_len,
                                y: o.y,
                            },
                            Rgba::from_rgba8(248, 113, 113, 245),
                            "X",
                        ),
                        (
                            Point {
                                x: o.x,
                                y: o.y - axis_len,
                            },
                            Rgba::from_rgba8(74, 222, 128, 245),
                            "Y",
                        ),
                        (
                            Point {
                                x: o.x + (z_dx / z_len) * axis_len * 0.85,
                                y: o.y + (z_dy / z_len) * axis_len * 0.85,
                            },
                            Rgba::from_rgba8(96, 165, 250, 245),
                            "Z",
                        ),
                    ];
                    for (end, col, tag) in axes {
                        dirty = dirty.union(stroke_segment(
                            buf,
                            o,
                            end,
                            (2.4 * dpr).max(1.8),
                            col,
                            None,
                        ));
                        dirty = dirty.union(draw_bitmap_text(
                            buf,
                            tag,
                            (end.x + 3.0 * dpr) as i32,
                            (end.y - 4.0 * dpr) as i32,
                            (frame.scale * dpr).round().max(1.0) as u32,
                            col,
                        ));
                    }
                }
            }
            RenderedMark::StatusPill {
                bounds,
                variant,
                countdown_ms,
                shimmer_period_ms,
                color,
                dismissible,
                ..
            } => {
                let b = Bounds {
                    x: bounds.x * dpr,
                    y: bounds.y * dpr,
                    width: bounds.width * dpr,
                    height: bounds.height * dpr,
                };
                let ac = Rgba::from_hex(color, 1.0);
                let pill_r = (b.height * 0.5).min(22.0 * dpr);
                dirty = dirty.union(draw_gaussian_box_shadow(buf, b, pill_r, 14.0 * dpr, 0.90));
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    b,
                    pill_r,
                    Rgba::from_rgba8(15, 20, 30, 242),
                ));
                // 3.6 s sweeping specular shimmer wave for `Working` (`TaskWorkingTitle`)!
                if *variant == StatusPillVariant::Working {
                    let period = (f64::from(*shimmer_period_ms) / 1000.0).max(0.6);
                    let phase = ((elapsed_s % period) / period) as f32;
                    let sx = b.x + (phase * 1.4 - 0.2) * b.width;
                    let sw = (b.width * 0.26).max(28.0 * dpr);
                    let lo = b.x + 2.0;
                    let hi = (b.x + b.width - 2.0).max(lo);
                    let left = sx.clamp(lo, hi);
                    let right = (sx + sw).clamp(left, hi);
                    let shimmer = Bounds {
                        x: left,
                        y: b.y + 1.5 * dpr,
                        width: (right - left).max(0.0),
                        height: (b.height - 3.0 * dpr).max(2.0),
                    };
                    if shimmer.width > 4.0 {
                        dirty = dirty.union(fill_rounded_rect(
                            buf,
                            shimmer,
                            pill_r * 0.7,
                            ac.with_alpha(0.14),
                        ));
                    }
                }
                dirty = dirty.union(stroke_rounded_rect(
                    buf,
                    b,
                    pill_r,
                    (1.3 * dpr).max(1.0),
                    ac.with_alpha(0.68),
                ));
                // Leading status indicator dot / pulse ring
                let dot_x = b.x + 19.0 * frame.scale * dpr;
                let dot_y = b.y + b.height * 0.5;
                let pulse = 0.75 + 0.25 * (elapsed_s * 5.0).sin() as f32;
                let halo_r = 8.0 * frame.scale * dpr * pulse;
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    Bounds {
                        x: dot_x - halo_r,
                        y: dot_y - halo_r,
                        width: halo_r * 2.0,
                        height: halo_r * 2.0,
                    },
                    halo_r,
                    ac.with_alpha(0.28),
                ));
                let core_r = 4.4 * frame.scale * dpr;
                dirty = dirty.union(fill_rounded_rect(
                    buf,
                    Bounds {
                        x: dot_x - core_r,
                        y: dot_y - core_r,
                        width: core_r * 2.0,
                        height: core_r * 2.0,
                    },
                    core_r,
                    ac,
                ));
                // Countdown progress bar along bottom for `PauseConfirm` (`ClickPausePill`)
                if *variant == StatusPillVariant::PauseConfirm {
                    let dur = (f64::from(*countdown_ms) / 1000.0).max(0.2);
                    let rem = (1.0 - ((elapsed_s % dur) / dur)) as f32;
                    let bar_w = ((b.width - 32.0 * dpr) * rem.clamp(0.05, 1.0)).max(8.0);
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        Bounds {
                            x: b.x + 16.0 * dpr,
                            y: b.y + b.height - 4.0 * dpr,
                            width: bar_w,
                            height: (2.5 * dpr).max(2.0),
                        },
                        1.5 * dpr,
                        ac,
                    ));
                }
                // Interactive close chip `×` on the right edge when `dismissible`
                if *dismissible {
                    let cr = 9.0 * frame.scale * dpr;
                    let cx = b.x + b.width - 16.0 * frame.scale * dpr;
                    let cy = b.y + b.height * 0.5;
                    dirty = dirty.union(fill_rounded_rect(
                        buf,
                        Bounds {
                            x: cx - cr,
                            y: cy - cr,
                            width: cr * 2.0,
                            height: cr * 2.0,
                        },
                        cr,
                        Rgba::WHITE.with_alpha(0.14),
                    ));
                    let xk = 3.6 * frame.scale * dpr;
                    dirty = dirty.union(stroke_segment(
                        buf,
                        Point {
                            x: cx - xk,
                            y: cy - xk,
                        },
                        Point {
                            x: cx + xk,
                            y: cy + xk,
                        },
                        (1.5 * dpr).max(1.2),
                        Rgba::WHITE.with_alpha(0.88),
                        None,
                    ));
                    dirty = dirty.union(stroke_segment(
                        buf,
                        Point {
                            x: cx + xk,
                            y: cy - xk,
                        },
                        Point {
                            x: cx - xk,
                            y: cy + xk,
                        },
                        (1.5 * dpr).max(1.2),
                        Rgba::WHITE.with_alpha(0.88),
                        None,
                    ));
                }
            }
            // Text glyph rendering is handled by host font engines (DirectWrite / StageCut FontChain).
            RenderedMark::Text { .. } => {}
        }
    }
    if let Some((bi, bd)) = board_ink {
        bi.composite_onto(buf, bd);
        dirty = dirty.union(bd);
    }
    if let Some(tip) = active_eraser {
        dirty = dirty.union(draw_eraser_head(buf, tip, dpr));
    }
    dirty
}

// ---------------------------------------------------------------------------
// 4b. Zero-Allocation Incremental Ink Engine for 60/120 FPS GPU Hosts
// ---------------------------------------------------------------------------

enum InkTrackKind {
    WetInk {
        layer: IncrementalInkLayer,
        color: Rgba,
        seed: u64,
        concentration: f64,
    },
    Marker {
        layer: IncrementalInkLayer,
        color: Rgba,
        seed: u64,
        concentration: f64,
    },
    Chisel {
        chisel: ChiselHighlighterLayer,
        layer: RasterBuffer,
        width: f64,
        color: Rgba,
        seed: u64,
        last_local_t: f64,
    },
    Eraser {
        mask: RasterBuffer,
        last_local_t: f64,
    },
}

struct InkTrack {
    start_s: f64,
    on_board: bool,
    strokes: Vec<InkStroke>,
    bounds: DirtyRect,
    kind: InkTrackKind,
}

impl InkTrack {
    fn intersects(&self, r: DirtyRect) -> bool {
        if self.bounds.is_empty() || r.is_empty() {
            return false;
        }
        self.bounds.x < r.x + r.width
            && r.x < self.bounds.x + self.bounds.width
            && self.bounds.y < r.y + r.height
            && r.y < self.bounds.y + self.bounds.height
    }
}

/// Persistent incremental ink rasterizer for live 60–120 fps GPU overlays.
///
/// Advances only the delta `(prev_elapsed_s, elapsed_s]` per frame with zero
/// per-frame allocations, recompositing ONLY the tiny dirty tip rectangle
/// (`typically < 1%` of the canvas) so Chisel, Beer-Lambert WetInk, and Eraser
/// are bit-exact with zero double-darkening.
pub struct IncrementalSceneInk {
    pub pre_board: RasterBuffer,
    pub on_board: RasterBuffer,
    dpr: f64,
    tracks: Vec<InkTrack>,
    last_elapsed: f64,
}

impl IncrementalSceneInk {
    pub fn new(width: u32, height: u32, format: PixelFormat) -> Self {
        Self {
            pre_board: RasterBuffer::new(width, height, format),
            on_board: RasterBuffer::new(width, height, format),
            dpr: 1.0,
            tracks: Vec::new(),
            last_elapsed: -1.0,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.pre_board.width() != width || self.pre_board.height() != height {
            let fmt = self.pre_board.format();
            self.pre_board = RasterBuffer::new(width, height, fmt);
            self.on_board = RasterBuffer::new(width, height, fmt);
            self.tracks.clear();
            self.last_elapsed = -1.0;
        }
    }

    pub fn clear(&mut self) {
        self.pre_board.clear();
        self.on_board.clear();
        self.tracks.clear();
        self.last_elapsed = -1.0;
    }

    /// Prepare incremental ink tracks for a new `RenderFrame`.
    pub fn load_frame(&mut self, frame: &RenderFrame, dpr: f32) {
        self.pre_board.clear();
        self.on_board.clear();
        self.tracks.clear();
        self.dpr = f64::from(dpr.max(0.1));
        self.last_elapsed = -1.0;

        let w = self.pre_board.width();
        let h = self.pre_board.height();
        let fmt = self.pre_board.format();
        let accent_default = Rgba::from_hex(&frame.tokens.accent, 1.0);
        let stroke_default = Rgba::from_hex(&frame.tokens.stroke, 1.0);
        let mut seq_cursor = 0.0_f64;
        let mut seen_whiteboard = false;

        for item in &frame.items {
            if let RenderedMark::Whiteboard { pull_out, .. } = item {
                seen_whiteboard = true;
                if *pull_out && seq_cursor < 0.22 {
                    seq_cursor = 0.22;
                }
                continue;
            }
            let strokes = mark_ink_strokes(item);
            if strokes.is_empty() {
                continue;
            }
            let dur = mark_ink_duration(item);
            let start_s = seq_cursor;
            seq_cursor += dur + INTER_MARK_GAP_S;

            match item {
                RenderedMark::Brush {
                    id,
                    stroke_width,
                    stroke_color,
                    opacity,
                    nib,
                    ink,
                    ..
                } => {
                    let c = Rgba::from_hex(stroke_color, *opacity);
                    let kind = match nib {
                        BrushNib::Eraser => InkTrackKind::Eraser {
                            mask: RasterBuffer::new(w, h, fmt),
                            last_local_t: -1.0,
                        },
                        BrushNib::ChiselHighlighter => InkTrackKind::Chisel {
                            chisel: ChiselHighlighterLayer::new(w, h),
                            layer: RasterBuffer::new(w, h, fmt),
                            width: f64::from(*stroke_width) * self.dpr,
                            color: c,
                            seed: seed_from_id(id),
                            last_local_t: -1.0,
                        },
                        BrushNib::Marker => InkTrackKind::Marker {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: c,
                            seed: seed_from_id(id),
                            concentration: 1.38,
                        },
                        _ => InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: c,
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    };
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind,
                    });
                }
                RenderedMark::Rect {
                    id,
                    stroke,
                    opacity,
                    ink,
                    ..
                } => {
                    let c = stroke
                        .as_deref()
                        .map(|s| Rgba::from_hex(s, *opacity))
                        .unwrap_or(accent_default);
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind: InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: c,
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    });
                }
                RenderedMark::Circle { id, color, ink, .. }
                | RenderedMark::Arrow { id, color, ink, .. }
                | RenderedMark::Underline { id, color, ink, .. } => {
                    let c = color
                        .as_deref()
                        .map(|hex| Rgba::from_hex(hex, 1.0))
                        .unwrap_or(accent_default);
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind: InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: c,
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    });
                }
                RenderedMark::Box3d { id, color, ink, .. } => {
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind: InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: Rgba::from_hex(color, 1.0),
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    });
                }
                RenderedMark::Freehand { id, ink, .. } | RenderedMark::Polyline { id, ink, .. } => {
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind: InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: stroke_default,
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    });
                }
                RenderedMark::Line {
                    id,
                    color,
                    opacity,
                    ink,
                    ..
                }
                | RenderedMark::Arc {
                    id,
                    color,
                    opacity,
                    ink,
                    ..
                } => {
                    self.tracks.push(InkTrack {
                        start_s,
                        on_board: seen_whiteboard,
                        strokes: ink.clone(),
                        bounds: DirtyRect::EMPTY,
                        kind: InkTrackKind::WetInk {
                            layer: IncrementalInkLayer::new(w, h, fmt),
                            color: Rgba::from_hex(color, *opacity),
                            seed: seed_from_id(id),
                            concentration: 1.15,
                        },
                    });
                }
                RenderedMark::Callout { .. } => {
                    // Curved Bézier leader & unified glass pill are rendered natively by chrome pass.
                }
                _ => {}
            }
        }
    }

    /// Advance all active strokes from `last_elapsed` to `elapsed_s` in-place.
    /// Returns `(pre_board_dirty, on_board_dirty)`.
    pub fn advance(&mut self, elapsed_s: f64) -> (DirtyRect, DirtyRect) {
        if elapsed_s < self.last_elapsed {
            return (DirtyRect::EMPTY, DirtyRect::EMPTY);
        }
        let mut pre_dirty = DirtyRect::EMPTY;
        let mut board_dirty = DirtyRect::EMPTY;
        let dpr = self.dpr;

        for track in &mut self.tracks {
            let local_t = elapsed_s - track.start_s;
            if local_t < 0.0 {
                continue;
            }
            let d = match &mut track.kind {
                InkTrackKind::WetInk {
                    layer,
                    color,
                    seed,
                    concentration,
                } => layer.advance(&track.strokes, local_t, dpr, *color, *seed, *concentration),
                InkTrackKind::Marker {
                    layer,
                    color,
                    seed,
                    concentration,
                } => layer.advance_marker(
                    &track.strokes,
                    local_t,
                    dpr,
                    *color,
                    *seed,
                    *concentration,
                ),
                InkTrackKind::Chisel {
                    chisel,
                    layer,
                    width,
                    color,
                    seed,
                    last_local_t,
                } => {
                    let prev_t = *last_local_t;
                    let mut cd = DirtyRect::EMPTY;
                    for (si, stroke) in track.strokes.iter().enumerate() {
                        if stroke.is_empty() {
                            continue;
                        }
                        let s_seed = *seed ^ (si as u64 + 1);
                        let s_end = f64::from(stroke[stroke.len() - 1].t);
                        if prev_t >= s_end || f64::from(stroke[0].t) > local_t {
                            continue;
                        }
                        let seg_count = stroke.len().saturating_sub(1);
                        for (pi, pair) in stroke.windows(2).enumerate() {
                            let ta = f64::from(pair[0].t);
                            let tb = f64::from(pair[1].t);
                            if tb <= prev_t || ta > local_t {
                                continue;
                            }
                            let u0 = if prev_t <= ta || tb <= ta {
                                0.0
                            } else {
                                ((prev_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                            };
                            let u1 = if local_t >= tb || tb <= ta {
                                1.0
                            } else {
                                ((local_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                            };
                            if u1 <= u0 {
                                continue;
                            }
                            let x0 = f64::from(pair[0].x) * dpr;
                            let y0 = f64::from(pair[0].y) * dpr;
                            let x1 = f64::from(pair[1].x) * dpr;
                            let y1 = f64::from(pair[1].y) * dpr;
                            let ax = x0 + (x1 - x0) * u0;
                            let ay = y0 + (y1 - y0) * u0;
                            let bx = x0 + (x1 - x0) * u1;
                            let by = y0 + (y1 - y0) * u1;
                            cd = cd.union(chisel.sweep_segment_textured(
                                layer,
                                (ax, ay),
                                (bx, by),
                                *width,
                                *color,
                                s_seed,
                                pi == 0 && u0 <= 0.01,
                                pi + 1 == seg_count && u1 >= 0.99,
                            ));
                        }
                    }
                    *last_local_t = local_t;
                    cd
                }
                InkTrackKind::Eraser { mask, last_local_t } => {
                    let prev_t = *last_local_t;
                    let mut ed = DirtyRect::EMPTY;
                    for stroke in &track.strokes {
                        if stroke.is_empty() {
                            continue;
                        }
                        let s_end = f64::from(stroke[stroke.len() - 1].t);
                        if prev_t >= s_end || f64::from(stroke[0].t) > local_t {
                            continue;
                        }
                        for pair in stroke.windows(2) {
                            let ta = f64::from(pair[0].t);
                            let tb = f64::from(pair[1].t);
                            if tb <= prev_t || ta > local_t {
                                continue;
                            }
                            let u0 = if prev_t <= ta || tb <= ta {
                                0.0
                            } else {
                                ((prev_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                            };
                            let u1 = if local_t >= tb || tb <= ta {
                                1.0
                            } else {
                                ((local_t - ta) / (tb - ta)).clamp(0.0, 1.0)
                            };
                            if u1 <= u0 {
                                continue;
                            }
                            let x0 = f64::from(pair[0].x) * dpr;
                            let y0 = f64::from(pair[0].y) * dpr;
                            let x1 = f64::from(pair[1].x) * dpr;
                            let y1 = f64::from(pair[1].y) * dpr;
                            let ax = x0 + (x1 - x0) * u0;
                            let ay = y0 + (y1 - y0) * u0;
                            let bx = x0 + (x1 - x0) * u1;
                            let by = y0 + (y1 - y0) * u1;
                            let w_px = ((f64::from(pair[0].w) + f64::from(pair[1].w)) * 0.5 * dpr)
                                .max(3.0) as f32;
                            ed = ed.union(stroke_segment(
                                mask,
                                Point {
                                    x: ax as f32,
                                    y: ay as f32,
                                },
                                Point {
                                    x: bx as f32,
                                    y: by as f32,
                                },
                                w_px,
                                Rgba::WHITE,
                                None,
                            ));
                        }
                    }
                    *last_local_t = local_t;
                    ed
                }
            };
            if !d.is_empty() {
                track.bounds = track.bounds.union(d);
                if track.on_board {
                    board_dirty = board_dirty.union(d);
                } else {
                    pre_dirty = pre_dirty.union(d);
                }
            }
        }

        // Exact micro-recomposite ONLY inside the tiny damaged tip rect (typically ~36×36 px!).
        if !pre_dirty.is_empty() {
            recomposite_tracks_in_rect(&mut self.pre_board, &self.tracks, false, pre_dirty);
        }
        if !board_dirty.is_empty() {
            recomposite_tracks_in_rect(&mut self.on_board, &self.tracks, true, board_dirty);
        }

        self.last_elapsed = elapsed_s;
        (pre_dirty, board_dirty)
    }

    /// Return the currently moving physical eraser tip (if any `BrushNib::Eraser`
    /// stroke is actively wiping at `elapsed_s`) so GPU hosts can draw a tactile
    /// moving eraser head right on top of the active erase point.
    pub fn active_eraser_tip(&self, elapsed_s: f64) -> Option<ActiveEraserTip> {
        for track in self.tracks.iter().rev() {
            if matches!(track.kind, InkTrackKind::Eraser { .. }) {
                let local_t = elapsed_s - track.start_s;
                if let Some(tip) = eval_stroke_tip(&track.strokes, local_t, self.dpr) {
                    return Some(tip);
                }
            }
        }
        None
    }
}

fn recomposite_tracks_in_rect(
    dst: &mut RasterBuffer,
    tracks: &[InkTrack],
    on_board: bool,
    rect: DirtyRect,
) {
    dst.clear_rect(rect);
    let x0 = rect.x.min(dst.width) as usize;
    let y0 = rect.y.min(dst.height) as usize;
    let x1 = (rect.x + rect.width).min(dst.width) as usize;
    let y1 = (rect.y + rect.height).min(dst.height) as usize;
    let stride = dst.stride();

    for track in tracks {
        if track.on_board != on_board || !track.intersects(rect) {
            continue;
        }
        match &track.kind {
            InkTrackKind::WetInk { layer, .. } | InkTrackKind::Marker { layer, .. } => {
                layer.buffer.composite_onto(dst, rect);
            }
            InkTrackKind::Chisel { layer, .. } => {
                layer.composite_onto(dst, rect);
            }
            InkTrackKind::Eraser { mask, .. } => {
                let mdata = mask.data();
                for y in y0..y1 {
                    let row = y * stride;
                    for x in x0..x1 {
                        let off = row + x * 4;
                        let ea = mdata[off + 3];
                        if ea == 0 {
                            continue;
                        }
                        if ea == 255 {
                            dst.data[off..off + 4].fill(0);
                        } else {
                            let keep = 255 - u32::from(ea);
                            for ch in 0..4 {
                                dst.data[off + ch] =
                                    ((u32::from(dst.data[off + ch]) * keep + 127) / 255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_whiteboard(
    buf: &mut RasterBuffer,
    bounds: Bounds,
    has_title: bool,
    paper: WhiteboardPaper,
    background: Rgba,
    border: Rgba,
    radius: f32,
    pull_out: bool,
    dim_outside: f32,
    elapsed_s: f64,
    dpr: f32,
    scale: f32,
) -> DirtyRect {
    let sweep = if pull_out {
        critically_damped_ease((elapsed_s / 0.36).clamp(0.0, 1.0), 7.0) as f32
    } else {
        1.0
    };
    let s = 0.25 + 0.75 * sweep;
    let active = Bounds {
        x: bounds.x * dpr,
        y: (bounds.y + bounds.height * (1.0 - s) * 0.12) * dpr,
        width: (bounds.width * s * dpr).max(8.0),
        height: (bounds.height * s * dpr).max(8.0),
    };
    let r = (radius * dpr)
        .min(active.width * 0.5)
        .min(active.height * 0.5);
    let mut dirty = DirtyRect::EMPTY;

    if dim_outside > 0.005 {
        let scrim = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: (dim_outside * sweep).clamp(0.0, 0.9),
        };
        let cx = active.x + active.width * 0.5;
        let cy = active.y + active.height * 0.5;
        let hx = active.width * 0.5;
        let hy = active.height * 0.5;
        for py in 0..buf.height {
            let fy = py as f32 + 0.5;
            for px in 0..buf.width {
                let d = sd_rounded_box(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
                let cov = (d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    buf.blend_pixel(px, py, scrim, cov);
                }
            }
        }
        dirty = DirtyRect {
            x: 0,
            y: 0,
            width: buf.width,
            height: buf.height,
        };
    }

    dirty = dirty.union(draw_gaussian_box_shadow(buf, active, r, 22.0 * dpr, 0.95));
    dirty = dirty.union(fill_rounded_rect(buf, active, r, background));

    let is_light_paper =
        (0.299 * background.r + 0.587 * background.g + 0.114 * background.b) > 0.55;
    let header_h = if has_title { 36.0 * scale * dpr } else { 0.0 };
    if has_title && active.height > header_h + 12.0 {
        let sep_y = active.y + header_h;
        let sep_col = if is_light_paper {
            Rgba::from_rgba8(20, 26, 38, 34)
        } else {
            Rgba::WHITE.with_alpha(0.14)
        };
        dirty = dirty.union(stroke_segment(
            buf,
            Point {
                x: active.x + 12.0 * dpr,
                y: sep_y,
            },
            Point {
                x: active.x + active.width - 12.0 * dpr,
                y: sep_y,
            },
            (1.0 * dpr).max(1.0),
            sep_col,
            None,
        ));
        // Subtle 3 chrome dots in top-left of whiteboard header
        let dot_colors = [
            Rgba::from_rgba8(255, 95, 86, 220),
            Rgba::from_rgba8(255, 189, 46, 220),
            Rgba::from_rgba8(39, 201, 63, 220),
        ];
        let dr = 4.2 * scale * dpr;
        for (i, dc) in dot_colors.iter().enumerate() {
            let dx = active.x + (16.0 + i as f32 * 14.0) * scale * dpr;
            let dy = active.y + header_h * 0.5 - dr;
            dirty = dirty.union(fill_rounded_rect(
                buf,
                Bounds {
                    x: dx,
                    y: dy,
                    width: dr * 2.0,
                    height: dr * 2.0,
                },
                dr,
                *dc,
            ));
        }
    }

    // Subtle dot-grid / grid / lined paper pattern inside the drawing region.
    let pat_col = if is_light_paper {
        Rgba::from_rgba8(30, 41, 59, 34)
    } else {
        Rgba::WHITE.with_alpha(0.10)
    };
    let step = (22.0 * scale * dpr).round().max(12.0) as u32;
    let x0 = (active.x + 10.0 * dpr).ceil().max(0.0) as u32;
    let x1 = (active.x + active.width - 10.0 * dpr).floor().max(0.0) as u32;
    let y0 = (active.y + header_h + 10.0 * dpr).ceil().max(0.0) as u32;
    let y1 = (active.y + active.height - 10.0 * dpr).floor().max(0.0) as u32;
    let x1 = x1.min(buf.width);
    let y1 = y1.min(buf.height);
    if x0 < x1 && y0 < y1 {
        match paper {
            WhiteboardPaper::DotGrid => {
                let mut py = y0;
                while py < y1 {
                    let mut px = x0;
                    while px < x1 {
                        buf.blend_pixel(px, py, pat_col, 1.0);
                        if px + 1 < x1 {
                            buf.blend_pixel(px + 1, py, pat_col, 0.55);
                        }
                        if py + 1 < y1 {
                            buf.blend_pixel(px, py + 1, pat_col, 0.55);
                        }
                        px += step;
                    }
                    py += step;
                }
            }
            WhiteboardPaper::Grid => {
                let mut py = y0;
                while py < y1 {
                    for px in x0..x1 {
                        buf.blend_pixel(px, py, pat_col, 0.65);
                    }
                    py += step;
                }
                let mut px = x0;
                while px < x1 {
                    for py in y0..y1 {
                        buf.blend_pixel(px, py, pat_col, 0.65);
                    }
                    px += step;
                }
            }
            WhiteboardPaper::Lined => {
                let line_step = (step as f32 * 1.25).round() as u32;
                let mut py = y0 + line_step;
                while py < y1 {
                    for px in x0..x1 {
                        buf.blend_pixel(px, py, pat_col, 0.75);
                    }
                    py += line_step;
                }
            }
            WhiteboardPaper::Plain => {}
        }
    }

    dirty = dirty.union(stroke_rounded_rect(
        buf,
        active,
        r,
        (1.6 * dpr).max(1.0),
        border.with_alpha(0.75),
    ));
    dirty
}

fn erase_circle_dab(buf: &mut RasterBuffer, cx: f64, cy: f64, radius: f64) -> DirtyRect {
    if radius <= 0.2 {
        return DirtyRect::EMPTY;
    }
    let r_out = radius + 0.75;
    let x0 = ((cx - r_out).floor().max(0.0) as u32).min(buf.width);
    let y0 = ((cy - r_out).floor().max(0.0) as u32).min(buf.height);
    let x1 = ((cx + r_out).ceil().max(0.0) as u32).min(buf.width);
    let y1 = ((cy + r_out).ceil().max(0.0) as u32).min(buf.height);
    if x0 >= x1 || y0 >= y1 {
        return DirtyRect::EMPTY;
    }
    let stride = buf.stride();
    for py in y0..y1 {
        let dy = (py as f64 + 0.5) - cy;
        for px in x0..x1 {
            let dx = (px as f64 + 0.5) - cx;
            let dist = dx.hypot(dy);
            let erase = (r_out - dist).clamp(0.0, 1.0);
            if erase <= 0.0 {
                continue;
            }
            let keep = (1.0 - erase) as f32;
            let off = py as usize * stride + px as usize * 4;
            for ch in 0..4 {
                buf.data[off + ch] = (buf.data[off + ch] as f32 * keep).round() as u8;
            }
        }
    }
    DirtyRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

fn erase_segment(buf: &mut RasterBuffer, a: (f64, f64), b: (f64, f64), radius: f64) -> DirtyRect {
    let dist = (b.0 - a.0).hypot(b.1 - a.1);
    let step = (radius * 0.45).max(1.0);
    let n = (dist / step).ceil().max(1.0) as usize;
    let mut dirty = DirtyRect::EMPTY;
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let x = a.0 + (b.0 - a.0) * u;
        let y = a.1 + (b.1 - a.1) * u;
        dirty = dirty.union(erase_circle_dab(buf, x, y, radius));
    }
    dirty
}

fn erase_ink_stroke(
    buf: &mut RasterBuffer,
    stroke: &[InkSample],
    elapsed_s: f64,
    dpr: f64,
) -> DirtyRect {
    if stroke.is_empty() || f64::from(stroke[0].t) > elapsed_s {
        return DirtyRect::EMPTY;
    }
    let mut dirty = DirtyRect::EMPTY;
    for pair in stroke.windows(2) {
        if f64::from(pair[0].t) > elapsed_s {
            break;
        }
        let ta = f64::from(pair[0].t);
        let tb = f64::from(pair[1].t);
        let f = if tb <= elapsed_s || tb <= ta {
            1.0
        } else {
            ((elapsed_s - ta) / (tb - ta)).clamp(0.0, 1.0)
        };
        let ax = f64::from(pair[0].x) * dpr;
        let ay = f64::from(pair[0].y) * dpr;
        let bx = ax + (f64::from(pair[1].x) * dpr - ax) * f;
        let by = ay + (f64::from(pair[1].y) * dpr - ay) * f;
        let rad = ((f64::from(pair[0].w) + f64::from(pair[1].w)) * 0.25 * dpr).max(1.5);
        dirty = dirty.union(erase_segment(buf, (ax, ay), (bx, by), rad));
    }
    dirty
}

fn fill_polygon(buf: &mut RasterBuffer, pts: &[Point], color: Rgba) -> DirtyRect {
    if pts.len() < 3 || color.a <= 0.0 {
        return DirtyRect::EMPTY;
    }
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
    let x0 = (min_x.floor().max(0.0) as u32).min(buf.width);
    let y0 = (min_y.floor().max(0.0) as u32).min(buf.height);
    let x1 = (max_x.ceil().max(0.0) as u32).min(buf.width);
    let y1 = (max_y.ceil().max(0.0) as u32).min(buf.height);
    if x0 >= x1 || y0 >= y1 {
        return DirtyRect::EMPTY;
    }
    let n = pts.len();
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let mut inside = false;
            for i in 0..n {
                let a = pts[i];
                let b = pts[(i + 1) % n];
                if ((a.y > fy) != (b.y > fy)) && (fx < (b.x - a.x) * (fy - a.y) / (b.y - a.y) + a.x)
                {
                    inside = !inside;
                }
            }
            if inside {
                buf.blend_pixel(px, py, color, 1.0);
            }
        }
    }
    DirtyRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

// ---------------------------------------------------------------------------
// 5. Minimal Crisp 5×7 ASCII Bitmap Font (zero-dep W×H dimension pill)
// ---------------------------------------------------------------------------

fn draw_bitmap_text(
    buf: &mut RasterBuffer,
    text: &str,
    x: i32,
    y: i32,
    scale: u32,
    color: Rgba,
) -> DirtyRect {
    let s = scale.max(1) as i32;
    let mut dirty = DirtyRect::EMPTY;
    let mut cx = x;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for dy in 0..s {
                        for dx in 0..s {
                            let px = cx + rx * s + dx;
                            let py = y + ry as i32 * s + dy;
                            if px >= 0 && py >= 0 {
                                let ux = px as u32;
                                let uy = py as u32;
                                if ux < buf.width && uy < buf.height {
                                    buf.blend_pixel(ux, uy, color, 1.0);
                                    dirty = dirty.union(DirtyRect {
                                        x: ux,
                                        y: uy,
                                        width: 1,
                                        height: 1,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * s;
    }
    dirty
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '×' => [0x00, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x00],
        _ => [0x00; 7],
    }
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency PNG encoder (stored zlib stream + CRC32 + Adler32)
// ---------------------------------------------------------------------------

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + (data.len() / 65535 + 1) * 5 + 6);
    out.push(0x78);
    out.push(0x01);
    let mut offset = 0usize;
    while offset < data.len() {
        let len = (data.len() - offset).min(65535);
        let last = offset + len == data.len();
        out.push(u8::from(last));
        let l16 = len as u16;
        out.extend_from_slice(&l16.to_le_bytes());
        out.extend_from_slice(&(!l16).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
    }
    if data.is_empty() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    out.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    out
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in kind.iter().chain(payload.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
