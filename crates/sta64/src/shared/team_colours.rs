//! The colours of the seats: the install's palette and a map's own team table.
//!
//! The one exception to "no asset file formats" in `shared/`: [`TeamColours`] reads its own small text file.
//! The reader is `sta_odf`'s; what is here is the profiles' name tables, and the palette's rules (which entry is
//! a seat, which is neutral) are stated in those names, so the two stay in one file.

use bevy::prelude::*;
use sta_content::team_palette::TEAMCOLOR_PATHS;
use sta_sim::PlayerId;

/// STA64's own fallback palette, used when the install and its mods carry no team colour file. Authored
/// here for readability, not taken from any game file: one neutral grey, then one entry per seat with the
/// hues evenly spaced round the colour wheel (45 degrees apart, a fixed saturation and lightness). The
/// entries are positional (neutral first, seats in order); the names are STA64's own.
pub fn fallback_palette() -> Vec<(String, Color)> {
    let seats = PlayerId::MAX_PLAYERS as usize;
    let mut palette = vec![("empty".to_owned(), Color::srgb(0.5, 0.5, 0.5))];
    palette.extend((0..seats).map(|i| (format!("seat{}", i + 1), Color::hsl(360.0 * i as f32 / seats as f32, 0.7, 0.55))));
    palette
}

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

/// The colour of a table name the file does not set: the engine's null colour, a zero-initialised static
/// (inferred black; the run-time value is a bench question).
pub const NULL_TEAM_COLOUR: Color = Color::srgb(0.0, 0.0, 0.0);

/// The fixed name table a profile's engine reads `teamcolor.odf` through, or `None` for STA64's own profile,
/// which keeps the file's entries in file order.
pub fn palette_names(profile: sta_content::Profile) -> Option<&'static [&'static str]> {
    use sta_content::Profile;
    match profile {
        Profile::Sta1Classic => Some(&ARMADA_ONE_PALETTE_NAMES),
        Profile::Sta2Classic => Some(&ARMADA_TWO_PALETTE_NAMES),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(&FLEET_OPS_PALETTE_NAMES[..FLEET_OPS_PALETTE_READ]),
        Profile::Native => None,
    }
}

/// Team colours from `teamcolor.odf` ([`TEAMCOLOR_PATHS`]). A loaded file is read through the profile's
/// fixed name table ([`palette_names`]), so entry i is that table's name i; numbered `mpcolorNN` entries
/// exist only in the Fleet Operations table. STA64's own palette ([`fallback_palette`]) is used when the file
/// is absent. The hull shader multiplies lit texels by the colour, as the engine does.
///
/// Written by `run` at the start, `game::flow` (a match's own palette, and the mount's back after it),
/// `render::seat_colours` (a script's colours) and `bench`.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TeamColours(pub Vec<(String, Color)>);

impl Default for TeamColours {
    fn default() -> Self {
        Self(fallback_palette())
    }
}

impl TeamColours {
    const SEATS: [&'static str; PlayerId::MAX_PLAYERS as usize] =
        ["mpcolor01", "mpcolor02", "mpcolor03", "mpcolor04", "mpcolor05", "mpcolor06", "mpcolor07", "mpcolor08"];

    pub fn parse(text: &str) -> Vec<(String, Color)> {
        sta_odf::parse(text)
            .entries
            .into_iter()
            .filter_map(|e| {
                let v: Vec<f32> = e.value.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                (v.len() >= 3).then(|| (e.key, Color::srgb(v[0], v[1], v[2])))
            })
            .collect()
    }

    /// The mounted install's palette, read through the table of the profile detected from the mount.
    pub fn load(vfs: &sta_vfs::Vfs) -> TeamColours {
        Self::load_for(vfs, sta_content::Profile::detect(vfs))
    }

    /// The mounted install's palette, read through `profile`'s table ([`Self::from_file`]).
    pub fn load_for(vfs: &sta_vfs::Vfs, profile: sta_content::Profile) -> TeamColours {
        let Some(entries) = Self::file_entries(vfs) else {
            return TeamColours::default();
        };
        if Self::numbered_seats_ignored(&entries, profile) {
            warn!("The stock Armada II profile ignores numbered team colours. Check the selected install and Fleet Operations profile.");
        }
        Self::from_file(entries, profile)
    }

    fn file_entries(vfs: &sta_vfs::Vfs) -> Option<Vec<(String, Color)>> {
        TEAMCOLOR_PATHS
            .iter()
            .filter_map(|p| vfs.read(p).and_then(Result::ok))
            .map(|b| Self::parse(&String::from_utf8_lossy(&b)))
            .find(|t| !t.is_empty())
    }

    fn numbered_seats_ignored(entries: &[(String, Color)], profile: sta_content::Profile) -> bool {
        profile == sta_content::Profile::Sta2Classic && entries.iter().any(|(key, _)| {
            FLEET_OPS_PALETTE_NAMES[1..=16].iter().any(|name| key.eq_ignore_ascii_case(name))
        })
    }

    /// A file's entries as the profile's engine sees them: one entry per name of its table, in table order,
    /// each the value of the file's first key of that name (case-insensitive; which of two equal keys wins is
    /// not measured), [`NULL_TEAM_COLOUR`] where the file has none. Keys outside the table have no effect.
    /// STA64's own profile keeps the file as written.
    pub fn from_file(entries: Vec<(String, Color)>, profile: sta_content::Profile) -> TeamColours {
        let Some(names) = palette_names(profile) else {
            return TeamColours(entries);
        };
        TeamColours(names.iter().map(|&name| {
            let colour = entries.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map_or(NULL_TEAM_COLOUR, |(_, colour)| *colour);
            (name.to_owned(), colour)
        }).collect())
    }

    /// A sim seat is the BZN team minus one (`MapDef::convert_bzn`).
    /// Owners outside the player seats use the neutral colour.
    pub fn owner_colour(&self, owner: PlayerId) -> Option<Color> {
        let team = if owner.is_player() { u32::from(owner.0) + 1 } else { 0 };
        self.team_colour(team)
    }

    /// A 1-based BZN team uses its numbered entry in the Fleet Operations table, else its position in the
    /// profile's table ([`TeamColours::from_file`]). Missing teams and team 0 use the neutral entry.
    /// (A palette built in code without a table, as tests do, counts as the Fleet Operations table when it
    /// holds any numbered entry.)
    pub fn team_colour(&self, team: u32) -> Option<Color> {
        let neutral = || self.named_colour("empty").or_else(|| self.0.first().map(|t| t.1));
        let i = team as usize;
        let Some(key) = i.checked_sub(1).and_then(|i| Self::SEATS.get(i)) else {
            return neutral();
        };
        let mut numbered = self.0.iter()
            .filter(|(name, _)| name.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("mpcolor")))
            .peekable();
        if numbered.peek().is_some() {
            numbered.find(|(name, _)| name.eq_ignore_ascii_case(key)).map(|(_, colour)| *colour).or_else(neutral)
        } else {
            self.0.get(i).map(|(_, colour)| *colour).or_else(neutral)
        }
    }

    /// The Instant Action palette: the numbered entries of the Fleet Operations table, else the seat entries
    /// after the neutral one in table order.
    pub fn swatches(&self) -> Vec<Color> {
        let mut numbered: Vec<_> = self.0.iter().filter_map(|(key, colour)| {
            let prefix = key.get(..7)?;
            if !prefix.eq_ignore_ascii_case("mpcolor") {
                return None;
            }
            let index = key.get(7..)?.parse::<u8>().ok()?;
            (1..=16).contains(&index).then_some((index, *colour))
        }).collect();
        if numbered.is_empty() {
            return self.0.iter().skip(1).take(Self::SEATS.len()).map(|(_, colour)| *colour).collect();
        }
        numbered.sort_by_key(|&(index, _)| index);
        numbered.dedup_by_key(|(index, _)| *index);
        numbered.into_iter().map(|(_, colour)| colour).collect()
    }

    /// Apply the local player's choice to a match palette. An occupied colour exchanges with
    /// the local player's default so the two seats remain distinguishable.
    pub fn with_local_colour(&self, local: PlayerId, colour: Color, players: &[PlayerId]) -> Self {
        let mut result = self.clone();
        if !local.is_player() {
            return result;
        }
        if let Some(old) = self.owner_colour(local)
            && old != colour
            && let Some(&other) = players.iter().find(|&&id| id.is_player() && id != local && self.owner_colour(id) == Some(colour))
        {
            result.set_seat_colour(other, old);
        }
        result.set_seat_colour(local, colour);
        result
    }

    pub(crate) fn remap_players(&self, before: &[PlayerId], after: &[PlayerId]) -> Self {
        let mut result = self.clone();
        for (&from, &to) in before.iter().zip(after) {
            if from != to && let Some(colour) = self.owner_colour(from) {
                result.set_seat_colour(to, colour);
            }
        }
        result
    }

    pub(crate) fn set_seat_colour(&mut self, owner: PlayerId, colour: Color) {
        let i = usize::from(owner.0);
        if self.0.iter().any(|(name, _)| name.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("mpcolor"))) {
            let name = Self::SEATS[i];
            if let Some((_, value)) = self.0.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
                *value = colour;
            } else {
                self.0.push((name.into(), colour));
            }
        } else {
            let neutral = self.team_colour(0).unwrap_or(Color::WHITE);
            while self.0.len() <= i + 1 {
                self.0.push((format!("seat{}", self.0.len()), neutral));
            }
            self.0[i + 1].1 = colour;
        }
    }

    fn named_colour(&self, name: &str) -> Option<Color> {
        self.0.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, colour)| *colour)
    }

    /// The viewer starts on team one's entry where the palette provides it: `mpcolor01` (Fleet Operations table),
/// else `white` (the Armada table, a lookup name), else STA64's `seat1`, else the entry after the neutral one.
    pub fn default_index(&self) -> usize {
        self.0.iter().position(|(n, _)| n.eq_ignore_ascii_case("mpcolor01"))
            .or_else(|| self.0.iter().position(|(n, _)| n.eq_ignore_ascii_case("white")))
            .or_else(|| self.0.iter().position(|(n, _)| n.eq_ignore_ascii_case("seat1")))
            .unwrap_or_else(|| 1.min(self.0.len().saturating_sub(1)))
    }
}

/// The names the Armada I engine reads `teamcolor.odf` through, which are also the order an Armada I map's
/// team table numbers them (the table stores an entry number, not a name; read from the executable, static).
/// A palette loaded under that profile has every name ([`TeamColours::from_file`]); one built otherwise may
/// lack a name, which then has no colour here.
pub const ARMADA_ONE_PALETTE_NAMES: [&str; 27] = [
    "empty", "white", "red", "blue", "green", "yellow", "purple", "cyan", "brown", "orange", "pink", "magenta", "gray", "black", "ferengi", "dominion",
    "klingon", "romulan", "borg", "federation", "cardassian", "breen", "sona", "alien", "brickred", "burntsienna", "cerulean",
];

/// The colours an Armada I map's own team table gives its teams (`sta_bzn::Map::team_colours`): the entry
/// a team's hulls take and the entry its marks take (read from the executable, static: the map keeps both
/// per team; STA64 draws hulls with the first and marks with the second). Inserted by the map view for a
/// map with that table when no skirmish or multiplayer set-up (where the player's own pick overrides the
/// map, as the original's lobby does) is running; a campaign mission takes the map's colours. Removed when
/// the match ends and on a remount. Neutral and unowned objects keep theirs.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Default)]
pub struct MapTeamColours(pub Vec<[u32; 2]>);

impl MapTeamColours {
    /// `None` when the map carries no team table.
    pub fn from_map(map: &sta_bzn::Map) -> Option<MapTeamColours> {
        (!map.team_colours.is_empty()).then(|| MapTeamColours(map.team_colours.clone()))
    }

    fn entry(&self, palette: &TeamColours, team: u32, which: usize) -> Option<Color> {
        if team == 0 {
            return None;
        }
        let n = *self.0.get(team as usize)?.get(which)? as usize;
        let name = ARMADA_ONE_PALETTE_NAMES.get(n)?;
        palette.named_colour(name)
    }

    /// The colour of a 1-based team's hulls, or `None` (neutral, past the table, or an entry the
    /// palette lacks): the caller keeps what it had.
    pub fn hull(&self, palette: &TeamColours, team: u32) -> Option<Color> {
        self.entry(palette, team, 0)
    }

    /// The colour of a 1-based team's map-view marks; `None` as for [`Self::hull`].
    pub fn map(&self, palette: &TeamColours, team: u32) -> Option<Color> {
        self.entry(palette, team, 1)
    }
}

/// The colour a seat's hulls (and hulls under construction) are drawn in: the map's hull entry where a
/// [`MapTeamColours`] applies, else the palette's entry for the seat ([`TeamColours::owner_colour`]).
pub fn owner_hull_colour(palette: Option<&TeamColours>, map: Option<&MapTeamColours>, owner: PlayerId) -> Option<Color> {
    let palette = palette?;
    map.and_then(|m| m.hull(palette, u32::from(owner.0) + 1)).or_else(|| palette.owner_colour(owner))
}

/// The colour a seat's marks are drawn in (strategic symbols, map view icons): the map's map entry where a
/// [`MapTeamColours`] applies, else as [`owner_hull_colour`].
pub fn owner_mark_colour(palette: Option<&TeamColours>, map: Option<&MapTeamColours>, owner: PlayerId) -> Option<Color> {
    let palette = palette?;
    map.and_then(|m| m.map(palette, u32::from(owner.0) + 1)).or_else(|| palette.owner_colour(owner))
}

#[cfg(test)]
mod team_colour_tests {
    use super::*;

    #[test]
    fn own_palette_is_the_fallback_when_the_content_has_no_file() {
        let vfs = sta_vfs::Vfs::default();
        let loaded = TeamColours::load_for(&vfs, Profile::Sta2Classic);
        assert_eq!(loaded, TeamColours::default());
        assert_eq!(loaded.0, fallback_palette());
        assert_eq!(loaded.0[0].0, "empty");
        assert_eq!(loaded.0[loaded.default_index()].0, "seat1");
        // Neutral plus eight seats, every seat distinct from the others and from the neutral entry.
        assert_eq!(loaded.0.len(), 1 + PlayerId::MAX_PLAYERS as usize);
        for (i, (_, a)) in loaded.0.iter().enumerate() {
            assert!(loaded.0.iter().skip(i + 1).all(|(_, b)| a != b));
        }
        assert_eq!(loaded.swatches().len(), PlayerId::MAX_PLAYERS as usize);
    }

    #[test]
    fn the_installs_own_file_is_preferred_over_the_fallback() {
        let root = std::env::temp_dir().join(format!("sta64-teamcolor-{}", std::process::id()));
        std::fs::create_dir_all(root.join("odf/other")).unwrap();
        std::fs::write(root.join("odf/other/teamcolor.odf"), "empty = 0.1 0.2 0.3\nfirst = 0.4 0.5 0.6\n").unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("test".into(), root.clone()).unwrap();
        let loaded = TeamColours::load_for(&vfs, Profile::Native);
        let _ = std::fs::remove_dir_all(root);
        assert_eq!(loaded.0.len(), 2);
        assert_eq!(loaded.0[0], ("empty".to_owned(), Color::srgb(0.1, 0.2, 0.3)));
        assert_ne!(loaded, TeamColours::default());
        assert_eq!(loaded.team_colour(1), Some(Color::srgb(0.4, 0.5, 0.6)));
    }

    fn palette() -> TeamColours {
        TeamColours(vec![
            ("empty".into(), Color::srgb(0.5, 0.5, 0.5)),
            ("white".into(), Color::srgb(0.9, 0.9, 0.9)),
            ("red".into(), Color::srgb(1.0, 0.0, 0.0)),
            ("blue".into(), Color::srgb(0.0, 0.0, 1.0)),
            ("federation".into(), Color::srgb(0.1, 0.2, 0.3)),
        ])
    }

    /// Authored table: team 1 hull = `federation`, map = `white`; team 2 hull = `blue`, map = `red`.
    fn table() -> MapTeamColours {
        MapTeamColours(vec![[0, 0], [19, 1], [3, 2]])
    }

    #[test]
    fn hulls_and_the_map_view_take_the_two_different_entries() {
        let (p, m) = (palette(), table());
        assert_eq!(m.hull(&p, 1), Some(Color::srgb(0.1, 0.2, 0.3)));
        assert_eq!(m.map(&p, 1), Some(Color::srgb(0.9, 0.9, 0.9)));
        assert_eq!(m.hull(&p, 2), Some(Color::srgb(0.0, 0.0, 1.0)));
        assert_eq!(m.map(&p, 2), Some(Color::srgb(1.0, 0.0, 0.0)));
    }

    #[test]
    fn neutral_teams_and_missing_entries_keep_what_the_caller_has() {
        let (p, m) = (palette(), table());
        assert_eq!(m.hull(&p, 0), None, "team 0 is neutral");
        assert_eq!(m.hull(&p, 3), None, "past the table");
        // Entry 4 (`green`) is not in this palette: no colour, the caller's own stays.
        let m = MapTeamColours(vec![[0, 0], [4, 4]]);
        assert_eq!(m.hull(&p, 1), None);
    }

    #[test]
    fn the_armada_one_name_list_keeps_its_engine_order() {
        assert_eq!(ARMADA_ONE_PALETTE_NAMES[19], "federation");
    }

    #[test]
    fn a_map_with_no_team_table_gives_no_override() {
        assert_eq!(MapTeamColours::from_map(&sta_bzn::Map::default()), None);
        let map = sta_bzn::Map { team_colours: vec![[0, 0], [1, 1]], ..Default::default() };
        assert_eq!(MapTeamColours::from_map(&map), Some(MapTeamColours(vec![[0, 0], [1, 1]])));
    }

    #[test]
    fn only_stock_armada_two_warns_for_recognised_numbered_seats() {
        for key in ["mpColor01", "MPCOLOR16"] {
            let entries = TeamColours::parse(&format!("{key} = 0.2 0.4 0.6"));
            for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
                assert_eq!(TeamColours::numbered_seats_ignored(&entries, profile), profile == Profile::Sta2Classic);
            }
        }
        for key in ["white", "mpcolor", "mpcolor1", "mpcolor00", "mpcolor17", "mpcolor01extra"] {
            let entries = TeamColours::parse(&format!("{key} = 0.2 0.4 0.6"));
            assert!(!TeamColours::numbered_seats_ignored(&entries, Profile::Sta2Classic), "{key}");
        }
    }

    /// Check against the file before fixed-table expansion fills in missing names.
    fn check_table(table: &MapTeamColours, palette: &TeamColours, source: &TeamColours, from_file: bool, name: &str) {
        for (team, &[hull, mark]) in table.0.iter().enumerate().skip(1) {
            let expected = |index: u32| {
                let key = ARMADA_ONE_PALETTE_NAMES[index as usize];
                source.named_colour(key).or_else(|| from_file.then_some(NULL_TEAM_COLOUR))
            };
            assert_eq!(table.hull(palette, team as u32), expected(hull), "{name}: team {team} hull");
            assert_eq!(table.map(palette, team as u32), expected(mark), "{name}: team {team} mark");
        }
    }

    #[test]
    fn a_missing_map_colour_is_distinct_from_the_authored_hull_colour() {
        let source = TeamColours(TeamColours::parse("white = 0.3 0.7 0.6"));
        let palette = TeamColours::from_file(source.0.clone(), Profile::Sta1Classic);
        let table = MapTeamColours(vec![[0, 0], [1, 2]]);
        assert_eq!(table.map(&source, 1), None);
        assert_eq!(table.map(&palette, 1), Some(NULL_TEAM_COLOUR));
        check_table(&table, &palette, &source, true, "synthetic");
    }

    /// Install-gated. Compare both channels of each table with the actual file or the fallback palette.
    #[test]
    fn every_installed_armada_one_map_table_resolves_to_palette_entries() {
        let Some(found) = crate::testsupport::install_with_mod(sta_testkit::Kind::FirstGame) else { return };
        let root = found.root_string();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), found.active_mod.as_deref()).unwrap();
        let entries = TeamColours::file_entries(&vfs);
        let from_file = entries.is_some();
        let source = entries.map(TeamColours).unwrap_or_default();
        let palette = TeamColours::load(&vfs);
        let mut checked = 0;
        for name in vfs.list("bzn").into_iter().filter(|n| n.to_ascii_lowercase().ends_with(".bzn")) {
            let Some(Ok(data)) = vfs.read(&name) else { continue };
            let Ok(map) = sta_bzn::parse(&data) else { continue };
            if map.a1.is_none() || map.team_colours.is_empty() {
                continue;
            }
            let table = MapTeamColours::from_map(&map).unwrap();
            check_table(&table, &palette, &source, from_file, &name);
            checked += 1;
        }
        assert!(checked > 0, "no Armada I maps with a team table were checked");
        eprintln!("checked {checked} maps with a team table");
    }

    #[test]
    fn a_seat_takes_the_entry_after_the_neutral_one() {
        let t = TeamColours(vec![
            ("empty".into(), Color::srgb(0.5, 0.5, 0.5)),
            ("first".into(), Color::srgb(1.0, 0.0, 0.0)),
            ("second".into(), Color::srgb(0.0, 1.0, 0.0)),
        ]);
        assert_eq!(t.owner_colour(PlayerId(0)), Some(Color::srgb(1.0, 0.0, 0.0)));
        assert_eq!(t.owner_colour(PlayerId(1)), Some(Color::srgb(0.0, 1.0, 0.0)));
        // Beyond the palette and unowned: the neutral entry.
        assert_eq!(t.owner_colour(PlayerId(2)), Some(Color::srgb(0.5, 0.5, 0.5)), "a shorter palette: neutral");
        assert_eq!(t.owner_colour(sta_sim::world::NEUTRAL), Some(Color::srgb(0.5, 0.5, 0.5)));
        // The map view's BZN team (1-based) agrees with the seat it becomes.
        assert_eq!(t.team_colour(1), t.owner_colour(PlayerId(0)));
        assert_eq!(t.team_colour(0), t.owner_colour(sta_sim::world::NEUTRAL));
        // Spare and race entries (9 and up) are not teams.
        let long = TeamColours((0..14).map(|i| (format!("e{i}"), Color::srgb(i as f32 / 20.0, 0.0, 0.0))).collect());
        assert_eq!(long.owner_colour(PlayerId(7)), Some(Color::srgb(0.4, 0.0, 0.0)));
        assert_eq!(long.owner_colour(PlayerId(8)), Some(Color::srgb(0.0, 0.0, 0.0)));
        assert_eq!(long.owner_colour(PlayerId(100)), Some(Color::srgb(0.0, 0.0, 0.0)));
        assert_eq!(long.team_colour(8), Some(Color::srgb(0.4, 0.0, 0.0)));
        assert_eq!(long.team_colour(9), Some(Color::srgb(0.0, 0.0, 0.0)));
        assert_eq!(TeamColours(Vec::new()).owner_colour(PlayerId(0)), None);
    }

    #[test]
    fn fleet_ops_uses_numbered_team_colours_instead_of_file_positions() {
        let colours = TeamColours(TeamColours::parse(
            "mpcolor02 = 0.81 0.12 0.23\n\
             empty = 0.3 0.3 0.3\n\
             MPCOLOR01 = 0.77 0.77 0.77\n\
             mpcolor08 = 0.21 0.63 0.37\n\
             mpcolor16 = 0.33 0.41 0.92\n\
             federation = 0.62 0.62 0.62\n",
        ));
        let white = Some(Color::srgb(0.77, 0.77, 0.77));
        let red = Some(Color::srgb(0.81, 0.12, 0.23));
        let neutral = Some(Color::srgb(0.3, 0.3, 0.3));
        assert_eq!(owner_hull_colour(Some(&colours), None, PlayerId(0)), white);
        assert_eq!(owner_mark_colour(Some(&colours), None, PlayerId(1)), red);
        assert_eq!(colours.team_colour(1), white);
        assert_eq!(colours.team_colour(8), Some(Color::srgb(0.21, 0.63, 0.37)));
        assert_eq!(colours.team_colour(3), neutral);
        assert_eq!(colours.team_colour(16), neutral);
        assert_eq!(colours.team_colour(0), neutral);
        assert_eq!(colours.owner_colour(sta_sim::world::NEUTRAL), neutral);
        assert_eq!(colours.0[colours.default_index()].0, "MPCOLOR01");
    }

    use sta_content::Profile;

    #[test]
    fn the_viewer_start_entry_is_white_for_the_armada_tables_and_seat_one_for_the_fallback() {
        let text = "empty = 0.3 0.3 0.3\nwhite = 0.7 0.7 0.7\nred = 0.8 0.1 0.2\n";
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
            let t = file(text, profile);
            assert_eq!(t.0[t.default_index()].0, "white", "{profile:?}");
        }
        let own = TeamColours::default();
        assert_eq!(own.0[own.default_index()].0, "seat1");
        let bare = file("first = 0.1 0.2 0.3\nsecond = 0.4 0.5 0.6\n", Profile::Native);
        assert_eq!(bare.default_index(), 1);
        assert_eq!(file("only = 0.1 0.2 0.3\n", Profile::Native).default_index(), 0);
    }

    fn file(text: &str, profile: Profile) -> TeamColours {
        TeamColours::from_file(TeamColours::parse(text), profile)
    }

    fn rgb(r: f32, g: f32, b: f32) -> Option<Color> {
        Some(Color::srgb(r, g, b))
    }

    #[test]
    fn armada_two_seats_follow_the_name_table_not_the_file_order() {
        let written = "empty = 0.25 0.25 0.25\nwhite = 0.75 0.75 0.75\nred = 0.7 0.1 0.2\nblue = 0.1 0.2 0.7\n";
        let reordered = "BLUE = 0.1 0.2 0.7\nred = 0.7 0.1 0.2\nWhite = 0.75 0.75 0.75\nempty = 0.25 0.25 0.25\n";
        let (a, b) = (file(written, Profile::Sta2Classic), file(reordered, Profile::Sta2Classic));
        for seat in 0..3 {
            assert_eq!(a.owner_colour(PlayerId(seat)), b.owner_colour(PlayerId(seat)), "seat {seat}");
        }
        assert_eq!(b.owner_colour(PlayerId(0)), rgb(0.75, 0.75, 0.75));
        assert_eq!(b.owner_colour(PlayerId(2)), rgb(0.1, 0.2, 0.7));
        assert_eq!(b.team_colour(0), rgb(0.25, 0.25, 0.25));
        assert_eq!(b.0.len(), ARMADA_TWO_PALETTE_NAMES.len());
        assert_eq!(b.swatches()[..3], [Color::srgb(0.75, 0.75, 0.75), Color::srgb(0.7, 0.1, 0.2), Color::srgb(0.1, 0.2, 0.7)]);
    }

    #[test]
    fn a_table_name_the_file_lacks_takes_the_null_colour() {
        let t = file("empty = 0.25 0.25 0.25\nwhite = 0.75 0.75 0.75\nblue = 0.1 0.2 0.7\n", Profile::Sta2Classic);
        assert_eq!(t.owner_colour(PlayerId(1)), Some(NULL_TEAM_COLOUR), "seat 2's name is missing: black, not the next line");
        assert_eq!(t.owner_colour(PlayerId(2)), rgb(0.1, 0.2, 0.7));
        assert_eq!(t.swatches().len(), PlayerId::MAX_PLAYERS as usize);
    }

    #[test]
    fn armada_two_ignores_numbered_and_armada_one_only_names() {
        let t = file("empty = 0.25 0.25 0.25\nmpcolor01 = 0.6 0.5 0.4\nwhite = 0.75 0.75 0.75\ncerulean = 0.3 0.6 0.9\n", Profile::Sta2Classic);
        assert_eq!(t.owner_colour(PlayerId(0)), rgb(0.75, 0.75, 0.75), "the numbered key has no effect here");
        assert!(t.0.iter().all(|(name, _)| !name.eq_ignore_ascii_case("mpcolor01") && name != "cerulean"));
        assert_eq!(t.named_colour("ceruleanblue"), Some(NULL_TEAM_COLOUR));
    }

    #[test]
    fn armada_one_reads_its_own_table_and_ignores_other_names() {
        let t = file("empty = 0.25 0.25 0.25\nentity = 0.6 0.5 0.4\nfederation = 0.3 0.35 0.4\nceruleanblue = 0.1 0.1 0.1\n", Profile::Sta1Classic);
        assert_eq!(t.0.len(), ARMADA_ONE_PALETTE_NAMES.len());
        assert!(t.named_colour("entity").is_none() && t.named_colour("ceruleanblue").is_none());
        assert_eq!(t.named_colour("alien"), Some(NULL_TEAM_COLOUR));
        assert_eq!(t.named_colour("cerulean"), Some(NULL_TEAM_COLOUR));
        // A map's team table naming an entry the file lacks gets the null colour, not the caller's own.
        let m = MapTeamColours(vec![[0, 0], [19, 4]]);
        assert_eq!(m.hull(&t, 1), rgb(0.3, 0.35, 0.4));
        assert_eq!(m.map(&t, 1), Some(NULL_TEAM_COLOUR));
    }

    #[test]
    fn fleet_ops_reads_the_hook_table_without_its_last_name() {
        let text = "white = 0.75 0.75 0.75\nmpcolor02 = 0.7 0.1 0.2\nempty = 0.25 0.25 0.25\nmpcolor01 = 0.6 0.5 0.4\n\
                    mpcolor16 = 0.2 0.6 0.3\nnoxter = 0.5 0.4 0.3\niconian = 0.45 0.4 0.35\n";
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let t = file(text, profile);
            assert_eq!(t.0.len(), FLEET_OPS_PALETTE_READ, "{profile:?}");
            assert!(t.named_colour("noxter").is_none(), "{profile:?}: the hook never reads its last name");
            assert!(t.named_colour("white").is_none(), "{profile:?}: an Armada II name has no effect");
            assert_eq!(t.named_colour("iconian"), rgb(0.45, 0.4, 0.35));
            assert_eq!(t.owner_colour(PlayerId(0)), rgb(0.6, 0.5, 0.4));
            assert_eq!(t.owner_colour(PlayerId(1)), rgb(0.7, 0.1, 0.2));
            assert_eq!(t.owner_colour(PlayerId(2)), Some(NULL_TEAM_COLOUR));
            assert_eq!(t.swatches().len(), 16);
            assert_eq!(t.swatches()[15], Color::srgb(0.2, 0.6, 0.3));
            assert_eq!(t.0[t.default_index()].0, "mpcolor01");
        }
    }

    #[test]
    fn the_native_profile_keeps_the_file_as_written() {
        let t = file("first = 0.1 0.2 0.3\nsecond = 0.4 0.5 0.6\n", Profile::Native);
        assert_eq!(t.0.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["first", "second"]);
    }

    #[test]
    fn numbered_picker_includes_extra_swatches_and_swaps_an_occupied_colour() {
        let palette = TeamColours(TeamColours::parse(
            "mpcolor02 = 0.9 0.2 0.1\nmpcolor16 = 0.2 0.8 0.3\nempty = 0.5 0.5 0.5\nMPCOLOR01 = 0.1 0.3 0.9\n",
        ));
        let (blue, red, green) = (Color::srgb(0.1, 0.3, 0.9), Color::srgb(0.9, 0.2, 0.1), Color::srgb(0.2, 0.8, 0.3));
        assert_eq!(palette.swatches(), [blue, red, green]);
        let local = PlayerId(0);
        let opponent = PlayerId(1);
        let swapped = palette.with_local_colour(local, red, &[local, opponent]);
        assert_eq!(swapped.owner_colour(local), Some(red));
        assert_eq!(swapped.owner_colour(opponent), Some(blue));
        let extra = palette.with_local_colour(local, green, &[local, opponent]);
        assert_eq!(extra.owner_colour(local), Some(green));
        assert_eq!(extra.owner_colour(opponent), Some(red));
        assert_eq!(extra.team_colour(0), palette.team_colour(0));
    }
}
