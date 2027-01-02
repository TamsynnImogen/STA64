//! The team colour table, `teamcolor.odf`, as content: what a mission seat's team colour is before a script
//! writes one (`player.color`), so every peer answers the same and the file is in the content digest.
//!
//! The engine reads the file through a fixed name table per profile ([`palette_names`]): entry `i` of its colour
//! table is the value of name `i`, whatever the file's order; a map's team record stores an entry number into
//! that table (`sta_bzn::TeamStart::colour`). Read from the executable, static. The names are the lookup names
//! the engine finds the file's entries by (code constants only, ADR 0003). STA64's own profile keeps the
//! file's entries in file order. Content holds no colour of its own: without a file the table is empty, the
//! digest is unchanged and no mission seat gets a colour from it. A name the file does not set has no colour.
//!
//! The client draws from the same file and tables (`sta64_shared`'s `TeamColours`: [`read`], [`drawing_names`]).

use sta_core::Fixed;

use crate::digest::DigestEntry;
use crate::{Profile, Warning};

/// A file longer than this is not read (STA64's rule, bounds memory).
const MAX_FILE_BYTES: usize = 1 << 20;

/// Where the engine finds `teamcolor.odf` (the exe names the bare file; the stock
/// A2 install and its mods carry it in `odf/other/`, Fleet Operations and Roots in
/// `odf/system/` inside `ODF.fpq`). Searched in this order, the topmost mod layer
/// first within each path. The client's drawing palette reads the same paths.
pub const TEAMCOLOR_PATHS: [&str; 3] = ["odf/other/teamcolor.odf", "odf/system/teamcolor.odf", "odf/teamcolor.odf"];

/// The lookup names the Armada II engine reads `teamcolor.odf` through: entry i of the colour table is the value
/// of name i, whatever the file's order (read from the executable, static). Stock Armada II only.
pub const ARMADA_TWO_PALETTE_NAMES: [&str; 28] = [
    "empty", "white", "red", "blue", "green", "yellow", "purple", "cyan", "brown", "orange", "pink", "magenta", "gray", "black", "ferengi", "dominion",
    "klingon", "romulan", "borg", "federation", "cardassian", "breen", "sona", "alien", "brickred", "burntsienna", "ceruleanblue", "species8472",
];

/// The names the Armada I engine reads `teamcolor.odf` through, which are also the order an Armada I map's
/// team table numbers them (the table stores an entry number, not a name; read from the executable, static).
/// A palette loaded under that profile has every name; one built otherwise may lack a name, which
/// then has no colour.
pub const ARMADA_ONE_PALETTE_NAMES: [&str; 27] = [
    "empty", "white", "red", "blue", "green", "yellow", "purple", "cyan", "brown", "orange", "pink", "magenta", "gray", "black", "ferengi", "dominion",
    "klingon", "romulan", "borg", "federation", "cardassian", "breen", "sona", "alien", "brickred", "burntsienna", "cerulean",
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

/// The fixed name table a profile's engine reads `teamcolor.odf` through, or `None` for STA64's own profile,
/// which keeps the file's entries in file order. Armada I content does not load the file here (its maps'
/// team colours are drawn by the client), so it has no table here either.
pub fn palette_names(profile: Profile) -> Option<&'static [&'static str]> {
    match profile {
        Profile::Sta1Classic => None,
        Profile::Sta2Classic => Some(&ARMADA_TWO_PALETTE_NAMES),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(&FLEET_OPS_PALETTE_NAMES[..FLEET_OPS_PALETTE_READ]),
        Profile::Native => None,
    }
}

/// The name table a client draws a profile's seats through: [`palette_names`], and Armada I's own, whose map
/// colours only the client uses.
pub fn drawing_names(profile: Profile) -> Option<&'static [&'static str]> {
    match profile {
        Profile::Sta1Classic => Some(&ARMADA_ONE_PALETTE_NAMES),
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => palette_names(profile),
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

/// The entries of a team colour file in file order: each name and its colour.
pub type Entries = Vec<(String, [f32; 3])>;

/// The entries of the mount's file, in file order, and its path: the first of [`TEAMCOLOR_PATHS`] that has any.
pub fn read(vfs: &sta_vfs::Vfs, warnings: &mut Vec<Warning>) -> Option<(&'static str, Entries)> {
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
            return Some((path, entries));
        }
    }
    None
}

/// The colour table: entry `i` is a profile name table's name `i` ([`palette_names`]), `None` where the file
/// does not set that name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeamPalette {
    entries: Vec<Option<[Fixed; 3]>>,
    /// The file the entries came from; `None` for content built in code.
    file: Option<&'static str>,
}

impl TeamPalette {
    /// The mount's file ([`read`]), read through `profile`'s table.
    pub fn load(vfs: &sta_vfs::Vfs, profile: Profile) -> (TeamPalette, Vec<Warning>) {
        let mut warnings = Vec::new();
        let palette = read(vfs, &mut warnings).map_or_else(TeamPalette::default, |(path, entries)| Self::from_entries(&entries, profile, Some(path)));
        (palette, warnings)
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

    /// No table: the mount has no file (or the content was built in code without one).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry `index`: `None` past the table or for a name the file does not set.
    pub fn entry(&self, index: u32) -> Option<[Fixed; 3]> {
        self.entries.get(usize::try_from(index).ok()?).copied().flatten()
    }

    /// The entries of a loaded file: a mission reads them, so peers must agree. Without a file nothing is
    /// added, so content without the file keeps its hash.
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
        let entries = parse("mpcolor02 = 0.25 0.5 1\nempty = 0.375 0.375 0.375\nmpcolor01 = 1 0 0\nnotaname = 0 1 0\n");
        let fo = TeamPalette::from_entries(&entries, Profile::Fo4, Some("odf/other/teamcolor.odf"));
        let f = |v: f64| Fixed::from_f64(v);
        assert_eq!(fo.entry(1), Some([f(1.0), f(0.0), f(0.0)]));
        assert_eq!(fo.entry(2), Some([f(0.25), f(0.5), f(1.0)]));
        assert_eq!(fo.entry(3), None, "a name the file does not set");
        assert_eq!(fo.entry(1000), None, "past the table");
        let own = TeamPalette::from_entries(&entries, Profile::Native, None);
        assert_eq!(own.entry(1), Some([f(0.375), f(0.375), f(0.375)]), "file order");
        assert_eq!(own.entry(3), Some([f(0.0), f(1.0), f(0.0)]));
    }

    /// The Fleet Operations and Roots layout: the table sits in `odf/system/` inside `ODF.fpq`, and the mount
    /// gives the packed entry the path of its loose twin.
    #[test]
    fn a_table_packed_in_the_odf_archive_is_read() {
        let dir = std::env::temp_dir().join(format!("sta_content_teamcolor_packed_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = [("odf/system/teamcolor.odf".to_owned(), b"empty = 0.25 0.25 0.25\nmpcolor01 = 0.75 0.5 0.25\n".to_vec())];
        std::fs::write(dir.join("ODF.fpq"), sta_fpq::write::write(2, &files, sta_fpq::write::Compression::None).unwrap()).unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("Data".into(), dir.clone()).unwrap();
        let (palette, warnings) = TeamPalette::load(&vfs, Profile::Fo4);
        let _ = std::fs::remove_dir_all(dir);
        assert!(warnings.is_empty(), "{warnings:?}");
        let f = |v: f64| Fixed::from_f64(v);
        assert_eq!(palette.entry(1), Some([f(0.75), f(0.5), f(0.25)]));
        assert!(!palette.digest_entries().is_empty(), "a loaded table is digested");
    }

    /// Install-gated (`STA64_TEST_ROOTS_INSTALL`; skipped without it): the Roots mount carries its table only
    /// inside its ODF archive, and the first seat colour it names is a pale, unsaturated one.
    #[test]
    fn install_roots_table_is_read_from_its_archive() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
        let vfs = found.mount().expect("the install mounts");
        let (palette, warnings) = TeamPalette::load(&vfs, Profile::detect(&vfs));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!palette.digest_entries().is_empty(), "the install's table is found");
        let first = palette.entry(1).expect("the first seat entry").map(|c| c.to_f32());
        let (lo, hi) = first.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &c| (lo.min(c), hi.max(c)));
        assert!(lo > 0.7 && hi - lo < 0.05, "first seat colour {first:?} is not near white");
    }

    #[test]
    fn a_mount_without_the_file_has_an_empty_table() {
        let (palette, warnings) = TeamPalette::load(&sta_vfs::Vfs::default(), Profile::Fo4);
        assert!(warnings.is_empty());
        assert_eq!(palette, TeamPalette::default());
        assert_eq!((palette.entry(0), palette.entry(1)), (None, None), "no colour of content's own");
        assert!(palette.digest_entries().is_empty());
    }

    #[test]
    fn only_a_loaded_file_is_digested() {
        let entries = parse("empty = 0.375 0.375 0.375\nmpcolor01 = 1 0 0\n");
        assert!(TeamPalette::default().digest_entries().is_empty());
        assert!(TeamPalette::from_entries(&entries, Profile::Fo4, None).digest_entries().is_empty());
        let loaded = TeamPalette::from_entries(&entries, Profile::Fo4, Some("odf/other/teamcolor.odf"));
        let a = loaded.digest_entries();
        let other = TeamPalette::from_entries(&parse("empty = 0.375 0.375 0.375\nmpcolor01 = 0 0 1\n"), Profile::Fo4, Some("odf/other/teamcolor.odf"));
        assert_ne!(a, other.digest_entries(), "a changed colour changes the digest");
    }
}
