//! A small encoder for BC1, BC2 and BC3, for levels made at load. Range fit: a block's end points are its two
//! outermost colours along the line its colours lie on, and each texel takes the nearest colour between them.

use super::{DdsKind, alpha_palette, colour_palette};
use crate::Rgba;

/// A texel under this alpha is clear in BC1, which knows only clear and opaque.
const CLEAR_BELOW: u8 = 128;

/// `picture` as blocks of `kind`, row by row. Blocks over the right and lower edge repeat its last texels.
///
/// # Panics
/// For [`DdsKind::Uncompressed`], which has no blocks.
pub fn encode(kind: DdsKind, picture: &Rgba) -> Vec<u8> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let mut out = Vec::with_capacity(super::packed_len(kind, picture.width, picture.height));
    for by in (0..h).step_by(4) {
        for bx in (0..w).step_by(4) {
            let texels: [[u8; 4]; 16] = std::array::from_fn(|i| {
                let at = ((by + i / 4).min(h - 1) * w + (bx + i % 4).min(w - 1)) * 4;
                picture.pixels[at..at + 4].try_into().expect("four bytes")
            });
            match kind {
                DdsKind::Bc1 => {}
                DdsKind::Bc2 => out.extend(bc2_alpha(&texels)),
                DdsKind::Bc3 => out.extend(bc3_alpha(&texels)),
                DdsKind::Uncompressed => panic!("no blocks in an uncompressed picture"),
            }
            out.extend(colours(&texels, kind == DdsKind::Bc1));
        }
    }
    out
}

fn bc2_alpha(texels: &[[u8; 4]; 16]) -> [u8; 8] {
    let four_bits = |t: [u8; 4]| ((t[3] as u32 * 15 + 127) / 255) as u8;
    std::array::from_fn(|i| four_bits(texels[i * 2]) | four_bits(texels[i * 2 + 1]) << 4)
}

fn bc3_alpha(texels: &[[u8; 4]; 16]) -> [u8; 8] {
    let (mut low, mut high) = (u8::MAX, 0);
    for t in texels {
        (low, high) = (low.min(t[3]), high.max(t[3]));
    }
    let mut bits = 0u64;
    // One alpha: every selector 0, the first end point.
    if low < high {
        let palette = alpha_palette(high, low);
        for (i, t) in texels.iter().enumerate() {
            let nearest = (0..8).min_by_key(|&n| palette[n].abs_diff(t[3])).unwrap_or(0);
            bits |= (nearest as u64) << (3 * i);
        }
    }
    let b = bits.to_le_bytes();
    [high, low, b[0], b[1], b[2], b[3], b[4], b[5]]
}

/// The colour half of a block. `may_clear` (BC1): texels under [`CLEAR_BELOW`] become clear.
fn colours(texels: &[[u8; 4]; 16], may_clear: bool) -> [u8; 8] {
    let clear = |t: &[u8; 4]| may_clear && t[3] < CLEAR_BELOW;
    let any_clear = texels.iter().any(clear);
    let (a, b) = end_points(texels.iter().filter(|t| !clear(t)));
    let (a, b) = (rgb565(a), rgb565(b));
    // The order of the end points says whether a BC1 block has a clear texel.
    let (c0, c1) = if any_clear { (a.min(b), a.max(b)) } else { (a.max(b), a.min(b)) };
    let palette = colour_palette(c0, c1, !may_clear);
    // Equal end points are one colour, and in BC1 they make the fourth one clear.
    let choices = match (c0 == c1, any_clear) {
        (true, _) => 1,
        (false, true) => 3,
        (false, false) => 4,
    };
    let mut selectors = 0u32;
    for (i, t) in texels.iter().enumerate() {
        let chosen = if clear(t) { 3 } else { (0..choices).min_by_key(|&n| distance(t, &palette[n])).unwrap_or(0) };
        selectors |= (chosen as u32) << (2 * i);
    }
    let (e0, e1, s) = (c0.to_le_bytes(), c1.to_le_bytes(), selectors.to_le_bytes());
    [e0[0], e0[1], e1[0], e1[1], s[0], s[1], s[2], s[3]]
}

fn distance(a: &[u8; 4], b: &[u8; 4]) -> u32 {
    (0..3).map(|c| (a[c].abs_diff(b[c]) as u32).pow(2)).sum()
}

fn rgb565(c: [u8; 4]) -> u16 {
    let bits = |v: u8, max: u32| ((v as u32 * max + 127) / 255) as u16;
    bits(c[0], 31) << 11 | bits(c[1], 63) << 5 | bits(c[2], 31)
}

/// The two colours farthest apart along the main direction of `texels`; black where there are none.
fn end_points<'a>(texels: impl Iterator<Item = &'a [u8; 4]> + Clone) -> ([u8; 4], [u8; 4]) {
    let Some(&first) = texels.clone().next() else { return ([0; 4], [0; 4]) };
    let count = texels.clone().count() as f32;
    let mut mean = [0f32; 3];
    for t in texels.clone() {
        for (m, &v) in mean.iter_mut().zip(t) {
            *m += v as f32 / count;
        }
    }
    let mut spread = [[0f32; 3]; 3];
    for t in texels.clone() {
        let d: [f32; 3] = std::array::from_fn(|c| t[c] as f32 - mean[c]);
        for (row, x) in spread.iter_mut().zip(d) {
            for (cell, y) in row.iter_mut().zip(d) {
                *cell += x * y;
            }
        }
    }
    // Power iteration from the widest channel's row, which is never at right angles to the main direction
    // unless all are.
    let widest = (0..3).max_by(|&a, &b| spread[a][a].total_cmp(&spread[b][b])).unwrap_or(0);
    let mut axis = spread[widest];
    for _ in 0..4 {
        let next: [f32; 3] = std::array::from_fn(|r| (0..3).map(|c| spread[r][c] * axis[c]).sum());
        let size = next.iter().fold(0f32, |m, v| m.max(v.abs()));
        if size <= 0.0 {
            break;
        }
        axis = next.map(|v| v / size);
    }
    let along = |t: &[u8; 4]| (0..3).map(|c| t[c] as f32 * axis[c]).sum::<f32>();
    let (mut low, mut high) = ((along(&first), first), (along(&first), first));
    for t in texels {
        let at = along(t);
        if at < low.0 {
            low = (at, *t);
        }
        if at > high.0 {
            high = (at, *t);
        }
    }
    (low.1, high.1)
}

#[cfg(test)]
mod tests {
    use super::super::decode_blocks;
    use super::*;

    const KINDS: [DdsKind; 3] = [DdsKind::Bc1, DdsKind::Bc2, DdsKind::Bc3];

    fn round_trip(kind: DdsKind, p: &Rgba) -> Vec<u8> {
        decode_blocks(kind, &encode(kind, p), p.width, p.height).unwrap()
    }

    /// A ramp between two colours with alpha along the other way: the error stays small, and the worst texel too.
    #[test]
    fn a_ramp_comes_back_nearly_as_it_was() {
        let (w, h) = (32u32, 32u32);
        for (from, to) in [([200, 30, 90], [20, 220, 140]), ([10, 200, 40], [240, 30, 250])] {
            let pixels: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    let (x, y) = (i % w, i / w);
                    let c: [u8; 3] = std::array::from_fn(|c| ((from[c] * (w - 1 - x) + to[c] * x) / (w - 1)) as u8);
                    [c[0], c[1], c[2], (y * 255 / (h - 1)) as u8]
                })
                .collect();
            for kind in KINDS {
                let mut p = Rgba { width: w, height: h, has_alpha: true, pixels: pixels.clone() };
                if kind == DdsKind::Bc1 {
                    p.pixels.chunks_exact_mut(4).for_each(|t| t[3] = 255);
                }
                let back = round_trip(kind, &p);
                let (mut sum, mut worst) = (0u64, 0);
                for (a, b) in p.pixels.iter().zip(&back) {
                    let d = a.abs_diff(*b);
                    (sum, worst) = (sum + (d as u64).pow(2), worst.max(d));
                }
                let mean = (sum as f64 / back.len() as f64).sqrt();
                assert!(mean < 4.0 && worst <= 12, "{kind:?}: mean {mean:.2}, worst {worst}");
            }
        }
    }

    /// End points come back exactly where the format can hold them; black and white always.
    #[test]
    fn two_colours_come_back_exactly() {
        let pixels: Vec<u8> = (0..16).flat_map(|i| if i % 3 == 0 { [255; 4] } else { [0, 0, 0, 0] }).collect();
        for kind in KINDS {
            assert_eq!(round_trip(kind, &Rgba { width: 4, height: 4, has_alpha: true, pixels: pixels.clone() }), pixels, "{kind:?}");
        }
    }

    #[test]
    fn bc1_keeps_clear_texels_clear_and_no_others() {
        let solid = Rgba { width: 4, height: 4, has_alpha: true, pixels: [90, 90, 90, 255].repeat(16) };
        assert!(round_trip(DdsKind::Bc1, &solid).chunks_exact(4).all(|t| t[3] == 255), "one colour has equal end points");
        let pixels: Vec<u8> = (0..16u8).flat_map(|i| [i * 16, 128, 255 - i * 16, if i.is_multiple_of(4) { 127 } else { 128 }]).collect();
        let back = round_trip(DdsKind::Bc1, &Rgba { width: 4, height: 4, has_alpha: true, pixels });
        for (i, t) in back.chunks_exact(4).enumerate() {
            assert_eq!(t[3], if i.is_multiple_of(4) { 0 } else { 255 }, "texel {i}");
        }
        let nothing = Rgba { width: 4, height: 4, has_alpha: true, pixels: vec![0; 64] };
        assert_eq!(round_trip(DdsKind::Bc1, &nothing), [0; 64]);
    }

    #[test]
    fn a_part_of_a_block_repeats_its_edge() {
        for kind in KINDS {
            let p = Rgba { width: 1, height: 2, has_alpha: true, pixels: vec![255, 0, 0, 255, 0, 0, 255, 255] };
            let blocks = encode(kind, &p);
            let whole = decode_blocks(kind, &blocks, 4, 4).unwrap();
            assert_eq!(whole[..16], [255, 0, 0, 255].repeat(4), "{kind:?}");
            assert_eq!(whole[16..], [0, 0, 255, 255].repeat(12), "{kind:?}");
        }
    }
}
