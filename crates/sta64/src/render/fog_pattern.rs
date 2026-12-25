//! The install's own pictures for ground out of sight and ground never seen, for the 3D view and the radar.

use sta_vfs::Vfs;

/// Stock's own colours when the mounted data has no `Gfog`/`Gshroud`: Fleet Ops'.
pub const DEFAULT_FOG: [u8; 3] = [8, 8, 8];
pub const DEFAULT_SHROUD: [u8; 3] = [30, 36, 50];

/// A layer's pattern texture (`Gfog`, `Gshroud`) from the mounted data, decoded; shared by
/// the radar's colours and the 3D view's textured layers.
pub fn read_pattern(vfs: &Vfs, name: &str) -> Option<sta_assets::Rgba> {
    let (path, fmt) = sta_assets::find_texture(vfs, name)?;
    sta_assets::decode_rgba(vfs, &path, fmt).ok()
}

/// The mean RGB of an RGBA8 buffer, ignoring fully transparent texels.
pub fn mean_colour(rgba: &[u8]) -> Option<[u8; 3]> {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 0) {
        for (s, c) in sum.iter_mut().zip(p) {
            *s += u64::from(*c);
        }
        n += 1;
    }
    (n > 0).then(|| [0, 1, 2].map(|i| (sum[i] / n) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_ignores_transparent_texels() {
        let px = [10, 20, 30, 255, 30, 40, 50, 255, 200, 200, 200, 0];
        assert_eq!(mean_colour(&px), Some([20, 30, 40]));
        assert_eq!(mean_colour(&[1, 2, 3, 0]), None);
    }
}
