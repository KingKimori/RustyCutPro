use crate::model::{
    BlendMode, ColorGrade, EffectInstance, EffectType, KeyerSettings, LutPreset, ScopeMode,
    TitleSettings, TitleStyle, TransformSettings,
};
use egui::ColorImage;

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

#[inline]
fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn apply_color_grade_in_place(rgba: &mut [u8], width: u32, height: u32, grade: &ColorGrade) {
    if !grade.enabled {
        return;
    }
    let exp_mult = 2.0_f32.powf(grade.exposure);
    let contrast = grade.contrast;
    let sat = grade.saturation;
    let temp = grade.temperature * 0.18;
    let tint = grade.tint * 0.14;
    let hi_adj = grade.highlights * 0.25;
    let sh_adj = grade.shadows * 0.25;

    let g_wheel = &grade.wheel_global;
    let s_wheel = &grade.wheel_shadows;
    let m_wheel = &grade.wheel_midtones;
    let h_wheel = &grade.wheel_highlights;

    let _ = (width, height);
    for px in rgba.chunks_exact_mut(4) {
        let mut r = px[0] as f32 / 255.0;
        let mut g = px[1] as f32 / 255.0;
        let mut b = px[2] as f32 / 255.0;

        // Exposure
        r *= exp_mult;
        g *= exp_mult;
        b *= exp_mult;

        // Temperature & Tint
        r += temp;
        b -= temp;
        g += tint;

        // Shadows / Highlights recovery
        let y = luma(r, g, b).clamp(0.0, 1.0);
        let sh_w = (1.0 - y).powi(2);
        let hi_w = y.powi(2);
        let mid_w = (1.0 - (y - 0.5).abs() * 2.0).max(0.0);

        let tone_shift = sh_adj * sh_w + hi_adj * hi_w;
        r += tone_shift;
        g += tone_shift;
        b += tone_shift;

        // 4-Way Color Wheels (Global + Shadows + Midtones + Highlights)
        let w_luma = g_wheel.luma + s_wheel.luma * sh_w + m_wheel.luma * mid_w + h_wheel.luma * hi_w;
        let w_x = (g_wheel.x + s_wheel.x * sh_w + m_wheel.x * mid_w + h_wheel.x * hi_w) * 0.35;
        let w_y = (g_wheel.y + s_wheel.y * sh_w + m_wheel.y * mid_w + h_wheel.y * hi_w) * 0.35;
        r += w_luma + w_x - w_y * 0.35;
        g += w_luma - w_x * 0.35 + w_y * 0.25;
        b += w_luma - w_x * 0.65 - w_y;

        // Contrast around 0.5
        r = (r - 0.5) * contrast + 0.5;
        g = (g - 0.5) * contrast + 0.5;
        b = (b - 0.5) * contrast + 0.5;

        // Saturation
        let y2 = luma(r, g, b);
        r = y2 + (r - y2) * sat;
        g = y2 + (g - y2) * sat;
        b = y2 + (b - y2) * sat;

        // LUT Presets
        match grade.lut {
            LutPreset::None => {}
            LutPreset::AppleLogToRec709 => {
                // Decode Apple Log transfer curve to linear, apply soft highlight roll-off + Rec.709 gamma
                let inv_apple_log = |v: f32| -> f32 {
                    let x = v.clamp(0.0, 1.0);
                    let lin = if x < 0.092864 {
                        ((x - 0.092864) / 0.258385).max(0.0)
                    } else {
                        2.0_f32.powf((x - 0.6955) / 0.08558) - 0.05641
                    };
                    let mapped = (lin * 1.15) / (1.0 + lin * 0.45);
                    mapped.clamp(0.0, 1.0).powf(1.0 / 2.2)
                };
                r = inv_apple_log(r);
                g = inv_apple_log(g);
                b = inv_apple_log(b);
                let yy = luma(r, g, b);
                r = yy + (r - yy) * 1.22;
                g = yy + (g - yy) * 1.22;
                b = yy + (b - yy) * 1.22;
            }
            LutPreset::TealAndOrange => {
                let yy = luma(r, g, b).clamp(0.0, 1.0);
                let sh = 1.0 - yy;
                r += yy * 0.10 - sh * 0.06;
                g += sh * 0.03;
                b += sh * 0.11 - yy * 0.08;
            }
            LutPreset::Kodak2383 => {
                r = (r - 0.5) * 1.12 + 0.51;
                g = (g - 0.5) * 1.08 + 0.50;
                b = (b - 0.5) * 1.10 + 0.48;
            }
            LutPreset::NoirBW => {
                let bw = ((luma(r, g, b) - 0.5) * 1.25 + 0.5).clamp(0.0, 1.0);
                r = bw;
                g = bw;
                b = bw;
            }
            LutPreset::WarmVintage => {
                r = r * 1.06 + 0.03;
                g = g * 1.01 + 0.01;
                b = b * 0.90;
            }
            LutPreset::CrispRec709 => {
                r = (r - 0.5) * 1.15 + 0.5;
                g = (g - 0.5) * 1.15 + 0.5;
                b = (b - 0.5) * 1.15 + 0.5;
            }
        }

        px[0] = clamp_u8(r * 255.0);
        px[1] = clamp_u8(g * 255.0);
        px[2] = clamp_u8(b * 255.0);
    }
}

pub fn apply_keyer_in_place(rgba: &mut [u8], width: u32, height: u32, keyer: &KeyerSettings) {
    if !keyer.enabled {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let pixel_count = w * h;
    if w == 0 || h == 0 || rgba.len() < pixel_count * 4 {
        return;
    }

    let kr = keyer.key_color[0] as f32 / 255.0;
    let kg = keyer.key_color[1] as f32 / 255.0;
    let kb = keyer.key_color[2] as f32 / 255.0;

    // Key color in CbCr chroma space
    let k_cb = -0.1687 * kr - 0.3313 * kg + 0.5 * kb;
    let k_cr = 0.5 * kr - 0.4187 * kg - 0.0813 * kb;

    let thresh = (keyer.strength * 0.52).max(0.02);
    let soft = (keyer.softness * 0.28).max(0.025);
    let spill = keyer.spill_suppression.clamp(0.0, 1.0);
    let fill = keyer.fill_holes.clamp(0.0, 1.0);
    let is_green_dominant = kg >= kr && kg >= kb;

    // 1. Compute initial smoothstepped chroma matte
    let mut alpha_buf = vec![1.0_f32; pixel_count];
    for (i, px) in rgba.chunks_exact(4).take(pixel_count).enumerate() {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;

        let cb = -0.1687 * r - 0.3313 * g + 0.5 * b;
        let cr = 0.5 * r - 0.4187 * g - 0.0813 * b;
        let dist = ((cb - k_cb).powi(2) + (cr - k_cr).powi(2)).sqrt();

        let mut alpha = if dist <= thresh {
            0.0
        } else if dist >= thresh + soft {
            1.0
        } else {
            let t = (dist - thresh) / soft;
            // Smoothstep curve eliminates harsh linear transitions
            t * t * (3.0 - 2.0 * t)
        };

        if fill > 0.001 && alpha > 0.12 {
            let boost = 1.0 + fill * 2.4;
            alpha = (alpha * boost).min(1.0);
        }

        if keyer.invert {
            alpha = 1.0 - alpha;
        }
        alpha_buf[i] = alpha;
    }

    // 2. Separable 3x3 Gaussian edge-feathering pass on alpha matte
    // Eliminates 4:2:0 chroma blockiness and jagged stair-stepped edges
    let passes = if keyer.softness > 0.30 { 2 } else { 1 };
    let mut tmp = vec![0.0_f32; pixel_count];
    for _ in 0..passes {
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(w - 1);
                tmp[row + x] =
                    (alpha_buf[row + xm] + 2.0 * alpha_buf[row + x] + alpha_buf[row + xp]) * 0.25;
            }
        }
        for y in 0..h {
            let ym = y.saturating_sub(1) * w;
            let y0 = y * w;
            let yp = (y + 1).min(h - 1) * w;
            for x in 0..w {
                let smoothed = (tmp[ym + x] + 2.0 * tmp[y0 + x] + tmp[yp + x]) * 0.25;
                // Preserve solid interior & clear background, feather only edges
                let orig = alpha_buf[y0 + x];
                alpha_buf[y0 + x] = if orig > 0.98 && smoothed > 0.85 {
                    orig
                } else {
                    smoothed
                };
            }
        }
    }

    // 3. Apply smoothed matte + studio-grade spill suppression
    for (i, px) in rgba.chunks_exact_mut(4).take(pixel_count).enumerate() {
        let alpha = alpha_buf[i].clamp(0.0, 1.0);

        if keyer.matte_view {
            let m = clamp_u8(alpha * 255.0);
            px[0] = m;
            px[1] = m;
            px[2] = m;
            px[3] = 255;
            continue;
        }

        if spill > 0.001 && alpha > 0.01 {
            let r = px[0] as f32 / 255.0;
            let g = px[1] as f32 / 255.0;
            let b = px[2] as f32 / 255.0;

            // Stronger spill removal along semi-transparent edges to prevent color halos
            let edge_boost = if alpha < 0.92 { (spill * 1.25).min(1.0) } else { spill };

            if is_green_dominant {
                let limit = r.max(b) * 0.65 + (r + b) * 0.5 * 0.35;
                if g > limit {
                    let suppressed_g = g - (g - limit) * edge_boost;
                    px[1] = clamp_u8(suppressed_g * 255.0);
                }
            } else {
                let limit = r.max(g) * 0.65 + (r + g) * 0.5 * 0.35;
                if b > limit {
                    let suppressed_b = b - (b - limit) * edge_boost;
                    px[2] = clamp_u8(suppressed_b * 255.0);
                }
            }
        }

        px[3] = clamp_u8((px[3] as f32 / 255.0) * alpha * 255.0);
    }
}

pub fn apply_effects_in_place(rgba: &mut [u8], width: u32, height: u32, effects: &[EffectInstance]) {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 {
        return;
    }

    for eff in effects {
        if !eff.enabled || eff.amount <= 0.001 {
            continue;
        }
        let amt = eff.amount.clamp(0.0, 1.0);
        match eff.kind {
            EffectType::Keyer => {
                // Handled via apply_keyer_in_place
            }
            EffectType::Sepia => {
                for px in rgba.chunks_exact_mut(4) {
                    let r = px[0] as f32;
                    let g = px[1] as f32;
                    let b = px[2] as f32;
                    let sr = 0.393 * r + 0.769 * g + 0.189 * b;
                    let sg = 0.349 * r + 0.686 * g + 0.168 * b;
                    let sb = 0.272 * r + 0.534 * g + 0.131 * b;
                    px[0] = clamp_u8(r + (sr - r) * amt);
                    px[1] = clamp_u8(g + (sg - g) * amt);
                    px[2] = clamp_u8(b + (sb - b) * amt);
                }
            }
            EffectType::Monochrome => {
                for px in rgba.chunks_exact_mut(4) {
                    let y = luma(px[0] as f32, px[1] as f32, px[2] as f32);
                    px[0] = clamp_u8(px[0] as f32 + (y - px[0] as f32) * amt);
                    px[1] = clamp_u8(px[1] as f32 + (y - px[1] as f32) * amt);
                    px[2] = clamp_u8(px[2] as f32 + (y - px[2] as f32) * amt);
                }
            }
            EffectType::Invert => {
                for px in rgba.chunks_exact_mut(4) {
                    px[0] = clamp_u8(px[0] as f32 + ((255.0 - px[0] as f32) - px[0] as f32) * amt);
                    px[1] = clamp_u8(px[1] as f32 + ((255.0 - px[1] as f32) - px[1] as f32) * amt);
                    px[2] = clamp_u8(px[2] as f32 + ((255.0 - px[2] as f32) - px[2] as f32) * amt);
                }
            }
            EffectType::Vignette => {
                let cx = w as f32 * 0.5;
                let cy = h as f32 * 0.5;
                let max_d = (cx * cx + cy * cy).sqrt().max(1.0);
                for y in 0..h {
                    let dy = (y as f32 - cy) / cy;
                    for x in 0..w {
                        let dx = (x as f32 - cx) / cx;
                        let dist = ((dx * dx + dy * dy).sqrt() / 1.414).clamp(0.0, 1.0);
                        let _ = max_d;
                        let falloff = (1.0 - (dist * dist * amt * 1.15)).clamp(0.1, 1.0);
                        let i = (y * w + x) * 4;
                        rgba[i] = clamp_u8(rgba[i] as f32 * falloff);
                        rgba[i + 1] = clamp_u8(rgba[i + 1] as f32 * falloff);
                        rgba[i + 2] = clamp_u8(rgba[i + 2] as f32 * falloff);
                    }
                }
            }
            EffectType::FilmGrain => {
                let strength = amt * 42.0;
                let mut seed: u32 = 0x1234_5678;
                for px in rgba.chunks_exact_mut(4) {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let n = (((seed >> 16) & 0xFF) as f32 / 255.0 - 0.5) * strength;
                    px[0] = clamp_u8(px[0] as f32 + n);
                    px[1] = clamp_u8(px[1] as f32 + n);
                    px[2] = clamp_u8(px[2] as f32 + n);
                }
            }
            EffectType::GaussianBlur => {
                let radius = (amt * 6.0).round() as usize;
                if radius > 0 {
                    box_blur_rgba(rgba, w, h, radius);
                }
            }
            EffectType::Sharpen => {
                let copy = rgba.to_vec();
                let k = amt * 1.2;
                for y in 1..h.saturating_sub(1) {
                    for x in 1..w.saturating_sub(1) {
                        let idx = (y * w + x) * 4;
                        for c in 0..3 {
                            let center = copy[idx + c] as f32;
                            let neighbors = (copy[((y - 1) * w + x) * 4 + c] as f32
                                + copy[((y + 1) * w + x) * 4 + c] as f32
                                + copy[(y * w + x - 1) * 4 + c] as f32
                                + copy[(y * w + x + 1) * 4 + c] as f32)
                                * 0.25;
                            rgba[idx + c] = clamp_u8(center + (center - neighbors) * k);
                        }
                    }
                }
            }
        }
    }
}

fn box_blur_rgba(rgba: &mut [u8], w: usize, h: usize, radius: usize) {
    let mut temp = vec![0u8; rgba.len()];
    let diam = (radius * 2 + 1) as f32;
    // Horizontal
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius).min(w - 1);
            let count = (x1 - x0 + 1) as f32;
            for sx in x0..=x1 {
                let idx = (y * w + sx) * 4;
                sum[0] += rgba[idx] as u32;
                sum[1] += rgba[idx + 1] as u32;
                sum[2] += rgba[idx + 2] as u32;
            }
            let out = (y * w + x) * 4;
            temp[out] = (sum[0] as f32 / count) as u8;
            temp[out + 1] = (sum[1] as f32 / count) as u8;
            temp[out + 2] = (sum[2] as f32 / count) as u8;
            temp[out + 3] = rgba[out + 3];
        }
    }
    let _ = diam;
    // Vertical
    for y in 0..h {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius).min(h - 1);
        let count = (y1 - y0 + 1) as f32;
        for x in 0..w {
            let mut sum = [0u32; 3];
            for sy in y0..=y1 {
                let idx = (sy * w + x) * 4;
                sum[0] += temp[idx] as u32;
                sum[1] += temp[idx + 1] as u32;
                sum[2] += temp[idx + 2] as u32;
            }
            let out = (y * w + x) * 4;
            rgba[out] = (sum[0] as f32 / count) as u8;
            rgba[out + 1] = (sum[1] as f32 / count) as u8;
            rgba[out + 2] = (sum[2] as f32 / count) as u8;
        }
    }
}

pub fn composite_layer(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src: &[u8],
    src_w: u32,
    src_h: u32,
    transform: &TransformSettings,
    opacity_override: Option<f32>,
) {
    let dw = dst_w as i32;
    let dh = dst_h as i32;
    let sw = src_w as f32;
    let sh = src_h as f32;
    if dw <= 0 || dh <= 0 || sw <= 0.0 || sh <= 0.0 {
        return;
    }

    let opacity = opacity_override.unwrap_or(transform.opacity).clamp(0.0, 1.0);
    if opacity <= 0.001 {
        return;
    }

    let is_identity = transform.rotation_deg.abs() < 0.01
        && (transform.scale_x - 1.0).abs() < 0.001
        && (transform.scale_y - 1.0).abs() < 0.001
        && transform.position_x.abs() < 0.001
        && transform.position_y.abs() < 0.001
        && transform.crop_left < 0.001
        && transform.crop_right < 0.001
        && transform.crop_top < 0.001
        && transform.crop_bottom < 0.001
        && transform.blend_mode == BlendMode::Normal
        && src_w == dst_w
        && src_h == dst_h;

    if is_identity {
        if opacity >= 0.999 && src.chunks_exact(4).all(|p| p[3] == 255) {
            dst.copy_from_slice(src);
            return;
        }
        let op_i = (opacity * 256.0) as u32;
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let sa = (s[3] as u32 * op_i) >> 8;
            if sa == 0 {
                continue;
            }
            if sa >= 255 {
                d[0] = s[0];
                d[1] = s[1];
                d[2] = s[2];
                d[3] = 255;
            } else {
                let inv = 255 - sa;
                d[0] = ((d[0] as u32 * inv + s[0] as u32 * sa) / 255) as u8;
                d[1] = ((d[1] as u32 * inv + s[1] as u32 * sa) / 255) as u8;
                d[2] = ((d[2] as u32 * inv + s[2] as u32 * sa) / 255) as u8;
                d[3] = 255;
            }
        }
        return;
    }

    let rad = -transform.rotation_deg.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let sx = transform.scale_x.max(0.01);
    let sy = transform.scale_y.max(0.01);

    // Normalized position offset (-1..1 relative to canvas half-size or pixel-scaled)
    let off_x = transform.position_x * (dst_w as f32 * 0.5);
    let off_y = -transform.position_y * (dst_h as f32 * 0.5);

    let d_cx = dst_w as f32 * 0.5 + off_x;
    let d_cy = dst_h as f32 * 0.5 + off_y;
    let s_cx = sw * 0.5;
    let s_cy = sh * 0.5;

    let fit_scale = (dst_w as f32 / sw).min(dst_h as f32 / sh);

    let crop_l = transform.crop_left.clamp(0.0, 0.95) * sw;
    let crop_r = (1.0 - transform.crop_right.clamp(0.0, 0.95)) * sw;
    let crop_t = transform.crop_top.clamp(0.0, 0.95) * sh;
    let crop_b = (1.0 - transform.crop_bottom.clamp(0.0, 0.95)) * sh;

    for dy in 0..dh {
        let py = dy as f32 - d_cy;
        for dx in 0..dw {
            let px = dx as f32 - d_cx;
            let rx = (px * cos_a - py * sin_a) / (sx * fit_scale) + s_cx;
            let ry = (px * sin_a + py * cos_a) / (sy * fit_scale) + s_cy;

            if rx < crop_l || rx >= crop_r || ry < crop_t || ry >= crop_b {
                continue;
            }
            if rx < 0.0 || rx >= sw || ry < 0.0 || ry >= sh {
                continue;
            }

            let ix = rx as usize;
            let iy = ry as usize;
            let s_idx = (iy * src_w as usize + ix) * 4;
            let d_idx = (dy as usize * dst_w as usize + dx as usize) * 4;

            let sa = (src[s_idx + 3] as f32 / 255.0) * opacity;
            let sr = src[s_idx] as f32;
            let sg = src[s_idx + 1] as f32;
            let sb = src[s_idx + 2] as f32;

            let dr = dst[d_idx] as f32;
            let dg = dst[d_idx + 1] as f32;
            let db = dst[d_idx + 2] as f32;

            let (br, bg, bb) = match transform.blend_mode {
                BlendMode::Normal => (sr, sg, sb),
                BlendMode::Add => ((dr + sr).min(255.0), (dg + sg).min(255.0), (db + sb).min(255.0)),
                BlendMode::Multiply => ((dr * sr) / 255.0, (dg * sg) / 255.0, (db * sb) / 255.0),
                BlendMode::Screen => (
                    255.0 - ((255.0 - dr) * (255.0 - sr)) / 255.0,
                    255.0 - ((255.0 - dg) * (255.0 - sg)) / 255.0,
                    255.0 - ((255.0 - db) * (255.0 - sb)) / 255.0,
                ),
            };

            dst[d_idx] = clamp_u8(dr * (1.0 - sa) + br * sa);
            dst[d_idx + 1] = clamp_u8(dg * (1.0 - sa) + bg * sa);
            dst[d_idx + 2] = clamp_u8(db * (1.0 - sa) + bb * sa);
            dst[d_idx + 3] = 255;
        }
    }
}

pub fn render_scope(rgba: &[u8], width: u32, height: u32, mode: ScopeMode) -> Option<ColorImage> {
    if mode == ScopeMode::Off || width == 0 || height == 0 {
        return None;
    }

    let sw = 256usize;
    let sh = 160usize;
    let mut out = vec![14u8; sw * sh * 4];
    for px in out.chunks_exact_mut(4) {
        px[0] = 14;
        px[1] = 15;
        px[2] = 18;
        px[3] = 255;
    }

    // Draw subtle IRE graticule lines
    for ire in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let y = ((1.0 - ire) * (sh - 1) as f32) as usize;
        for x in 0..sw {
            let idx = (y * sw + x) * 4;
            out[idx] = 36;
            out[idx + 1] = 38;
            out[idx + 2] = 44;
        }
    }

    let step_x = (width as usize / sw).max(1);
    let step_y = (height as usize / 120).max(1);

    match mode {
        ScopeMode::Off => return None,
        ScopeMode::LumaWaveform => {
            for y in (0..height as usize).step_by(step_y) {
                for x in (0..width as usize).step_by(step_x) {
                    let i = (y * width as usize + x) * 4;
                    let l = luma(rgba[i] as f32, rgba[i + 1] as f32, rgba[i + 2] as f32) / 255.0;
                    let sx = (x * sw / width as usize).min(sw - 1);
                    let sy = ((1.0 - l.clamp(0.0, 1.0)) * (sh - 1) as f32) as usize;
                    let o = (sy * sw + sx) * 4;
                    out[o] = out[o].saturating_add(28);
                    out[o + 1] = out[o + 1].saturating_add(64);
                    out[o + 2] = out[o + 2].saturating_add(48);
                }
            }
        }
        ScopeMode::RgbParade => {
            let third = sw / 3;
            for y in (0..height as usize).step_by(step_y) {
                for x in (0..width as usize).step_by(step_x) {
                    let i = (y * width as usize + x) * 4;
                    let col = (x * third / width as usize).min(third - 1);
                    for c in 0..3 {
                        let val = rgba[i + c] as f32 / 255.0;
                        let sx = c * third + col;
                        let sy = ((1.0 - val) * (sh - 1) as f32) as usize;
                        let o = (sy * sw + sx) * 4;
                        out[o + c] = out[o + c].saturating_add(65);
                    }
                }
            }
        }
        ScopeMode::Vectorscope => {
            let cx = sw as f32 * 0.5;
            let cy = sh as f32 * 0.5;
            let rad = (sh as f32 * 0.45).min(cx * 0.8);
            // Draw circle
            for deg in 0..360 {
                let a = (deg as f32).to_radians();
                let gx = (cx + a.cos() * rad) as usize;
                let gy = (cy + a.sin() * rad) as usize;
                if gx < sw && gy < sh {
                    let o = (gy * sw + gx) * 4;
                    out[o] = 52;
                    out[o + 1] = 54;
                    out[o + 2] = 62;
                }
            }
            for y in (0..height as usize).step_by(step_y) {
                for x in (0..width as usize).step_by(step_x) {
                    let i = (y * width as usize + x) * 4;
                    let r = rgba[i] as f32 / 255.0;
                    let g = rgba[i + 1] as f32 / 255.0;
                    let b = rgba[i + 2] as f32 / 255.0;
                    let cb = -0.1687 * r - 0.3313 * g + 0.5 * b;
                    let cr = 0.5 * r - 0.4187 * g - 0.0813 * b;
                    let sx = (cx + cb * rad * 1.8) as isize;
                    let sy = (cy - cr * rad * 1.8) as isize;
                    if sx >= 0 && sx < sw as isize && sy >= 0 && sy < sh as isize {
                        let o = (sy as usize * sw + sx as usize) * 4;
                        out[o] = out[o].saturating_add(30);
                        out[o + 1] = out[o + 1].saturating_add(70);
                        out[o + 2] = out[o + 2].saturating_add(55);
                    }
                }
            }
        }
        ScopeMode::Histogram => {
            let mut bins = [[0u32; 256]; 3];
            let mut max_c = 1u32;
            for y in (0..height as usize).step_by(step_y) {
                for x in (0..width as usize).step_by(step_x) {
                    let i = (y * width as usize + x) * 4;
                    for c in 0..3 {
                        let b = rgba[i + c] as usize;
                        bins[c][b] += 1;
                        if bins[c][b] > max_c {
                            max_c = bins[c][b];
                        }
                    }
                }
            }
            for x in 0..sw {
                for c in 0..3 {
                    let h_norm = bins[c][x] as f32 / max_c as f32;
                    let bar_h = (h_norm * (sh - 4) as f32) as usize;
                    for dy in 0..bar_h {
                        let sy = sh - 1 - dy;
                        let o = (sy * sw + x) * 4;
                        out[o + c] = out[o + c].saturating_add(160);
                    }
                }
            }
        }
    }

    Some(ColorImage::from_rgba_unmultiplied([sw, sh], &out))
}

/// Renders a Title clip directly onto an RGBA canvas (used during final video export).
pub fn draw_title_onto_rgba(rgba: &mut [u8], w: u32, h: u32, title: &TitleSettings) {
    let scale = ((h as f32 / 1080.0) * (title.font_size / 14.0)).max(2.0) as i32;
    let text = title.text.to_uppercase();
    let text_w = (text.len() as i32) * 6 * scale;
    let text_h = 7 * scale;

    match title.style {
        TitleStyle::Basic | TitleStyle::CenteredCinematic => {
            let x0 = (w as i32 - text_w) / 2;
            let y0 = (h as i32 - text_h) / 2;
            draw_bitmap_str(rgba, w, h, &text, x0, y0, scale, title.color);
        }
        TitleStyle::KineticBold => {
            let pad_x = 24;
            let pad_y = 16;
            let bx0 = ((w as i32 - text_w) / 2 - pad_x).max(0);
            let by0 = ((h as i32 - text_h) / 2 - pad_y).max(0);
            let bx1 = (bx0 + text_w + pad_x * 2).min(w as i32);
            let by1 = (by0 + text_h + pad_y * 2).min(h as i32);
            fill_rect_alpha(rgba, w, h, bx0, by0, bx1, by1, [0, 0, 0, 175]);
            draw_bitmap_str(
                rgba,
                w,
                h,
                &text,
                (w as i32 - text_w) / 2,
                (h as i32 - text_h) / 2,
                scale,
                title.color,
            );
        }
        TitleStyle::LowerThird => {
            let x0 = (w as f32 * 0.07) as i32;
            let y0 = (h as f32 * 0.80) as i32;
            let sub = title.subtitle.to_uppercase();
            let sub_scale = (scale / 2).max(1);
            let box_w = text_w.max((sub.len() as i32) * 6 * sub_scale) + 32;
            let box_h = text_h + 7 * sub_scale + 26;
            fill_rect_alpha(
                rgba,
                w,
                h,
                x0 - 12,
                y0 - 10,
                x0 - 12 + box_w,
                y0 - 10 + box_h,
                [0, 0, 0, 180],
            );
            fill_rect_alpha(
                rgba,
                w,
                h,
                x0 - 12,
                y0 - 10,
                x0 - 6,
                y0 - 10 + box_h,
                [56, 132, 244, 255],
            );
            draw_bitmap_str(rgba, w, h, &text, x0, y0, scale, title.color);
            if !sub.is_empty() {
                draw_bitmap_str(
                    rgba,
                    w,
                    h,
                    &sub,
                    x0,
                    y0 + text_h + 8,
                    sub_scale,
                    [190, 195, 210, 255],
                );
            }
        }
    }
}

fn fill_rect_alpha(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    col: [u8; 4],
) {
    let a = col[3] as f32 / 255.0;
    for y in y0.max(0)..y1.min(h as i32) {
        for x in x0.max(0)..x1.min(w as i32) {
            let idx = (y as usize * w as usize + x as usize) * 4;
            rgba[idx] = clamp_u8(rgba[idx] as f32 * (1.0 - a) + col[0] as f32 * a);
            rgba[idx + 1] = clamp_u8(rgba[idx + 1] as f32 * (1.0 - a) + col[1] as f32 * a);
            rgba[idx + 2] = clamp_u8(rgba[idx + 2] as f32 * (1.0 - a) + col[2] as f32 * a);
        }
    }
}

fn draw_bitmap_str(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    s: &str,
    x0: i32,
    y0: i32,
    scale: i32,
    col: [u8; 4],
) {
    for (ci, ch) in s.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = x0 + (ci as i32) * 6 * scale;
        for (row, &bits) in glyph.iter().enumerate() {
            for col_bit in 0..5 {
                if (bits >> (4 - col_bit)) & 1 == 1 {
                    let px0 = gx + col_bit * scale;
                    let py0 = y0 + row as i32 * scale;
                    fill_rect_alpha(rgba, w, h, px0, py0, px0 + scale, py0 + scale, col);
                }
            }
        }
    }
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        ' ' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        _ => [0b00000, 0b01110, 0b01010, 0b01010, 0b01110, 0b00000, 0b00000],
    }
}
