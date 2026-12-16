//! The team colour table, `teamcolor.odf`, as content: what a mission seat's team colour is before a script
//! writes one (`player.color`), so every peer answers the same and the file is in the content digest.
//!
//! The engine reads the file through a fixed name table per profile ([`palette_names`]): entry `i` of its colour
//! table is the value of name `i`, whatever the file's order; a map's team record stores an entry number into
//! that table (`sta_bzn::TeamStart::colour`). Read from the executable, static. STA64's own profile keeps the
//! file's entries in file order. Without a file the stock palette ([`STOCK_TEAMCOLOR`]) is used in its own
//! order, as the client's palette does, and the digest is unchanged. A name the file does not set has no
//! colour here (the client draws the engine's null colour for it).
//!
//! The client keeps its own copy for drawing (`sta64`'s `TeamColours`); both read the same file the same way.

use sta_core::Fixed;

use crate::digest::DigestEntry;
use crate::{Profile, Warning};

/// A file longer than this is not read (STA64's rule, bounds memory).
const MAX_FILE_BYTES: usize = 1 << 20;

/// Where the engine finds `teamcolor.odf` (the exe names the bare file; the stock
/// A2 install and its mods carry it in `odf/other/`). Searched in this order, the
/// topmost mod layer first within each path.
pub const TEAMCOLOR_PATHS: [&str; 3] = ["odf/other/teamcolor.odf", "odf/system/teamcolor.odf", "odf/teamcolor.odf"];

/// The stock Armada II `odf/other/teamcolor.odf` palette, used when the install and
/// its mods carry none (Fleet Operations Roots, A1's archive format aside). Values are
/// the engine's team table as shipped: neutral, players 1-8 by file order, then the
/// race base colours. Federation's is a pale grey (0.9), the neutral `empty` 0.5.
pub const STOCK_TEAMCOLOR: &str = "empty = 0.5 0.5 0.5
white = 0.9 0.9 0.9
red = 1.0 0.0 0.0
blue = 0.0 0.4 1.0
green = 0.0 1.0 0.0
yellow = 0.9 0.9 0.0
purple = 0.686 0.0 1.0
cyan = 0.0 1.0 0.784
brown = 0.6 0.4 0.0
orange = 1.0 0.588 0.0
pink = 1.0 0.5 0.5
magenta = 1.0 0.0 1.0
gray = 0.5 0.5 0.5
black = 0.0 0.0 0.0
ferengi = 1.0 0.588 0.0
dominion = 0.8 0.2 1.0
klingon = 1.0 0.2 0.2
romulan = 0.4 1.0 0.4
borg = 0.0 0.6 0.4
federation = 0.9 0.9 0.9
cardassian = 0.9 0.6 0.0
breen = 0.0 0.7 0.0
sona = 0.8 0.8 0.8
alien = 0.8 0.8 0.8
";

/// The names the Armada II engine reads `teamcolor.odf` through: entry i of the colour table is the value of
/// name i, whatever the file's order (read from the executable, static). Stock Armada II only.
pub const ARMADA_TWO_PALETTE_NAMES: [&str; 28] = [
    "empty", "white", "red", "blue", "green", "yellow", "purple", "cyan", "brown", "orange", "pink", "magenta", "gray", "black", "ferengi", "dominion",
    "klingon", "romulan", "borg", "federation", "cardassian", "breen", "sona", "alien", "brickred", "burntsienna", "ceruleanblue", "species8472",
];

/// The table every Fleet Operations hook puts in place of [`ARMADA_TWO_PALETTE_NAMES`] (the same in the 3.x,
/// 4 and Roots hooks; read from the hooks, static). The hook's read and lookup loops stop one name short, so the
/// last name is never read or found and its entry stays the null colour: [`FLEET_OPS_PALETTE_READ`].
pub const FLEET_OPS_PALETTE_NAMES: [&str; 25] = [
    "empty", "mpcolor01", "mpcolor02", "mpcolor03", "mpcolor04", "mpcolor05", "mpcolor06", "mpcolor07", "mpcolor08", "mpcolor09", "mpcolor10",
    "mpcolor11", "mpcolor12", "mpcolor13", "mpcolor14", "mpcolor15", "mpcolor16", "dominion", "klingon", "federation", "borg", "ciadan", "romulan",
    "iconian", "noxter",
];

/// How many names of [`FLEET_OPS_PALETTE_NAMES`] the hooks read (a hook bug, followed: bug-compatible).
pub const FLEET_OPS_PALETTE_READ: usize = FLEET_OPS_PALETTE_NAMES.len() - 1;

/// The names the Armada I engine reads `teamcolor.odf` through, which are also the order an Armada I map's
/// team table numbers them (the table stores an entry number, not a name; read from the executable, static).
/// A palette loaded under that profile has every name (the viewer's `TeamColours::from_file`); one built otherwise may
/// lack a name, which then has no colour here.
pub const ARMADA_ONE_PALETTE_NAMES: [&str; 27] = [
    "empty", "white", "red", "blue", "green", "yellow", "purple", "cyan", "brown", "orange", "pink", "magenta", "gray", "black", "ferengi", "dominion",
    "klingon", "romulan", "borg", "federation", "cardassian", "breen", "sona", "alien", "brickred", "burntsienna", "cerulean",
];

/// The fixed name table a profile's engine reads `teamcolor.odf` through, or `None` for STA64's own profile,
/// which keeps the file's entries in file order.
pub fn palette_names(profile: Profile) -> Option<&'static [&'static str]> {
    match profile {
        Profile::Sta1Classic => Some(&ARMADA_ONE_PALETTE_NAMES),
        Profile::Sta2Classic => Some(&ARMADA_TWO_PALETTE_NAMES),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(&FLEET_OPS_PALETTE_NAMES[..FLEET_OPS_PALETTE_READ]),
        Profile::Native => None,
    }
}

/// The colour entries of one file's text, in file order: every key with at least three numbers.
pub fn parse(text: &str) -> Vec<(String, [f32; 3])> {
    sta_odf::parse(text)
        .entries
        .into_iter()
        .filter_map(|e| {
            let v: Vec<f32> = e.value.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() >= 3).then(|| (e.key, [v[0], v[1], v[2]]))
        })
        .collect()
}

/// The colour table: entry `i` is a profile name table's name `i` ([`palette_names`]), `None` where the file
/// does not set that name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeamPalette {
    entries: Vec<Option<[Fixed; 3]>>,
    /// The file the entries came from; `None` for the stock fallback and content built in code.
    file: Option<&'static str>,
}

impl TeamPalette {
    /// The mount's file (the first of [`TEAMCOLOR_PATHS`] that has entries), read through `profile`'s table.
    pub fn load(vfs: &sta_vfs::Vfs, profile: Profile) -> (TeamPalette, Vec<Warning>) {
        let mut warnings = Vec::new();
        for path in TEAMCOLOR_PATHS {
            let text = match vfs.read(path) {
                Some(Ok(bytes)) if bytes.len() > MAX_FILE_BYTES => {
                    warnings.push(Warning::new(path, format!("longer than {MAX_FILE_BYTES} bytes; file skipped")));
                    continue;
                }
                Some(Ok(bytes)) => crate::strings::decode_text(&bytes),
                Some(Err(e)) => {
                    warnings.push(Warning::new(path, format!("unreadable: {e}")));
                    continue;
                }
                None => continue,
            };
            let entries = parse(&text);
            if !entries.is_empty() {
                return (Self::from_entries(&entries, profile, Some(path)), warnings);
            }
        }
        (Self::stock(), warnings)
    }

    /// The stock palette in its own order: what a mount without the file uses.
    pub fn stock() -> TeamPalette {
        Self::from_entries(&parse(STOCK_TEAMCOLOR), Profile::Native, None)
    }

    /// A file's entries as `profile`'s engine sees them (see the module).
    pub fn from_entries(entries: &[(String, [f32; 3])], profile: Profile, file: Option<&'static str>) -> TeamPalette {
        let fixed = |c: [f32; 3]| c.map(|v| Fixed::from_f64(f64::from(v)));
        let entries = match palette_names(profile) {
            Some(names) => names
                .iter()
                .map(|name| entries.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, c)| fixed(*c)))
                .collect(),
            None => entries.iter().map(|(_, c)| Some(fixed(*c))).collect(),
        };
        TeamPalette { entries, file }
    }

    /// Entry `index`: `None` past the table or for a name the file does not set.
    pub fn entry(&self, index: u32) -> Option<[Fixed; 3]> {
        self.entries.get(usize::try_from(index).ok()?).copied().flatten()
    }

    /// The entries of a loaded file: a mission reads them, so peers must agree. The stock fallback adds
    /// nothing, so content without the file keeps its hash.
    pub fn digest_entries(&self) -> Vec<DigestEntry> {
        let Some(path) = self.file else { return Vec::new() };
        self.entries
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let text = c.map_or_else(|| "-".to_owned(), |c| c.map(crate::digest::fixed_text).join(" "));
                DigestEntry::new(format!("{path}:{i}"), text)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_table_profile_reads_the_file_by_name_and_the_own_profile_by_order() {
        // Own-authored file: the names out of table order, one table name missing, one extra key.
        let entries = parse("mpcolor02 = 0.25 0.5 1\nempty = 0.5 0.5 0.5\nmpcolor01 = 1 0 0\nnotaname = 0 1 0\n");
        let fo = TeamPalette::from_entries(&entries, Profile::Fo4, Some("odf/other/teamcolor.odf"));
        let f = |v: f64| Fixed::from_f64(v);
        assert_eq!(fo.entry(1), Some([f(1.0), f(0.0), f(0.0)]));
        assert_eq!(fo.entry(2), Some([f(0.25), f(0.5), f(1.0)]));
        assert_eq!(fo.entry(3), None, "a name the file does not set");
        assert_eq!(fo.entry(1000), None, "past the table");
        let own = TeamPalette::from_entries(&entries, Profile::Native, None);
        assert_eq!(own.entry(1), Some([f(0.5), f(0.5), f(0.5)]), "file order");
        assert_eq!(own.entry(3), Some([f(0.0), f(1.0), f(0.0)]));
    }

    #[test]
    fn only_a_loaded_file_is_digested() {
        let entries = parse("empty = 0.5 0.5 0.5\nmpcolor01 = 1 0 0\n");
        assert!(TeamPalette::stock().digest_entries().is_empty());
        assert!(TeamPalette::from_entries(&entries, Profile::Fo4, None).digest_entries().is_empty());
        let loaded = TeamPalette::from_entries(&entries, Profile::Fo4, Some("odf/other/teamcolor.odf"));
        let a = loaded.digest_entries();
        let other = TeamPalette::from_entries(&parse("empty = 0.5 0.5 0.5\nmpcolor01 = 0 0 1\n"), Profile::Fo4, Some("odf/other/teamcolor.odf"));
        assert_ne!(a, other.digest_entries(), "a changed colour changes the digest");
    }
}
