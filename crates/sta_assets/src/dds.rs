//! CPU DDS decoding to RGBA8: DXT1/2/3/4/5 and uncompressed bitmask formats.
//!
//! Fleet Operations ships DXT1, DXT3, DXT5 and uncompressed (24/32-bit) DDS.
//! The GPU takes block-compressed files directly where it can. This decoder
//! covers uncompressed files, height maps (read on the CPU to build normal
//! maps), and GPUs without BC support. Smaller levels a compressed file lacks are
//! made here and packed again as blocks of its own format ([`pack_levels`]).

use crate::Rgba;
use ddsfile::{Dds, FourCC};

mod encode;
mod levels;
pub use encode::encode;
pub use levels::{PackedLevels, complete_levels, decode_levels, pack_levels};

#[derive(Debug, PartialEq, Eq)]
pub enum DdsError {
    Parse(String),
    Unsupported(String),
    Truncated,
}

impl std::fmt::Display for DdsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(s) => write!(f, "parse error: {s}"),
            Self::Unsupported(s) => write!(f, "unsupported format: {s}"),
            Self::Truncated => write!(f, "truncated"),
        }
    }
}

/// Kind of pixel data in a DDS file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdsKind {
    Bc1,
    Bc2,
    Bc3,
    Uncompressed,
}

pub fn kind(data: &[u8]) -> Result<DdsKind, DdsError> {
    let dds = Dds::read(data).map_err(|e| DdsError::Parse(e.to_string()))?;
    kind_of(&dds)
}

fn kind_of(dds: &Dds) -> Result<DdsKind, DdsError> {
    match dds.header.spf.fourcc.as_ref().map(|f| f.0) {
        None | Some(FourCC::NONE) => Ok(DdsKind::Uncompressed),
        Some(FourCC::DXT1) => Ok(DdsKind::Bc1),
        Some(FourCC::DXT2 | FourCC::DXT3) => Ok(DdsKind::Bc2),
        Some(FourCC::DXT4 | FourCC::DXT5) => Ok(DdsKind::Bc3),
        Some(other) => Err(DdsError::Unsupported(format!("fourcc {:?}", other.to_le_bytes().map(char::from)))),
    }
}

/// The header names an alpha channel beside the colour of an uncompressed picture: the colour flag, the alpha flag
/// and an alpha mask that is not empty, at 16 or 32 bits alike. A block-compressed file answers no, whatever its
/// blocks hold, and so does a picture of alpha alone.
pub fn uncompressed_alpha(data: &[u8]) -> bool {
    let Ok(dds) = Dds::read(data) else { return false };
    let pf = &dds.header.spf;
    kind_of(&dds) == Ok(DdsKind::Uncompressed)
        && pf.flags.contains(ddsfile::PixelFormatFlags::RGB | ddsfile::PixelFormatFlags::ALPHA_PIXELS)
        && pf.a_bit_mask.unwrap_or(0) != 0
}

/// Decode the top mip level.
pub fn decode(data: &[u8]) -> Result<Rgba, DdsError> {
    decode_level(data, 0)
}

/// Decode level `level` of the file's own chain; 0 is the largest. A level the file does not hold, or holds only in
/// part, is [`DdsError::Truncated`].
pub fn decode_level(data: &[u8], level: u32) -> Result<Rgba, DdsError> {
    let dds = Dds::read(data).map_err(|e| DdsError::Parse(e.to_string()))?;
    level_pixels(&dds, kind_of(&dds)?, level)
}

/// Width and height of the picture. A side no file can fill is refused before anything is counted with it.
fn size(dds: &Dds) -> Result<(u32, u32), DdsError> {
    const MAX_SIDE: u32 = 1 << 20;
    match (dds.get_width(), dds.get_height()) {
        (w @ 1..=MAX_SIDE, h @ 1..=MAX_SIDE) => Ok((w, h)),
        _ => Err(DdsError::Truncated),
    }
}

/// Levels from `width` x `height` down to 1x1.
fn full_chain(width: u32, height: u32) -> u32 {
    width.max(height).max(1).ilog2() + 1
}

/// The levels the file says it holds, no more than its size allows. Cube and volume files order theirs in another
/// way: only their first picture counts.
fn level_count(dds: &Dds, (w, h): (u32, u32)) -> u32 {
    if dds.header.caps2.intersects(ddsfile::Caps2::CUBEMAP | ddsfile::Caps2::VOLUME) {
        return 1;
    }
    dds.get_num_mipmap_levels().clamp(1, full_chain(w, h))
}

/// Bytes of a block-compressed level.
fn packed_len(kind: DdsKind, w: u32, h: u32) -> usize {
    let block = if kind == DdsKind::Bc1 { 8 } else { 16 };
    w.div_ceil(4) as usize * h.div_ceil(4) as usize * block
}

fn level_pixels(dds: &Dds, kind: DdsKind, level: u32) -> Result<Rgba, DdsError> {
    let (w, h) = size(dds)?;
    if level >= level_count(dds, (w, h)) {
        return Err(DdsError::Truncated);
    }
    let side = |l: u32| ((w >> l).max(1), (h >> l).max(1));
    let (lw, lh) = side(level);
    // The top level starts right after the header(s), the later ones follow without a gap.
    // (`get_data` refuses some uncompressed layouts.)
    let from = |at: usize| dds.data.get(at..).ok_or(DdsError::Truncated);
    let pixels = match kind {
        DdsKind::Bc1 | DdsKind::Bc2 | DdsKind::Bc3 => {
            let at = (0..level).map(side).map(|(w, h)| packed_len(kind, w, h)).sum();
            decode_blocks(kind, from(at)?, lw, lh)?
        }
        DdsKind::Uncompressed => {
            let at = (0..level).map(|l| Ok(row_pitch(dds, l)? * side(l).1 as usize)).sum::<Result<usize, DdsError>>()?;
            decode_masked(dds, from(at)?, lw, lh, row_pitch(dds, level)?)?
        }
    };
    let has_alpha = kind != DdsKind::Bc1 || pixels.chunks_exact(4).any(|p| p[3] != 255);
    Ok(Rgba { width: lw, height: lh, has_alpha, pixels })
}

/// Bytes from one row to the next in level `level` of an uncompressed file. The header names the pitch of the largest
/// level only, trusted when it is sane: where that pads rows to four bytes, the smaller levels are padded alike;
/// behind any other padding they cannot be found.
fn row_pitch(dds: &Dds, level: u32) -> Result<usize, DdsError> {
    let bits = dds.header.spf.rgb_bit_count.ok_or_else(|| DdsError::Unsupported("no bit count".into()))?;
    let row = |l: u32| (dds.get_width() >> l).max(1) as usize * (bits / 8) as usize;
    let top = dds.get_pitch().map(|p| p as usize).filter(|&p| p >= row(0)).unwrap_or(row(0));
    match level {
        0 => Ok(top),
        _ if top == row(0) => Ok(row(level)),
        _ if top == row(0).next_multiple_of(4) => Ok(row(level).next_multiple_of(4)),
        _ => Err(DdsError::Truncated),
    }
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 31) as u32;
    let g = ((c >> 5) & 63) as u32;
    let b = (c & 31) as u32;
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

/// Colour endpoints and the 2-bit selectors of one BC1-style colour block.
fn colour_block(b: &[u8], force_four: bool) -> [[u8; 4]; 16] {
    let pal = colour_palette(u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]), force_four);
    let sel = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| pal[((sel >> (2 * i)) & 3) as usize])
}

/// The four colours the selectors of a colour block choose from. `force_four`: a BC2 or BC3 block, which has no
/// clear texel whatever the order of its end points.
fn colour_palette(c0: u16, c1: u16, force_four: bool) -> [[u8; 4]; 4] {
    let (p0, p1) = (rgb565(c0), rgb565(c1));
    let mix = |a: u8, b: u8, wa: u32, wb: u32| ((a as u32 * wa + b as u32 * wb) / (wa + wb)) as u8;
    let mut pal = [[0u8; 4]; 4];
    pal[0] = [p0[0], p0[1], p0[2], 255];
    pal[1] = [p1[0], p1[1], p1[2], 255];
    if c0 > c1 || force_four {
        pal[2] = [mix(p0[0], p1[0], 2, 1), mix(p0[1], p1[1], 2, 1), mix(p0[2], p1[2], 2, 1), 255];
        pal[3] = [mix(p0[0], p1[0], 1, 2), mix(p0[1], p1[1], 1, 2), mix(p0[2], p1[2], 1, 2), 255];
    } else {
        pal[2] = [mix(p0[0], p1[0], 1, 1), mix(p0[1], p1[1], 1, 1), mix(p0[2], p1[2], 1, 1), 255];
        pal[3] = [0, 0, 0, 0];
    }
    pal
}

/// The eight alphas the selectors of a BC3 block choose from.
fn alpha_palette(a0: u8, a1: u8) -> [u8; 8] {
    let (e0, e1) = (a0 as u32, a1 as u32);
    let mut pal = [a0, a1, 0, 0, 0, 0, 0, 255];
    if a0 > a1 {
        for i in 1..7 {
            pal[i + 1] = (((7 - i as u32) * e0 + i as u32 * e1) / 7) as u8;
        }
    } else {
        for i in 1..5 {
            pal[i + 1] = (((5 - i as u32) * e0 + i as u32 * e1) / 5) as u8;
        }
    }
    pal
}

/// The texels of a level of blocks. `w` and `h` need not be whole blocks: what lies over the edge is left out.
pub fn decode_blocks(kind: DdsKind, src: &[u8], w: u32, h: u32) -> Result<Vec<u8>, DdsError> {
    let (bw, bh) = (w.div_ceil(4) as usize, h.div_ceil(4) as usize);
    let block = if kind == DdsKind::Bc1 { 8 } else { 16 };
    if src.len() < packed_len(kind, w, h) {
        return Err(DdsError::Truncated);
    }
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for by in 0..bh {
        for bx in 0..bw {
            let b = &src[(by * bw + bx) * block..][..block];
            let mut texels = match kind {
                DdsKind::Bc1 => colour_block(b, false),
                _ => colour_block(&b[8..], true),
            };
            match kind {
                DdsKind::Bc2 => {
                    for (i, t) in texels.iter_mut().enumerate() {
                        let nib = (b[i / 2] >> ((i % 2) * 4)) & 0xF;
                        t[3] = nib * 17;
                    }
                }
                DdsKind::Bc3 => {
                    let pal = alpha_palette(b[0], b[1]);
                    let bits = u64::from_le_bytes([b[2], b[3], b[4], b[5], b[6], b[7], 0, 0]);
                    for (i, t) in texels.iter_mut().enumerate() {
                        t[3] = pal[((bits >> (3 * i)) & 7) as usize];
                    }
                }
                _ => {}
            }
            for (i, t) in texels.iter().enumerate() {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < w as usize && y < h as usize {
                    out[(y * w as usize + x) * 4..][..4].copy_from_slice(t);
                }
            }
        }
    }
    Ok(out)
}

fn decode_masked(dds: &Dds, src: &[u8], w: u32, h: u32, pitch: usize) -> Result<Vec<u8>, DdsError> {
    let pf = &dds.header.spf;
    let bits = pf.rgb_bit_count.ok_or_else(|| DdsError::Unsupported("no bit count".into()))?;
    if !matches!(bits, 8 | 16 | 24 | 32) {
        return Err(DdsError::Unsupported(format!("{bits} bits per pixel")));
    }
    let bpp = (bits / 8) as usize;
    let luminance = pf.flags.contains(ddsfile::PixelFormatFlags::LUMINANCE);
    let g = pf.g_bit_mask.unwrap_or(0);
    let b = pf.b_bit_mask.unwrap_or(0);
    let a = if pf.flags.intersects(ddsfile::PixelFormatFlags::ALPHA_PIXELS | ddsfile::PixelFormatFlags::ALPHA) {
        pf.a_bit_mask.unwrap_or(0)
    } else {
        0
    };
    // `ddsfile` hands out no mask for a greyscale file: the grey is every bit that is not alpha.
    let r = if luminance { (u32::MAX >> (32 - bits)) & !a } else { pf.r_bit_mask.unwrap_or(0) };
    let channel = |v: u32, mask: u32| -> Option<u8> {
        if mask == 0 {
            return None;
        }
        let shift = mask.trailing_zeros();
        let max = mask >> shift;
        Some((((v & mask) >> shift) * 255 / max) as u8)
    };
    let row = (w as usize) * bpp;
    if src.len() < pitch * (h as usize - 1) + row {
        return Err(DdsError::Truncated);
    }
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let s = &src[y * pitch + x * bpp..][..bpp];
            let mut v = 0u32;
            for (i, byte) in s.iter().enumerate() {
                v |= (*byte as u32) << (8 * i);
            }
            let px = if luminance {
                let l = channel(v, r).unwrap_or(0);
                [l, l, l, channel(v, a).unwrap_or(255)]
            } else {
                [
                    channel(v, r).unwrap_or(0),
                    channel(v, g).unwrap_or(0),
                    channel(v, b).unwrap_or(0),
                    channel(v, a).unwrap_or(255),
                ]
            };
            out[(y * w as usize + x) * 4..][..4].copy_from_slice(&px);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x1 greyscale file, 8 bits and 16 bits with alpha: the grey fills the three colours.
    #[test]
    fn greyscale_files_keep_their_grey() {
        for (flags, bits, alpha, pixels, want) in [
            (0x2_0000u32, 8u32, 0u32, vec![128u8, 40], [128, 128, 128, 255, 40, 40, 40, 255]),
            (0x2_0001, 16, 0xff00, vec![128, 7, 40, 255], [128, 128, 128, 7, 40, 40, 40, 255]),
        ] {
            let mut words = vec![124, 0x100f, 1, 2, bits / 4, 0, 0];
            words.extend([0; 11]);
            words.extend([32, flags, 0, bits, 0xff, 0, 0, alpha, 0x1000, 0, 0, 0, 0]);
            let mut file = b"DDS ".to_vec();
            file.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
            file.extend(pixels);
            assert_eq!(decode(&file).unwrap().pixels, want);
        }
    }

    #[test]
    fn bc1_block_endpoints_and_transparency() {
        // c0 = pure red (0xF800) > c1 = pure blue (0x001F): four-colour mode.
        let b = [0x00, 0xF8, 0x1F, 0x00, 0b10_11_01_00, 0, 0, 0];
        let t = colour_block(&b, false);
        assert_eq!(t[0], [255, 0, 0, 255]);
        assert_eq!(t[1], [0, 0, 255, 255]);
        // c0 <= c1: three colours + transparent black at index 3.
        let b = [0x1F, 0x00, 0x00, 0xF8, 0b11, 0, 0, 0];
        assert_eq!(colour_block(&b, false)[0], [0, 0, 0, 0]);
    }
}
