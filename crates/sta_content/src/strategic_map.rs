//! The computer player's strategic map settings: `AI/strategic_AI_config.txt` (Armada II family).
//!
//! The engine reads the file once for every computer team's map (read from the executable,
//! static): five cell sizes and the threat spread pair. Three of them are a sim rule as well: the
//! freighter node choice weighs the threat at a node (`sta_sim`'s economy), so they are digested.
//! The other four cell sizes are read by the host's computer player only (`sta_ai`'s plan model)
//! and are not digested. The engines do not read the enemy-empire resolution some files carry
//! (no reader in the executables, static), and neither does STA64.
//! Entries the file does not set stay `None`; the consumer applies the engine's values
//! ([`MISSING_INT`], [`MISSING_NUMBER`]).

use sta_assets::cfg_h::CfgH;
use sta_core::Fixed;

use crate::Warning;
use crate::digest::DigestEntry;

/// Where the file lives in the install or a mod (a fixed lookup name the Armada II family engines
/// open from their AI folder; read from the executable, static).
pub const PATH: &str = "AI/strategic_AI_config.txt";

/// What the engines' config parser returns for a whole-number entry the file lacks; the map
/// loader stores it unchecked (read from the executable, static).
pub const MISSING_INT: i64 = -1;
/// What the engines' config parser returns for a number entry the file lacks (read from the
/// executable, static).
pub const MISSING_NUMBER: Fixed = Fixed::from_int(-1);

/// A file longer than this is not read (STA64's rule, bounds memory).
const MAX_FILE_BYTES: usize = 1 << 20;

/// The map entries, as the file sets them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StrategicMap {
    /// `threat_map_resolution` (int): the width of a threat cell, world units. The intrinsic
    /// value, enemy craft and resource layers use it too.
    pub threat_map_resolution: Option<i64>,
    /// `relaxation_coefficient` (double): the share of a cell's threat its neighbours feel.
    pub relaxation_coefficient: Option<Fixed>,
    /// `relaxation_cycles` (int): how many times the threat spreads.
    pub relaxation_cycles: Option<i64>,
    /// `death_map_resolution` (int): the width of a cell of the death differential.
    pub death_map_resolution: Option<i64>,
    /// `empire_map_resolution` (int): the width of a cell of the own and enemy station counts.
    pub empire_map_resolution: Option<i64>,
    /// `exploration_map_resolution` (int): the width of a cell of the explored layer.
    pub exploration_map_resolution: Option<i64>,
    /// `goal_map_resolution` (int): the width of a goal cell.
    pub goal_map_resolution: Option<i64>,
}

impl StrategicMap {
    /// The entries a sim rule reads, in the order of [`StrategicMap::texts`]: digested.
    pub const KEYS: [&'static str; 3] = ["threat_map_resolution", "relaxation_coefficient", "relaxation_cycles"];
    /// The cell sizes only the host's computer player reads: not digested.
    pub const PLANNER_KEYS: [&'static str; 4] =
        ["death_map_resolution", "empire_map_resolution", "exploration_map_resolution", "goal_map_resolution"];

    /// Read the file from the top-most layer that has one; absent: nothing set.
    pub fn load(vfs: &sta_vfs::Vfs) -> (StrategicMap, Vec<Warning>) {
        let text = match vfs.read(PATH) {
            Some(Ok(bytes)) if bytes.len() > MAX_FILE_BYTES => {
                return (StrategicMap::default(), vec![Warning::new(PATH, format!("longer than {MAX_FILE_BYTES} bytes; file skipped"))]);
            }
            Some(Ok(bytes)) => crate::strings::decode_text(&bytes),
            Some(Err(e)) => return (StrategicMap::default(), vec![Warning::new(PATH, format!("unreadable: {e}"))]),
            None => return (StrategicMap::default(), Vec::new()),
        };
        Self::parse(&text)
    }

    /// The entries of one file's text (`#define name value` or `type name = value;`).
    pub fn parse(text: &str) -> (StrategicMap, Vec<Warning>) {
        let cfg = CfgH::parse(text);
        let mut warnings = Vec::new();
        let mut int = |key: &str| {
            cfg.raw(key)?;
            let v = cfg.i64(key).map(|v| v.clamp(-1_000_000_000, 1_000_000_000));
            if v.is_none() {
                warnings.push(Warning::new(PATH, format!("{key} is not a whole number; treated as unset")));
            }
            v
        };
        let threat_map_resolution = int(Self::KEYS[0]);
        let relaxation_cycles = int(Self::KEYS[2]);
        let [death_map_resolution, empire_map_resolution, exploration_map_resolution, goal_map_resolution] =
            Self::PLANNER_KEYS.map(&mut int);
        let relaxation_coefficient = cfg.raw(Self::KEYS[1]).and_then(|_| {
            let v = cfg.f32(Self::KEYS[1]).filter(|v| v.is_finite() && v.abs() <= 1.0e9).map(|v| Fixed::from_f64(f64::from(v)));
            if v.is_none() {
                warnings.push(Warning::new(PATH, format!("{} is not a number; treated as unset", Self::KEYS[1])));
            }
            v
        });
        let map = StrategicMap {
            threat_map_resolution, relaxation_coefficient, relaxation_cycles,
            death_map_resolution, empire_map_resolution, exploration_map_resolution, goal_map_resolution,
        };
        (map, warnings)
    }

    fn texts(&self) -> [Option<String>; 3] {
        [
            self.threat_map_resolution.map(|v| v.to_string()),
            self.relaxation_coefficient.map(crate::digest::fixed_text),
            self.relaxation_cycles.map(|v| v.to_string()),
        ]
    }

    /// The entries the file sets that a sim rule reads, so peers must agree on them. Unset
    /// entries are left out, so content without the file keeps its hash. The planner-only cell
    /// sizes are left out too: only the host's computer player reads them.
    pub fn digest_entries(&self) -> Vec<DigestEntry> {
        Self::KEYS.iter().zip(self.texts())
            .filter_map(|(key, text)| text.map(|text| DigestEntry::new(format!("{PATH}:{key}"), text)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_and_typed_entries_are_read() {
        let (m, w) = StrategicMap::parse("#define threat_map_resolution 640\n// note\ndouble relaxation_coefficient = 0.25;\nint relaxation_cycles = 3;\n#define other_map_resolution 10\n");
        assert!(w.is_empty());
        assert_eq!(m, StrategicMap {
            threat_map_resolution: Some(640),
            relaxation_coefficient: Some(Fixed::from_f64(0.25)),
            relaxation_cycles: Some(3),
            ..StrategicMap::default()
        });
        assert_eq!(m.digest_entries().len(), 3);
    }

    #[test]
    fn the_planner_cell_sizes_are_read_and_not_digested() {
        let text = "#define death_map_resolution 310\n#define empire_map_resolution 320\n\
                    int exploration_map_resolution = 330;\nint goal_map_resolution = 340;\n\
                    #define enemy_empire_map_resolution 350\n";
        let (m, w) = StrategicMap::parse(text);
        assert!(w.is_empty());
        assert_eq!(
            [m.death_map_resolution, m.empire_map_resolution, m.exploration_map_resolution, m.goal_map_resolution],
            [Some(310), Some(320), Some(330), Some(340)],
        );
        assert_eq!((m.threat_map_resolution, m.relaxation_cycles), (None, None), "the enemy-empire entry is not read");
        assert!(m.digest_entries().is_empty(), "host-only entries leave the content hash alone");
        let db = crate::fake::db();
        assert_eq!(db.clone().with_strategic_map(m).hash(), db.hash());
    }

    #[test]
    fn an_empty_file_sets_nothing_and_digests_nothing() {
        let (m, w) = StrategicMap::parse("");
        assert!(w.is_empty());
        assert_eq!(m, StrategicMap::default());
        assert!(m.digest_entries().is_empty());
    }

    #[test]
    fn the_threat_map_settings_and_the_freighter_node_keys_move_the_content_digest() {
        let db = crate::fake::db();
        let set = StrategicMap { threat_map_resolution: Some(500), ..StrategicMap::default() };
        assert_ne!(db.clone().with_strategic_map(set).hash(), db.hash());
        assert_eq!(db.clone().with_strategic_map(StrategicMap::default()).hash(), db.hash(), "unset digests as before");
        for header in ["int cfgFREIGHTERS_PER_MOON = 5;\n", "float cfgRESOURCE_THREAT_PENALTY_COEFFICIENT = 2.0;\n"] {
            let rules = crate::Rules::from_header(header).0;
            assert_ne!(db.clone().with_rules(rules).hash(), db.hash(), "{header}");
        }
    }

    #[test]
    fn a_bad_value_warns_and_stays_unset() {
        let (m, w) = StrategicMap::parse("int relaxation_cycles = many;\n");
        assert_eq!(m.relaxation_cycles, None);
        assert_eq!(w.len(), 1);
    }
}
