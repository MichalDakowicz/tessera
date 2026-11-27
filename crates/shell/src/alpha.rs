//! Per-pixel alpha recovery for the alpha path (see `surface.rs`). The frame is drawn twice with
//! GDI, over black and over white, and the difference per pixel is the coverage the content
//! really has: antialiased glyph edges, soft icon pixels and rounded faces come out with
//! partial alpha instead of an opaque fringe. The background is then composited underneath.

use super::surface::Spec;

/// Coverage a channel needs before its own over-black value divided by it is trusted as colour.
const TRUST: u32 = 32;

/// Pixels a hint stays valid for after the trusted pixel that set it, in the same row.
const RUN: u32 = 8;

/// Coverage a channel needs to count as evidence that a pixel matches the hint.
const EVIDENCE: u32 = 4;

/// Text colour carried from pixel to pixel within one row. Text keeps one colour across its
/// glyphs, so the faint edge pixels around it can take their unlit channels from it.
#[derive(Clone, Copy, Default)]
struct Hint {
    /// Straight text colour (B, G, R, as the DIB packs it) last read off a ClearType pixel whose
    /// channels were all covered enough to trust.
    rgb: Option<[u32; 3]>,
    /// Pixels since that one: 1 for its right neighbour.
    age: u32,
}

/// Premultiplied 0xAARRGGBB of `black` (content over black) and `white` (the same content over
/// white), with `spec.bg` at `spec.bg_a` laid under it. Pure arithmetic, so it is unit tested.
///
/// Most pixels have one coverage in all three channels. ClearType text (the alpha path draws it
/// with the natural, unhinted metrics) has a coverage per channel; that is folded into one
/// grayscale coverage so the glyphs get no colour fringes, and the text colour is kept. `hint`
/// carries the text colour from pixel to pixel (see [`text_colour`]).
fn recover(black: u32, white: u32, spec: &Spec, hint: &mut Hint) -> u32 {
    let ch = |p: u32, s: u32| (p >> s) & 0xFF;
    // Over white a channel gains 255 * (1 - alpha), so its coverage is 255 minus the gain.
    let cov: [u32; 3] = std::array::from_fn(|i| 255 - ch(white, i as u32 * 8).saturating_sub(ch(black, i as u32 * 8)));
    let (lo, hi) = (cov.iter().copied().min().unwrap_or(0), cov.iter().copied().max().unwrap_or(0));
    // Within rounding noise take the largest coverage, so a noisy channel can only make the pixel
    // more opaque, never see-through. Further apart it is ClearType text: average.
    let a = if hi - lo < 2 { hi } else { (cov[0] + cov[1] + cov[2] + 1) / 3 };
    let inv = 255 - a;
    let bga = u32::from(spec.bg_a);
    let out_a = a + (bga * inv + 127) / 255;
    // Colour premultiplied by the coverage. Over black it already is, per channel.
    let paint: [u32; 3] = if hi - lo < 2 {
        std::array::from_fn(|i| ch(black, (2 - i as u32) * 8).min(a))
    } else {
        text_colour(black, &cov, a, hint)
    };
    let mix = |s: u32, c: u32| {
        let bg = (ch(spec.bg & 0xFF_FFFF, s) * bga + 127) / 255;
        (c + (bg * inv + 127) / 255).min(out_a)
    };
    (out_a << 24) | (mix(16, paint[0]) << 16) | (mix(8, paint[1]) << 8) | mix(0, paint[2])
}

/// Premultiplied colour (R, G, B order) of a pixel with per-channel coverage `cov` (B, G, R order,
/// as the DIB packs it) folded to the single alpha `a`. No allocation.
///
/// The straight colour of a channel is its over-black value divided by its coverage. That is
/// trusted from `TRUST` up; below it GDI's rounding leaves only an interval of possible values, and
/// at 0 nothing is known. Such a faint channel takes, in order:
/// - the `hint` colour, when it explains every channel of this pixel within rounding and the
///   pixel says enough to tell it apart: it is the right neighbour of the pixel that set the
///   hint, or at least two of its channels have `EVIDENCE` coverage. One lit channel alone often
///   matches other text too (white and orange share red). Pixels with all channels trusted set
///   the hint, so vivid text keeps its hue at its faint edges.
/// - the grey estimate `sum(black) * 255 / sum(cov)` (the coverage weighted mean, not pulled
///   around by one noisy channel), when the channel's interval allows it, so white and grey text
///   get no tint from rounding noise.
/// - otherwise the channel's own division, which the interval says grey cannot be.
///
/// The result is that straight colour times the one alpha, so no channel can exceed `a`.
fn text_colour(black: u32, cov: &[u32; 3], a: u32, hint: &mut Hint) -> [u32; 3] {
    let chan = |i: usize| (black >> (i as u32 * 8)) & 0xFF;
    let own = |i: usize| ((chan(i) * 255 + cov[i] / 2).checked_div(cov[i]).unwrap_or(0)).min(255);
    // Straight value `s` rounds to this channel's over-black value: |s * cov - black * 255| <= 127.5.
    let fits = |s: u32, i: usize| (2 * s * cov[i]).abs_diff(510 * chan(i)) <= 255;
    let premul = |s: [u32; 3]| -> [u32; 3] { std::array::from_fn(|k| ((s[2 - k] * a + 127) / 255).min(a)) };
    if cov.iter().all(|&c| c >= TRUST) {
        let s = std::array::from_fn(own);
        *hint = Hint { rgb: Some(s), age: 0 };
        return premul(s);
    }
    let (sum_b, sum_c) = (0..3).fold((0, 0), |(b, c), i| (b + chan(i), c + cov[i]));
    let grey = ((sum_b * 255 + sum_c / 2).checked_div(sum_c).unwrap_or(0)).min(255);
    // The hint is this pixel's colour only if every channel agrees with it: within 1 of the
    // over-black value, plus a little more on well covered channels for GDI's own rounding.
    let evidence = cov.iter().filter(|&&c| c >= EVIDENCE).count();
    let near = hint.rgb.filter(|h| {
        (hint.age <= 1 || evidence >= 2)
            && (0..3).all(|i| (h[i] * cov[i]).abs_diff(chan(i) * 255) <= 255 * (1 + cov[i] / 32))
    });
    premul(std::array::from_fn(|i| match near {
        _ if cov[i] >= TRUST => own(i),
        Some(h) => h[i],
        None if fits(grey, i) => grey,
        None => own(i),
    }))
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
/// The 0xRRGGBB to paint in `pass` (0 over black, 1 over white) so that `argb` (0xAARRGGBB,
/// straight) comes out of the pair at its own alpha: its premultiplied colour over black, plus
/// the white that shows through over white.
pub(crate) fn ink(argb: u32, pass: usize) -> u32 {
    let a = argb >> 24;
    let lift = if pass == 0 { 0 } else { 255 - a };
    let ch = |s: u32| ((((argb >> s) & 0xFF) * a + 127) / 255 + lift) << s;
    ch(16) | ch(8) | ch(0)
}

pub(crate) fn finish_pair(black: &mut [u32], white: &[u32], w: i32, h: i32, spec: &Spec) {
    // The hint stays local: it starts empty on every row and expires `RUN` pixels after the
    // trusted pixel that set it, so it cannot reach another line or another widget's text.
    let row = w.max(1) as usize;
    for (bs, ws) in black.chunks_mut(row).zip(white.chunks(row)) {
        let mut hint = Hint::default();
        for (b, &wh) in bs.iter_mut().zip(ws) {
            hint.age = hint.age.saturating_add(1);
            if hint.age > RUN {
                hint.rgb = None;
            }
            *b = recover(*b, wh, spec, &mut hint);
        }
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
    fn ink_comes_out_at_its_own_alpha() {
        let s = spec(0, None);
        assert_eq!(one(ink(0x33FF_FFFF, 0), ink(0x33FF_FFFF, 1), &s), 0x3333_3333);
        assert_eq!(one(ink(0x3300_0000, 0), ink(0x3300_0000, 1), &s), 0x3300_0000);
        assert_eq!(one(ink(0xFF12_3456, 0), ink(0xFF12_3456, 1), &s), 0xFF12_3456);
        assert_eq!((ink(0x33FF_FFFF, 0), ink(0x33FF_FFFF, 1)), (0x333333, 0xFFFFFF));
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
    fn cleartype_text_folds_to_grayscale_coverage() {
        // White text, per channel coverage B 64, G 128, R 192 (the DIB packs B in the low byte).
        let black = 0x00C0_8040;
        let white = 0x00FF_FFFF;
        let p = one(black, white, &spec(0, None));
        // Mean coverage 128, text colour white: premultiplied grey, no fringe.
        assert_eq!(p, 0x8080_8080);
        // Black text: nothing over black, the coverage still comes from the white pass.
        let p = one(0, 0x0040_80BD, &spec(0, None));
        assert_eq!(p >> 24, 128);
        assert_eq!(p & 0xFF_FFFF, 0);
    }

    /// The (over black, over white) DIB pixels of text colour `rgb` with per-channel coverage
    /// `cov` (B, G, R), as GDI would produce them.
    fn text_pair(rgb: u32, cov: [u32; 3]) -> (u32, u32) {
        let (mut b, mut w) = (0, 0);
        for (i, &c) in cov.iter().enumerate() {
            let s = (rgb >> (8 * i)) & 0xFF; // i = 0 is B, as in the DIB
            let black = (s * c + 127) / 255;
            b |= black << (8 * i);
            w |= (black + 255 - c) << (8 * i);
        }
        (b, w)
    }

    /// Straight colour of a premultiplied pixel; asserts no channel exceeds alpha.
    fn straight_of(p: u32) -> [i32; 3] {
        let a = p >> 24;
        [16, 8, 0].map(|s| {
            let c = (p >> s) & 0xFF;
            assert!(c <= a, "{p:08X}");
            ((c * 255 + a / 2) / a) as i32
        })
    }

    fn near(got: [i32; 3], rgb: u32) {
        for (k, s) in [16, 8, 0].into_iter().enumerate() {
            let want = ((rgb >> s) & 0xFF) as i32;
            assert!((got[k] - want).abs() <= 4, "{got:?} vs {rgb:06X}");
        }
    }

    #[test]
    fn coloured_cleartype_text_keeps_its_colour() {
        for (rgb, cov) in [(0x22D3EE, [200, 120, 60]), (0xFF8800, [60, 150, 230]), (0x22D3EE, [250, 100, 40])] {
            let (b, w) = text_pair(rgb, cov);
            near(straight_of(one(b, w, &spec(0, None))), rgb);
        }
    }

    #[test]
    fn faint_white_text_has_no_tint() {
        let (b, w) = text_pair(0xFFFFFF, [10, 20, 30]);
        let p = one(b, w, &spec(0, None));
        let c = straight_of(p);
        assert_eq!(c, [255, 255, 255], "{p:08X}");
        // Partly trusted channels too.
        let (b, w) = text_pair(0xFFFFFF, [10, 100, 200]);
        assert_eq!(straight_of(one(b, w, &spec(0, None))), [255, 255, 255]);
    }

    /// Premultiplied colour of `p` is within `tol` (of 255) of text colour `rgb` at its alpha.
    fn premul_near(p: u32, rgb: u32, tol: u32) {
        let a = p >> 24;
        for s in [16, 8, 0] {
            let want = (((rgb >> s) & 0xFF) * a + 127) / 255;
            assert!(((p >> s) & 0xFF).abs_diff(want) <= tol, "{p:08X} vs {rgb:06X} at alpha {a}");
        }
    }

    /// ClearType spreads of 10 %, 50 % and 100 % mean coverage (B, G, R), with the faint
    /// channel on either side.
    const SPREADS: [[u32; 3]; 8] = [
        [16, 26, 36],
        [36, 26, 16],
        [77, 128, 179],
        [230, 128, 20],
        [20, 128, 230],
        [255, 255, 255],
        [255, 240, 200],
        [200, 240, 255],
    ];

    #[test]
    fn vivid_text_edges_keep_their_hue() {
        // Tolerance: 3 of 255 per premultiplied channel. The old grey fallback missed by 15 to 50.
        for rgb in [0x22D3EE, 0xFF8800] {
            for cov in SPREADS {
                let (b, w) = text_pair(rgb, cov);
                premul_near(one(b, w, &spec(0, None)), rgb, 3);
            }
        }
    }

    /// Run a row of (over black, over white) pixels through the pair pass.
    fn row<const N: usize>(px: [(u32, u32); N]) -> [u32; N] {
        let mut b = px.map(|p| p.0);
        finish_pair(&mut b, &px.map(|p| p.1), N as i32, 1, &spec(0, None));
        b
    }

    #[test]
    fn unlit_channel_takes_the_nearby_text_colour() {
        // An edge pixel with no coverage at all in one channel says nothing about that channel;
        // the trusted text pixel before it does. Tolerance: 1 of 255 per premultiplied channel.
        for rgb in [0x22D3EE, 0xFF8800] {
            let core = text_pair(rgb, [200, 120, 60]);
            for edge in [[90, 40, 0], [0, 40, 90], [50, 20, 0], [0, 20, 50], [26, 0, 0]] {
                let out = row([core, text_pair(rgb, edge)]);
                premul_near(out[1], rgb, 1);
            }
        }
    }

    #[test]
    fn text_colour_of_other_text_is_not_borrowed() {
        // White text next to cyan text keeps its own colour at an edge with an unlit channel.
        let out = row([text_pair(0x22D3EE, [200, 120, 60]), text_pair(0xFFFFFF, [40, 20, 0])]);
        assert_eq!(straight_of(out[1]), [255, 255, 255], "{:08X}", out[1]);
        // The latest trusted text pixel wins: orange after cyan.
        let (cyan, orange) = (text_pair(0x22D3EE, [200, 120, 60]), text_pair(0xFF8800, [200, 120, 60]));
        let out = row([cyan, orange, text_pair(0xFF8800, [0, 40, 90])]);
        premul_near(out[2], 0xFF8800, 1);
    }

    /// Fully transparent background pixel, as a gap between words.
    const GAP: (u32, u32) = (0, 0xFF_FFFF);

    #[test]
    fn one_shared_channel_does_not_borrow_other_text_colour() {
        // White text after orange text: an edge lit almost only in red, which both share, has
        // no evidence for the orange hint and stays white.
        let orange = text_pair(0xFF8800, [200, 120, 60]);
        let edge = text_pair(0xFFFFFF, [0, 1, 60]);
        let out = row([orange, GAP, edge]);
        premul_near(out[2], 0xFFFFFF, 1);
    }

    #[test]
    fn adjacent_edge_may_borrow_neighbouring_text_colour() {
        // Accepted: from one lit channel an adjacent edge cannot be told apart from the
        // neighbour's own edge; see the 8 px expiry and two-channel rule for farther pixels.
        let orange = text_pair(0xFF8800, [200, 120, 60]);
        let edge = text_pair(0xFFFFFF, [0, 0, 90]);
        let out = row([orange, edge]);
        near(straight_of(out[1]), 0xFF8800);
        premul_near(out[1], 0xFF8800, 1);
    }

    #[test]
    fn hint_does_not_cross_rows() {
        // The hint from the end of row 0 must not reach the start of row 1, even though the two
        // pixels sit next to each other in the buffer.
        let orange = text_pair(0xFF8800, [200, 120, 60]);
        let edge = text_pair(0xFFFFFF, [0, 1, 60]);
        let mut b = [GAP.0, orange.0, edge.0, GAP.0];
        finish_pair(&mut b, &[GAP.1, orange.1, edge.1, GAP.1], 2, 2, &spec(0, None));
        premul_near(b[2], 0xFFFFFF, 1);
    }

    #[test]
    fn hint_expires_after_a_run() {
        // Yellow and white share green and red, so two lit channels fit the yellow hint. Close
        // by that is taken as the same text; further away the hint has expired.
        let yellow = text_pair(0xFFFF00, [200, 120, 60]);
        let edge = text_pair(0xFFFFFF, [0, 20, 60]);
        let out = row([yellow, GAP, GAP, GAP, GAP, GAP, GAP, GAP, GAP, edge]);
        premul_near(out[9], 0xFFFFFF, 1);
        let out = row([yellow, GAP, edge]);
        premul_near(out[2], 0xFFFF00, 1);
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
