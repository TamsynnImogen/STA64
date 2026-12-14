//! The build fingerprint trailer of the development replay and snapshot formats.
//!
//! Until the first alpha the replay and snapshot format numbers are frozen
//! ([`crate::replay::DEV_FORMAT`], [`crate::snapshot::DEV_FORMAT`]). A file in one of those
//! formats ends with [`MARKER`] and the [`SIM_FINGERPRINT`] of the build that wrote it (`u64`,
//! little-endian), and a build reads it only when the fingerprint is its own: a file another
//! development build made is refused as such, not decoded with rules it was not made with. The
//! marker tells a cut or extended file (damaged) from one of another build.

use crate::SIM_FINGERPRINT;

/// The four bytes before the fingerprint.
pub const MARKER: [u8; 4] = *b"SIMF";
/// Length of the trailer: [`MARKER`] and the fingerprint.
pub const LEN: usize = MARKER.len() + 8;

/// Why [`strip`] found no trailer of this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailer {
    /// The file does not end with [`MARKER`] and a fingerprint: cut, extended or garbled.
    Missing,
    /// It ends with another build's fingerprint.
    Other(u64),
}

/// Appends this build's trailer.
pub fn append(out: &mut Vec<u8>) {
    out.extend_from_slice(&MARKER);
    out.extend_from_slice(&SIM_FINGERPRINT.to_le_bytes());
}

/// `bytes` without its trailer, when it is this build's. `header` is the length of the fixed
/// header the trailer may not reach into.
pub fn strip(bytes: &[u8], header: usize) -> Result<&[u8], Trailer> {
    let body_end = bytes.len().checked_sub(LEN).filter(|&end| end >= header).ok_or(Trailer::Missing)?;
    let (body, trailer) = bytes.split_at(body_end);
    if trailer[..MARKER.len()] != MARKER {
        return Err(Trailer::Missing);
    }
    let found = u64::from_le_bytes(trailer[MARKER.len()..].try_into().expect("eight bytes"));
    if found == SIM_FINGERPRINT { Ok(body) } else { Err(Trailer::Other(found)) }
}

/// `bytes` (ending with a trailer) with another build's fingerprint, for tests of the refusal.
#[doc(hidden)]
pub fn forge_other_build(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let at = out.len() - 8;
    let other = SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
    out[at..].copy_from_slice(&other.to_le_bytes());
    out
}
