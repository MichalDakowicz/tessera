//! Per-pixel alpha recovery for the alpha path (see `surface.rs`). The frame is drawn twice with
//! GDI, over black and over white, and the difference per pixel is the coverage the content
//! really has: antialiased glyph edges, soft icon pixels and rounded faces come out with
//! partial alpha instead of an opaque fringe. The background is then composited underneath.

use super::surface::Spec;

/// Premultiplied 0xAARRGGBB of `black` (content over black) and `white` (the same content over
/// white), with `spec.bg` at `spec.bg_a` laid under it. Pure arithmetic, so it is unit tested.
fn recover(black: u32, white: u32, spec: &Spec) -> u32 {
    let ch = |p: u32, s: u32| (p >> s) & 0xFF;
    // Over white a channel gains 255 * (1 - alpha); take the smallest gain so a noisy channel
    // can only make the pixel more opaque, never see-through.
    let gain = (0..3).map(|i| ch(white, i * 8).saturating_sub(ch(black, i * 8))).min().unwrap_or(0);
    let a = 255 - gain;
    let inv = 255 - a;
    let bga = u32::from(spec.bg_a);
    let out_a = a + (bga * inv + 127) / 255;
    let mix = |s: u32| {
        // Over black the colour is already premultiplied by the coverage.
        let c = ch(black, s).min(a);
        let bg = (ch(spec.bg & 0xFF_FFFF, s) * bga + 127) / 255;
        (c + (bg * inv + 127) / 255).min(out_a)
    };
    (out_a << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

/// Un-premultiply to straight colour with alpha in the top byte.
fn straight(p: u32) -> u32 {
    let a = p >> 24;
    if a == 0 || a == 255 {
        return p;
    }
    let ch = |s: u32| ((((p >> s) & 0xFF) * 255 + a / 2) / a).min(255);
    (a << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn premul(p: u32) -> u32 {
    let a = p >> 24;
    if a == 255 {
        return p;
    }
    let ch = |s: u32| ((((p >> s) & 0xFF) * a + 127) / 255) << s;
    (a << 24) | ch(16) | ch(8) | ch(0)
}

/// Coverage (0..=1) and border weight (0..=1) of the pixel at (`x`, `y`) for a rounded
/// rectangle of `w` by `h` with corner radius `r`. Distance based, so edges are antialiased.
fn shape(w: i32, h: i32, r: i32, x: i32, y: i32) -> (f32, f32) {
    let (hw, hh, r) = (w as f32 / 2.0, h as f32 / 2.0, r as f32);
    let (qx, qy) = ((x as f32 + 0.5 - hw).abs() - (hw - r), (y as f32 + 0.5 - hh).abs() - (hh - r));
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    let t = -d;
    ((t + 0.5).clamp(0.0, 1.0), (1.5 - t).clamp(0.0, 1.0))
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// Turn the two GDI passes into premultiplied per-pixel alpha, written into `black`.
pub(crate) fn finish_pair(black: &mut [u32], white: &[u32], w: i32, h: i32, spec: &Spec) {
    for (b, &wh) in black.iter_mut().zip(white) {
        *b = recover(*b, wh, spec);
    }
    let Some(r) = spec.round else { return };
    let r = r.clamp(0, (w / 2).min(h / 2));
    let mut one = |x: i32, y: i32| {
        let (cov, bw) = shape(w, h, r, x, y);
        let p = &mut black[(y * w + x) as usize];
        let s = straight(*p);
        let a = (s >> 24) as f32;
        let rgb = lerp(s & 0xFF_FFFF, spec.border, bw);
        let a = ((a + (255.0 - a) * bw) * cov).round() as u32;
        *p = premul((a << 24) | rgb);
    };
    for y in 0..h {
        if y < 2 || y >= h - 2 {
            (0..w).for_each(|x| one(x, y));
        } else {
            (0..(r + 2).min(w)).for_each(|x| one(x, y));
            ((w - r - 2).max(r + 2)..w).for_each(|x| one(x, y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(a: u8, round: Option<i32>) -> Spec {
        Spec { bg: 0x1C1C1C, bg_a: a, border: 0x363636, round }
    }

    /// Run one pixel through the pair pass.
    fn one(black: u32, white: u32, s: &Spec) -> u32 {
        let mut b = [black];
        finish_pair(&mut b, &[white], 1, 1, s);
        b[0]
    }

    #[test]
    fn background_pixel_takes_the_background_alpha() {
        // Nothing drawn: black stays black, white stays white.
        // 0x1C * 128 / 255 rounds to 0x0E.
        assert_eq!(one(0, 0xFF_FFFF, &spec(128, None)), 0x8000_0000 | 0x0E0E0E);
        assert_eq!(one(0, 0xFF_FFFF, &spec(255, None)), 0xFF1C_1C1C);
        assert_eq!(one(0, 0xFF_FFFF, &spec(0, None)), 0);
    }

    #[test]
    fn opaque_content_stays_opaque_and_exact() {
        assert_eq!(one(0x22D3EE, 0x22D3EE, &spec(128, None)), 0xFF22_D3EE);
        assert_eq!(one(0x22D3EE, 0x22D3EE, &spec(0, None)), 0xFF22_D3EE);
    }

    #[test]
    fn half_covered_edge_has_half_alpha() {
        // White at 50 % coverage: over black 0x80, over white 0xFF.
        // Clear background: premultiplied 50 % white, no opaque fringe.
        assert_eq!(one(0x80_8080, 0xFF_FFFF, &spec(0, None)), 0x8080_8080);
        // Over an opaque background it blends: 0x80 + 0x1C * 127 / 255 = 0x8E.
        assert_eq!(one(0x80_8080, 0xFF_FFFF, &spec(255, None)), 0xFF8E_8E8E);
        // Over a 50 % background the result is still translucent, never fully opaque.
        let p = one(0x80_8080, 0xFF_FFFF, &spec(128, None));
        assert!(p >> 24 > 128 && p >> 24 < 255, "{p:08X}");
    }

    #[test]
    fn rounded_shape_is_clear_outside_and_outlined_inside() {
        let (w, h) = (40, 20);
        let mut px = vec![0; (w * h) as usize];
        finish_pair(&mut px, &vec![0xFF_FFFF; (w * h) as usize], w, h, &spec(255, Some(8)));
        // The very corner is outside the curve.
        assert_eq!(px[0] >> 24, 0);
        // Mid top edge is the outline colour, fully opaque.
        assert_eq!(px[20], 0xFF36_3636);
        // Deep inside keeps the background.
        assert_eq!(px[(10 * w + 20) as usize], 0xFF1C_1C1C);
        // Left edge middle is outlined too.
        assert_eq!(px[(10 * w) as usize], 0xFF36_3636);
    }

    #[test]
    fn zero_radius_still_outlines() {
        let mut px = vec![0; 100];
        finish_pair(&mut px, &[0xFF_FFFF; 100], 10, 10, &spec(255, Some(0)));
        assert_eq!(px[0], 0xFF36_3636);
        assert_eq!(px[55], 0xFF1C_1C1C);
    }
}
