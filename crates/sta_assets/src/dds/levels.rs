//! The level chain of a DDS: the file's own levels, and the ones it lacks.

use super::{Dds, DdsError, DdsKind, decode_blocks, full_chain, kind_of, level_count, level_pixels, packed_len, size};
use crate::{Rgba, pixels};

/// Every level the file holds, decoded, the largest first. They end before one that is missing or cut short.
pub fn decode_levels(data: &[u8]) -> Result<Vec<Rgba>, DdsError> {
    let dds = Dds::read(data).map_err(|e| DdsError::Parse(e.to_string()))?;
    let kind = kind_of(&dds)?;
    let mut levels = vec![level_pixels(&dds, kind, 0)?];
    levels.extend((1..level_count(&dds, size(&dds)?)).map_while(|l| level_pixels(&dds, kind, l).ok()));
    Ok(levels)
}

/// The file's levels, decoded, and box-filtered ones below them down to 1x1.
pub fn complete_levels(data: &[u8]) -> Result<Vec<Rgba>, DdsError> {
    decode_levels(data).map(pixels::complete_mips)
}

/// A block-compressed picture with all its levels one after the other, the largest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedLevels {
    pub kind: DdsKind,
    /// Whole blocks, as graphics cards want them: a side is a multiple of four.
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub data: Vec<u8>,
}

/// A block-compressed file as it is, and below its last level smaller ones down to 1x1: box-filtered from that level
/// and packed in the file's format, because all levels of a texture share one. `None` for an uncompressed file and for
/// a cube or volume.
///
/// The card halves the size in whole blocks, the file its own size. Where the two come to another number of blocks,
/// the file's levels end.
pub fn pack_levels(data: &[u8]) -> Result<Option<PackedLevels>, DdsError> {
    let dds = Dds::read(data).map_err(|e| DdsError::Parse(e.to_string()))?;
    let kind = kind_of(&dds)?;
    if kind == DdsKind::Uncompressed || dds.header.caps2.intersects(ddsfile::Caps2::CUBEMAP | ddsfile::Caps2::VOLUME) {
        return Ok(None);
    }
    let (w, h) = size(&dds)?;
    let (width, height) = (w.next_multiple_of(4), h.next_multiple_of(4));
    let levels = full_chain(width, height);
    let side = |l: u32| ((width >> l).max(1), (height >> l).max(1));
    let (mut held, mut end, mut last) = (0, 0, &[][..]);
    for l in 0..level_count(&dds, (w, h)) {
        let len = packed_len(kind, (w >> l).max(1), (h >> l).max(1));
        let Some(blocks) = dds.data.get(end..end + len).filter(|_| len == packed_len(kind, side(l).0, side(l).1)) else { break };
        (held, end, last) = (l + 1, end + len, blocks);
    }
    if held == 0 {
        return Err(DdsError::Truncated);
    }
    let mut out = Vec::with_capacity((0..levels).map(side).map(|(w, h)| packed_len(kind, w, h)).sum());
    out.extend_from_slice(&dds.data[..end]);
    if held < levels {
        let (w, h) = side(held - 1);
        let mut picture = Rgba { width: w, height: h, has_alpha: true, pixels: decode_blocks(kind, last, w, h)? };
        for _ in held..levels {
            picture = pixels::half(&picture);
            out.extend(super::encode(kind, &picture));
        }
    }
    Ok(Some(PackedLevels { kind, width, height, levels, data: out }))
}

#[cfg(test)]
mod tests {
    use super::super::{decode, decode_level, encode};
    use super::*;

    /// A file of `kind` with `levels` in its header, over `data`. Uncompressed: 32 bits, blue first.
    fn file(kind: DdsKind, (w, h): (u32, u32), levels: u32, data: &[u8]) -> Vec<u8> {
        let code = match kind {
            DdsKind::Bc1 => *b"DXT1",
            DdsKind::Bc2 => *b"DXT3",
            DdsKind::Bc3 => *b"DXT5",
            DdsKind::Uncompressed => [0; 4],
        };
        let mut words = vec![124, 0x2_1007, h, w, 0, 0, levels];
        words.extend([0; 11]);
        words.extend(match kind {
            DdsKind::Uncompressed => [32, 0x41, 0, 32, 0xff_0000, 0xff00, 0xff, 0xff00_0000],
            _ => [32, 4, u32::from_le_bytes(code), 0, 0, 0, 0, 0],
        });
        words.extend([0x40_1008, 0, 0, 0, 0]);
        let mut out = b"DDS ".to_vec();
        out.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
        out.extend(data);
        out
    }

    fn flat(w: u32, h: u32, px: [u8; 4]) -> Rgba {
        Rgba { width: w, height: h, has_alpha: true, pixels: px.repeat((w * h) as usize) }
    }

    /// The levels of a packed chain, decoded.
    fn unpack(p: &PackedLevels) -> Vec<Rgba> {
        let mut at = 0;
        let levels = (0..p.levels)
            .map(|l| {
                let (w, h) = ((p.width >> l).max(1), (p.height >> l).max(1));
                let pixels = decode_blocks(p.kind, &p.data[at..], w, h).unwrap();
                at += packed_len(p.kind, w, h);
                Rgba { width: w, height: h, has_alpha: true, pixels }
            })
            .collect();
        assert_eq!(at, p.data.len(), "nothing behind the last level");
        levels
    }

    const PACKED: [DdsKind; 3] = [DdsKind::Bc1, DdsKind::Bc2, DdsKind::Bc3];

    /// A checker of single black and white texels: the one level flickers at a distance, every level below is grey.
    #[test]
    fn a_compressed_file_of_one_level_gets_the_smaller_ones() {
        let checker = Rgba { width: 16, height: 16, has_alpha: true, pixels: (0..256u32).flat_map(|i| if (i + i / 16).is_multiple_of(2) { [255; 4] } else { [0, 0, 0, 255] }).collect() };
        for kind in PACKED {
            let blocks = encode(kind, &checker);
            for levels in [0, 1] {
                let packed = pack_levels(&file(kind, (16, 16), levels, &blocks)).unwrap().unwrap();
                assert_eq!((packed.kind, packed.width, packed.height, packed.levels), (kind, 16, 16, 5));
                assert_eq!(packed.data[..blocks.len()], blocks, "{kind:?}: the file's own blocks");
                for level in &unpack(&packed)[1..] {
                    assert!(level.pixels.chunks_exact(4).all(|p| p[..3].iter().all(|c| c.abs_diff(128) <= 4) && p[3] == 255), "{kind:?} {}: {:?}", level.width, &level.pixels[..4]);
                }
            }
        }
    }

    /// The file's levels stay byte for byte, all of them or the first ones; what follows comes from the last one held.
    #[test]
    fn levels_in_a_compressed_file_are_kept() {
        for kind in PACKED {
            let colours = [[248, 0, 0, 255], [0, 252, 0, 255], [0, 0, 248, 255], [248, 252, 0, 255]];
            let own: Vec<Vec<u8>> = colours.iter().enumerate().map(|(l, px)| encode(kind, &flat(8 >> l, 8 >> l, *px))).collect();
            let all = own.concat();
            let packed = pack_levels(&file(kind, (8, 8), 4, &all)).unwrap().unwrap();
            assert_eq!((packed.levels, &packed.data), (4, &all), "{kind:?}");
            let two = own[..2].concat();
            // Two levels in the header, and four of which the file ends within the third.
            for (levels, data) in [(2, two.clone()), (4, [&two[..], &own[2][..4]].concat())] {
                let packed = pack_levels(&file(kind, (8, 8), levels, &data)).unwrap().unwrap();
                assert_eq!((packed.levels, &packed.data[..two.len()]), (4, &two[..]));
                let pixels = unpack(&packed);
                assert!(pixels[2].pixels[..3] == pixels[1].pixels[..3] && pixels[3].pixels[1] > 240, "made from the second level");
            }
        }
    }

    #[test]
    fn sides_that_are_no_multiple_of_four_fill_whole_blocks() {
        for kind in PACKED {
            for (size, whole, levels) in [((1, 1), (4, 4), 3), ((2, 8), (4, 8), 4), ((12, 20), (12, 20), 5), ((17, 5), (20, 8), 5)] {
                let data = encode(kind, &flat(size.0, size.1, [99, 130, 66, 255]));
                let packed = pack_levels(&file(kind, size, 1, &data)).unwrap().unwrap();
                assert_eq!((packed.width, packed.height, packed.levels), (whole.0, whole.1, levels), "{size:?}");
                assert_eq!(packed.data[..data.len()], data);
                for level in unpack(&packed) {
                    assert!(level.pixels.chunks_exact(4).all(|p| p.iter().zip([99, 130, 66, 255]).all(|(a, b)| a.abs_diff(b) <= 8)), "{kind:?} {size:?}");
                }
            }
        }
    }

    /// 17 texels halve to 8, two blocks; the card's 20 halve to 10, three. The file's second level has no place.
    #[test]
    fn a_level_of_another_number_of_blocks_is_made_anew() {
        let top = encode(DdsKind::Bc1, &flat(17, 4, [248, 0, 0, 255]));
        let data = [&top[..], &encode(DdsKind::Bc1, &flat(8, 2, [0, 0, 248, 255]))[..]].concat();
        let packed = pack_levels(&file(DdsKind::Bc1, (17, 4), 2, &data)).unwrap().unwrap();
        assert!(unpack(&packed).iter().all(|l| l.pixels[0] > 240 && l.pixels[2] == 0));
    }

    /// A clear texel stays clear in the levels of a BC1 file, a picture without one stays whole.
    #[test]
    fn clear_texels_stay_clear_below() {
        let mut half_clear = flat(8, 8, [200, 100, 40, 255]);
        half_clear.pixels.chunks_exact_mut(4).enumerate().filter(|(i, _)| i % 8 < 4).for_each(|(_, p)| p.copy_from_slice(&[0; 4]));
        let packed = pack_levels(&file(DdsKind::Bc1, (8, 8), 1, &encode(DdsKind::Bc1, &half_clear))).unwrap().unwrap();
        for level in &unpack(&packed)[..3] {
            for (i, p) in level.pixels.chunks_exact(4).enumerate() {
                let clear = i as u32 % level.width < level.width / 2;
                assert_eq!(p[3], if clear { 0 } else { 255 }, "{} wide", level.width);
                assert_eq!(p[0] > 180, !clear);
            }
        }
    }

    #[test]
    fn levels_in_an_uncompressed_file_are_read_and_the_rest_made() {
        // Blue first in the file.
        let data = [[30u8, 20, 10, 255].repeat(16), [60, 50, 40, 128].repeat(4)].concat();
        let two = file(DdsKind::Uncompressed, (4, 4), 2, &data);
        assert_eq!(decode_levels(&two).unwrap(), [flat(4, 4, [10, 20, 30, 255]), flat(2, 2, [40, 50, 60, 128])]);
        assert_eq!(complete_levels(&two).unwrap()[2], flat(1, 1, [40, 50, 60, 128]));
        assert_eq!(decode(&two).unwrap(), flat(4, 4, [10, 20, 30, 255]));
        assert_eq!(decode_level(&two, 1).unwrap(), flat(2, 2, [40, 50, 60, 128]));
        assert_eq!(decode_level(&two, 2), Err(DdsError::Truncated));
        // The header promises more than the file holds.
        assert_eq!(decode_levels(&file(DdsKind::Uncompressed, (4, 4), 3, &data[..70])).unwrap().len(), 1);
        assert_eq!(pack_levels(&two), Ok(None));
    }

    /// 24 bits, 3 wide: rows of nine bytes padded to twelve, and the next level's three padded to four.
    #[test]
    fn padded_rows_are_padded_in_every_level() {
        let mut dds = file(DdsKind::Uncompressed, (3, 2), 2, &[]);
        let mut put = |at: usize, v: u32| dds[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(8, 0x2_100f); // the pitch counts
        put(20, 12);
        put(80, 0x40);
        put(88, 24);
        // Red first: an order the file library has no name, and so no pitch of its own, for.
        put(92, 0xff);
        put(100, 0xff_0000);
        put(104, 0);
        for _ in 0..2 {
            dds.extend([1, 2, 3].repeat(3));
            dds.extend([9; 3]);
        }
        dds.extend([4, 5, 6, 9]);
        let levels = decode_levels(&dds).unwrap();
        assert_eq!(levels[0].pixels, [1, 2, 3, 255].repeat(6));
        assert_eq!(levels[1].pixels, [4, 5, 6, 255]);
    }

    #[test]
    fn a_header_without_its_pixels_is_refused() {
        for kind in PACKED {
            for size in [(4, 4), (1 << 20, 1 << 20), (u32::MAX, u32::MAX), (0, 4)] {
                assert_eq!(pack_levels(&file(kind, size, 1, &[0; 4])), Err(DdsError::Truncated), "{size:?}");
                assert_eq!(decode(&file(kind, size, 1, &[0; 4])), Err(DdsError::Truncated), "{size:?}");
            }
        }
    }
}
