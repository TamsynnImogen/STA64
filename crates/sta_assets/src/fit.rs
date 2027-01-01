//! Pictures larger than the graphics card takes: the largest levels are dropped, and a picture of one level is halved.

use crate::dds::{self, DdsKind};
use crate::{Rgba, pixels};

/// How a picture's bytes hold its texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Texels {
    /// Four channels of eight bits, in any order.
    Rgba8,
    /// BC1, BC2 or BC3.
    Packed(DdsKind),
    /// Blocks of this width, height and number of bytes. They are not decoded, so a picture of one level stays as
    /// large as it is.
    Other { width: u32, height: u32, bytes: u32 },
}

impl Texels {
    /// Width, height and bytes of a block.
    fn block(self) -> (u32, u32, usize) {
        match self {
            Self::Rgba8 | Self::Packed(DdsKind::Uncompressed) => (1, 1, 4),
            Self::Packed(DdsKind::Bc1) => (4, 4, 8),
            Self::Packed(DdsKind::Bc2 | DdsKind::Bc3) => (4, 4, 16),
            Self::Other { width, height, bytes } => (width.max(1), height.max(1), bytes as usize),
        }
    }
}

/// A picture as it goes to the card: per layer, every level from the largest on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub texels: Texels,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub levels: u32,
    pub data: Vec<u8>,
}

/// The picture has no level that fits and its format cannot be halved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

/// `picture` with no side over `limit`; `None` when it is so already.
pub fn fit(picture: &Picture, limit: u32) -> Result<Option<Picture>, TooLarge> {
    let p = picture;
    if p.width.max(p.height) <= limit {
        return Ok(None);
    }
    let (bw, bh, bytes) = p.texels.block();
    let blocks = |w: u32, h: u32| w.max(1).div_ceil(bw) as usize * h.max(1).div_ceil(bh) as usize;
    let len = |level: u32| blocks(p.width >> level, p.height >> level) * bytes;
    let whole = |level: u32| ((p.width >> level).max(1).next_multiple_of(bw), (p.height >> level).max(1).next_multiple_of(bh));
    let layer_len: usize = (0..p.levels).map(len).sum();
    if p.levels == 0 || layer_len == 0 || p.data.len() < layer_len * p.layers as usize {
        return Err(TooLarge);
    }
    let layers = || p.data.chunks_exact(layer_len).take(p.layers as usize);
    let fits = |(w, h): (u32, u32)| w.max(h) <= limit;
    if let Some(first) = (1..p.levels).find(|&l| fits(whole(l))) {
        let (width, height) = whole(first);
        // A level that is no whole number of blocks is rounded up, and the card halves from there: the levels end
        // where that comes to another number of blocks than the picture holds.
        let levels = (first..p.levels).take_while(|&l| len(l) == blocks(width >> (l - first), height >> (l - first)) * bytes).count() as u32;
        let (from, to) = ((0..first).map(len).sum::<usize>(), (0..first + levels).map(len).sum::<usize>());
        let data = layers().flat_map(|layer| &layer[from..to]).copied().collect();
        return Ok(Some(Picture { texels: p.texels, width, height, layers: p.layers, levels, data }));
    }
    let last = p.levels - 1;
    let (w, h) = ((p.width >> last).max(1), (p.height >> last).max(1));
    let mut size = (w, h);
    let mut data = Vec::new();
    for layer in layers() {
        let stored = &layer[layer_len - len(last)..];
        let pixels = match p.texels {
            Texels::Rgba8 => stored.to_vec(),
            Texels::Packed(kind) => dds::decode_blocks(kind, stored, w, h).map_err(|_| TooLarge)?,
            Texels::Other { .. } => return Err(TooLarge),
        };
        let mut level = Rgba { width: w, height: h, has_alpha: true, pixels };
        while !fits((level.width.next_multiple_of(bw), level.height.next_multiple_of(bh))) {
            if (level.width, level.height) == (1, 1) {
                return Err(TooLarge);
            }
            level = pixels::half(&level);
        }
        size = (level.width, level.height);
        match p.texels {
            Texels::Packed(kind) => data.extend(dds::encode(kind, &level)),
            _ => data.extend(level.pixels),
        }
    }
    Ok(Some(Picture { texels: p.texels, width: size.0.next_multiple_of(bw), height: size.1.next_multiple_of(bh), layers: p.layers, levels: 1, data }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each level of each layer one value: ten times the layer plus the level.
    fn graded(texels: Texels, (width, height): (u32, u32), layers: u32, levels: u32) -> Picture {
        let (bw, bh, bytes) = texels.block();
        let data = (0..layers)
            .flat_map(|layer| (0..levels).flat_map(move |l| {
                let blocks = (width >> l).max(1).div_ceil(bw) * (height >> l).max(1).div_ceil(bh);
                vec![(layer * 10 + l) as u8; blocks as usize * bytes]
            }))
            .collect();
        Picture { texels, width, height, layers, levels, data }
    }

    #[test]
    fn a_picture_within_the_limit_is_left_alone() {
        assert_eq!(fit(&graded(Texels::Rgba8, (16, 8), 1, 5), 16), Ok(None));
    }

    #[test]
    fn the_largest_levels_are_dropped_in_every_layer() {
        let got = fit(&graded(Texels::Rgba8, (32, 8), 2, 6), 10).unwrap().unwrap();
        assert_eq!((got.width, got.height, got.layers, got.levels), (8, 2, 2, 4));
        let want: Vec<u8> = [(2, 16), (3, 4), (4, 2), (5, 1)].iter().flat_map(|&(v, n)| vec![v; n * 4]).collect();
        assert_eq!(got.data[..want.len()], want);
        assert_eq!(got.data[want.len()..], want.iter().map(|v| v + 10).collect::<Vec<_>>());
        let bc = fit(&graded(Texels::Packed(DdsKind::Bc1), (64, 64), 1, 7), 16).unwrap().unwrap();
        assert_eq!((bc.width, bc.levels, bc.data.len(), bc.data[0]), (16, 5, 8 * (16 + 4 + 1 + 1 + 1), 2));
        let other = Texels::Other { width: 4, height: 4, bytes: 16 };
        assert_eq!(fit(&graded(other, (64, 64), 1, 7), 16).unwrap().unwrap().levels, 5);
    }

    /// 72 halves to 36, 18 and 9. The first that fits is rounded up to three blocks, as many as it holds.
    #[test]
    fn a_dropped_level_leaves_whole_blocks() {
        let got = fit(&graded(Texels::Packed(DdsKind::Bc3), (72, 72), 1, 7), 16).unwrap().unwrap();
        assert_eq!((got.width, got.height), (12, 12));
        assert_eq!(got.data.len(), (0..got.levels).map(|l| (12u32 >> l).max(1).div_ceil(4).pow(2) as usize * 16).sum::<usize>());
        assert_eq!(got.data[0], 3);
    }

    #[test]
    fn a_picture_of_one_level_is_halved_until_it_fits() {
        let checker: Vec<u8> = (0..64u32).flat_map(|i| if (i + i / 16).is_multiple_of(2) { [200, 100, 0, 255] } else { [0, 100, 200, 255] }).collect();
        let p = Picture { texels: Texels::Rgba8, width: 16, height: 4, layers: 1, levels: 1, data: checker.clone() };
        let got = fit(&p, 5).unwrap().unwrap();
        assert_eq!(got, Picture { width: 4, height: 1, data: [100, 100, 100, 255].repeat(4), ..p.clone() });
        let flat = Rgba { width: 16, height: 16, has_alpha: true, pixels: [0, 255, 0, 255].repeat(256) };
        for kind in [DdsKind::Bc1, DdsKind::Bc2, DdsKind::Bc3] {
            let data = dds::encode(kind, &flat);
            let p = Picture { texels: Texels::Packed(kind), width: 16, height: 16, layers: 1, levels: 1, data: data.clone() };
            let got = fit(&p, 8).unwrap().unwrap();
            assert_eq!((got.width, got.height, got.levels, &got.data[..]), (8, 8, 1, &data[..data.len() / 4]), "{kind:?}");
        }
        assert_eq!(fit(&graded(Texels::Other { width: 4, height: 4, bytes: 16 }, (16, 16), 1, 1), 8), Err(TooLarge));
        assert_eq!(fit(&graded(Texels::Packed(DdsKind::Bc1), (16, 16), 1, 1), 3), Err(TooLarge), "no block fits");
    }

    #[test]
    fn a_picture_short_of_data_is_not_cut() {
        let mut p = graded(Texels::Rgba8, (16, 16), 1, 5);
        p.data.truncate(20);
        assert_eq!(fit(&p, 8), Err(TooLarge));
    }
}
