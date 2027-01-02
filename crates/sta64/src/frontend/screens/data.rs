//! What the screens show: the maps, races and mods to choose from, and the
//! player's choices so far.

use std::path::Path;
use std::sync::Arc;

use bevy::prelude::*;
use sta_content::{ContentDb, Fixed, MapDef, StartPos, StringTable, Vec3 as SimVec3};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{PlayerId, TeamId};
use crate::clock::{MatchSpeed, splitmix64};
use crate::shared::i18n::{Strings, tr};
use crate::shared::team_colours::TeamColours;


/// The registry name of the computer opponent (`sta_ai::Registry::builtin`).
pub const SKIRMISH_AI: &str = "skirmish";

/// An unresolved side selection in the setup menu.
pub const RANDOM_SIDE: &str = "";

/// Most seats a game setup offers, whatever the map lists.
pub const MAX_SEATS: usize = PlayerId::MAX_PLAYERS as usize;

/// A map the player can pick.
#[derive(Debug, Clone)]
pub struct MapEntry {
    pub def: Arc<MapDef>,
}

impl MapEntry {
    pub fn new(def: MapDef) -> MapEntry {
        MapEntry { def: Arc::new(def) }
    }

    /// A map's description can name a string key. The file stem can also have a
    /// `<STEM>_MAP_NAME` entry in the mount's game string table.
    pub(crate) fn localized(mut def: MapDef, strings: &StringTable) -> MapEntry {
        let lookup = |key: &str| strings.get(key).map(str::trim).filter(|text| !text.is_empty());
        let title = def.label.as_deref().and_then(lookup).or_else(|| {
            let stem = def.name.rsplit('/').next().unwrap_or(&def.name);
            lookup(&format!("{}_MAP_NAME", stem.to_ascii_uppercase()))
        });
        def.label = title.map(str::to_owned).or(def.label);
        Self::new(def)
    }

    /// The map's display name, or its file stem.
    pub fn title(&self) -> &str {
        self.def.label.as_deref().unwrap_or(&self.def.name)
    }

    pub(crate) fn objective_label(&self, strings: Option<&Strings>) -> Option<String> {
        use sta_content::MapObjective;
        let objective_text = |key: &str, fallback: &str| {
            strings.map(|s| s.game_text(key)).filter(|value| *value != key).map(str::to_owned)
                .unwrap_or_else(|| tr(fallback))
        };
        match self.def.objective {
            MapObjective::ToTheDeath => None,
            MapObjective::CollectLatinum { goal } => {
                let prefix = objective_text("GT_COLLECT_LATINUM_LHS", "Collect ");
                let suffix = objective_text("GT_COLLECT_LATINUM_RHS", " Latinum.");
                Some(format!("{prefix}{}{suffix}", goal.to_f32()))
            }
            MapObjective::CaptureTheFlag => Some(objective_text("GT_CAPTURE_DERELICT_OBJECTIVES", "Tow enemy flags to your starbase.")),
            MapObjective::ColonizePlanets => Some(objective_text("GT_COLONIZE_PLANETS_OBJECTIVES", "Colonize more than half the planets.")),
            MapObjective::DefendPlanet => Some(objective_text("GT_DEFEND_PLANET_OBJECTIVES", "Defend your planet.")),
            MapObjective::Assault { duration, .. } if duration > sta_core::Fixed::ZERO => {
                let prefix = objective_text("GT_ASSAULT_OBJECTIVES_LHS", "Team 1 wins by lasting ");
                let suffix = objective_text("GT_ASSAULT_OBJECTIVES_RHS", " minutes.");
                Some(format!("{prefix}{}{suffix}", duration.to_f32() / 60.0))
            }
            MapObjective::Assault { .. } => None,
        }
    }

    /// Playable starts ordered by their authored slot IDs.
    pub fn playable_starts(&self) -> Vec<&StartPos> {
        let mut starts: Vec<_> = self.def.starts.iter().filter(|start| PlayerId(start.slot).is_player()).collect();
        starts.sort_by_key(|start| start.slot);
        starts.dedup_by_key(|start| start.slot);
        starts
    }

    /// Seats the map has start positions for.
    pub fn slots(&self) -> usize {
        self.playable_starts().len()
    }
}

/// An installed mod, as the mod select screen lists it (`sta_vfs::mods::ModInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModEntry {
    /// The folder name: what `--mod` and `mount_install` take.
    pub folder: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<String>,
    pub version: Option<String>,
    pub parent: Option<String>,
    pub standalone: bool,
    pub asset_version: Option<u32>,
    pub website: Option<String>,
    /// The picture and the icon its `info.ini` names, where the files are there.
    pub screenshot: Option<std::path::PathBuf>,
    pub icon: Option<std::path::PathBuf>,
    pub blocked: Option<String>,
}

impl From<&sta_vfs::mods::ModInfo> for ModEntry {
    fn from(m: &sta_vfs::mods::ModInfo) -> ModEntry {
        ModEntry {
            folder: m.folder.clone(),
            name: m.name.clone(),
            description: m.description.clone(),
            authors: m.authors.clone(),
            version: m.version.clone(),
            parent: m.parent.clone(),
            standalone: m.standalone,
            asset_version: m.asset_version,
            website: m.website.as_ref().map(|url| {
                if url.contains(':') { url.clone() } else { format!("https://{url}") }
            }),
            screenshot: m.screenshot.as_deref().and_then(|name| super::mod_pictures::mod_file(&m.path, name)),
            icon: m.icon.as_deref().and_then(|name| super::mod_pictures::mod_file(&m.path, name)),
            blocked: None,
        }
    }
}

/// The lists the screens choose from. The host fills it: [`ScreenData::fake`]
/// for tests and the frame run, a real mount's content, maps and mods in the
/// game (INT-M4).
#[derive(Resource, Debug, Clone)]
pub struct ScreenData {
    pub content: Arc<ContentDb>,
    pub races: Arc<sta_content::Races>,
    pub colours: TeamColours,
    /// The mounted shell's officer selector. Hiding it does not remove the
    /// simulation's officer limit or change an agreed match option.
    pub show_officer_limit: bool,
    /// Shell visibility only. A hidden control leaves the match default
    /// enabled and has no authority over a setting agreed by peers.
    pub show_warp: bool,
    /// Shell visibility of the map depth control (Armada II family; the Fleet Operations hooks'
    /// `GAME_OPTIONS_MAP_DEPTH` entry). A hidden control leaves the match depth normal.
    pub show_map_depth: bool,
    /// The mounted game shows the cinematic window the Graphics page's switch is for
    /// (`ui::hud::stock::has_cinematic_switch`).
    pub cinematic_window: bool,
    /// The main menu offers Single Player (the Fleet Operations hooks' `cfgSINGLE_PLAYER_ENABLED` entry).
    pub single_player: bool,
    pub maps: Vec<MapEntry>,
    pub mods: Vec<ModEntry>,
    /// What the mod select screen calls the plain install (its folder's name);
    /// `None` shows "Base game".
    pub base_name: Option<String>,
    /// Version read from the mounted install's `info.ini` (`[mod] Version`), shown on the
    /// Fleet Operations main menu when no sub-mod overrides it.
    pub base_version: Option<String>,
}

impl ScreenData {
    /// The hook tests for exactly one. Default on per the guide (p. 114).
    /// These are presentation controls, like the row labels (ADR 0004 D10).
    fn hook_control(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>, name: &str) -> bool {
        !profile.has_fo_hook() || cfg.and_then(|h| h.i64(name)).unwrap_or(1) == 1
    }

    pub(crate) fn officer_control(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> bool {
        Self::hook_control(profile, cfg, "GAME_OPTIONS_OFFICERS")
    }

    pub(crate) fn warp_control(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> bool {
        Self::hook_control(profile, cfg, sta_content::rules::WARP_KEY)
    }

    pub(crate) fn map_depth_control(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> bool {
        Self::hook_control(profile, cfg, sta_content::rules::MAP_DEPTH_KEY)
    }

    /// Only the Fleet Operations hooks read the switch; zero leaves the main menu's button out,
    /// any other value or no entry keeps it (read from the hooks, static; default from the guide).
    pub(crate) fn single_player_control(profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>) -> bool {
        use sta_content::Profile::*;
        match profile {
            Fo3 | FleetOps4 | Fo4 => cfg.and_then(|h| h.eval_i64("cfgSINGLE_PLAYER_ENABLED")).is_none_or(|on| on != 0),
            Sta1Classic | Sta2Classic | Native => true,
        }
    }

    /// The setup offers the map depth where the profile has it (the Armada II family) and the
    /// hook's switch shows it.
    pub(crate) fn map_depth_offered(&self) -> bool {
        self.show_map_depth && self.content.profile().is_armada2()
    }

    /// The setup offers `slider` (`sta_content::setup_sliders`) where the profile has it: the
    /// Armada II family.
    pub(crate) fn slider_offered(&self, slider: sta_content::setup_sliders::Slider) -> bool {
        GameOptions::slider_offered(&self.content, slider)
    }

    /// The setup offers the Ferengi and automatic special weapons options: the Armada II family.
    pub(crate) fn match_switches_offered(&self) -> bool {
        crate::frontend::match_options::switches_offered(self.content.profile())
    }

    pub(crate) fn warp_offered(&self) -> bool {
        self.show_warp && GameOptions::warp_offered(&self.content)
    }

    /// Races in the mounted install's skirmish setup order.
    pub fn races(&self) -> Vec<String> {
        sta_content::race::skirmish_races(&self.races, &self.content)
    }

    /// The races a match on this map may use. The setup lists all of [`races`](Self::races)
    /// and refuses the launch while a barred one is chosen (executable, static).
    pub(crate) fn races_for_map(&self, row: usize) -> Vec<String> {
        let mut races = self.races();
        if let Some(map) = self.maps.get(row) {
            races.retain(|name| self.races.can_play_objective(name, &map.def.objective));
        }
        races
    }

    /// Display order: the sides, then the Random sentinel (read from the executable, static). Keep
    /// actual launch and lobby choices free of that sentinel.
    pub(super) fn side_options(&self) -> Vec<String> {
        let mut options = self.races();
        options.push(RANDOM_SIDE.to_owned());
        options
    }

    pub(super) fn setup_side_label(&self, id: &str, strings: Option<&Strings>) -> String {
        if id == RANDOM_SIDE {
            return self.races.original_random_caption().map_or_else(|| tr("Random"), str::to_owned);
        }
        self.race_label(id, strings)
    }

    /// Only a map-authored start may select a slotted alias outside the picker.
    /// Never add that alias to the other seats or to the Random pool.
    pub(super) fn seat_race<'a>(&'a self, map: usize, row: usize, id: &str, choices: &'a [String]) -> Option<&'a str> {
        if let Some(name) = choices.iter().find(|r| r.eq_ignore_ascii_case(id)) {
            return Some(name);
        }
        let map = self.maps.get(map)?;
        let slot = map.playable_starts().get(row)?.slot;
        let fixed = map.def.assault_start(slot)?.race.as_deref()?;
        if !fixed.eq_ignore_ascii_case(id) { return None; }
        Some(&self.races.get_playable(fixed)?.name)
    }

    /// User-facing caption, separate from the canonical ID used by setup/simulation.
    pub fn race_label(&self, id: &str, strings: Option<&crate::shared::i18n::Strings>) -> String {
        if id.is_empty() { return crate::shared::i18n::tr("none"); }
        if let Some(caption) = self.races.original_side_caption(id) {
            return caption.to_owned();
        }
        let key = self.races.get_playable(id).or_else(|| self.races.get(id))
            .and_then(|race| race.display_key.as_deref());
        match key {
            Some(key) => strings.map_or(key, |strings| strings.game_text(key)).to_owned(),
            None => id.to_owned(),
        }
    }

    /// Discover mods from the same layer the game and audio will mount.
    pub fn mods_in(root: &Path) -> (Vec<ModEntry>, Vec<String>) {
        let resolved = sta_vfs::install_data_dir(root);
        let data = resolved.as_deref().unwrap_or(root);
        match sta_vfs::mods::list_mods(data) {
            Ok((mods, notes)) => {
                let entries = mods.iter().map(|m| {
                    let mut entry = ModEntry::from(m);
                    match sta_vfs::mod_chain_info(data, &m.folder) {
                        Ok(chain) => entry.standalone |= chain.first().is_some_and(|top| top.standalone),
                        Err(error) => entry.blocked = Some(error.to_string()),
                    }
                    entry
                }).collect();
                (entries, notes)
            }
            Err(e) => (Vec::new(), vec![e.to_string()]),
        }
    }

    /// Made-up content, two maps (two and four seats) and two mods, for a
    /// front end with nothing mounted: tests and the frame run.
    pub fn fake() -> ScreenData {
        let two = sta_content::fake::two_bases();
        let mut four = two.clone();
        four.name = "fx_four_corners".into();
        four.label = Some("Four Corners".into());
        four.starts = [(-4000, -4000), (4000, -4000), (4000, 4000), (-4000, 4000)]
            .iter()
            .enumerate()
            .map(|(i, &(x, z))| StartPos {
                slot: i as u8,
                pos: SimVec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) },
                heading: (Fixed::ONE, Fixed::ZERO),
            })
            .collect();
        let m = |folder: &str, name: &str, desc: &str, parent: Option<&str>| ModEntry {
            folder: folder.into(),
            name: name.into(),
            description: desc.into(),
            authors: vec!["Fake Author".into()],
            version: Some("1.0".into()),
            parent: parent.map(str::to_owned),
            standalone: parent.is_none(),
            asset_version: Some(50000),
            website: None,
            screenshot: None,
            icon: None,
            blocked: None,
        };
        ScreenData {
            base_name: Some("Fake Install".into()),
            base_version: None,
            content: Arc::new(sta_content::fake::db()),
            races: Arc::new(sta_content::Races::default()),
            colours: TeamColours::default(),
            show_officer_limit: true,
            show_warp: true,
            show_map_depth: true,
            cinematic_window: true,
            single_player: true,
            maps: vec![MapEntry::new(two), MapEntry::new(four)],
            mods: vec![m("fx_balance", "Balance Pack", "Rebalances every ship.", None), m("fx_ships", "Extra Ships", "Adds a cruiser.", Some("fx_balance"))],
        }
    }

    /// Version string from the mounted install's `info.ini` (`[mod] Version`).
    pub fn version_in(vfs: &sta_vfs::Vfs) -> Option<String> {
        let bytes = vfs.read("info.ini")?.ok()?;
        sta_vfs::mods::Ini::parse(&sta_vfs::text::decode_text(&bytes))
            .get("mod", "Version")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    }
}

/// Who plays a seat in game setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatControl {
    /// This machine's player; one seat only.
    Human,
    Easy,
    /// The existing skirmish controller is the medium preset.
    Computer,
    Hard,
    /// An occupied seat reserved for the local MCP client.
    Mcp,
    /// Nobody: the seat exists and never sends a command.
    Idle,
}

impl SeatControl {
    pub fn choices(observing: bool) -> &'static [Self] {
        const ALL: &[SeatControl] = &[SeatControl::Human, SeatControl::Easy, SeatControl::Computer, SeatControl::Hard, SeatControl::Mcp, SeatControl::Idle];
        if observing { &ALL[1..] } else { ALL }
    }

    pub fn label(self, strings: Option<&Strings>) -> String {
        let (key, fallback) = match self {
            SeatControl::Human => ("GUI_PLAYER", "Player"),
            SeatControl::Easy => ("Computer Easy", "AI Easy"),
            SeatControl::Computer => ("Computer Medium", "AI Medium"),
            SeatControl::Hard => ("Computer Hard", "AI Hard"),
            SeatControl::Mcp => return tr("MCP"),
            SeatControl::Idle => return tr("Idle"),
        };
        strings.and_then(|strings| strings.native_text(key)).filter(|text| !text.trim().is_empty())
            .map_or_else(|| tr(fallback), str::to_owned)
    }

    pub fn control(self) -> Control {
        match self {
            SeatControl::Human => Control::Human,
            SeatControl::Easy => Control::Ai(sta_ai::SKIRMISH_EASY.into()),
            SeatControl::Computer => Control::Ai(SKIRMISH_AI.into()),
            SeatControl::Hard => Control::Ai(sta_ai::SKIRMISH_HARD.into()),
            SeatControl::Mcp | SeatControl::Idle => Control::Idle,
        }
    }

    fn of(c: &Control) -> SeatControl {
        match c {
            Control::Human => SeatControl::Human,
            Control::Idle => SeatControl::Idle,
            Control::Ai(name) if name == sta_ai::SKIRMISH_EASY => SeatControl::Easy,
            Control::Ai(name) if name == sta_ai::SKIRMISH_HARD => SeatControl::Hard,
            // A remote seat is a lobby's; Instant Action has none.
            _ => SeatControl::Computer,
        }
    }
}

/// One start slot's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub control: SeatControl,
    pub race: String,
    /// Team number from 0.
    pub team: u8,
}

/// Which visibility layers Instant Action starts with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SetupFog {
    #[default]
    Both,
    FogOnly,
    Neither,
    ShroudOnly,
}

impl SetupFog {
    pub fn next(self) -> Self {
        match self {
            Self::Both => Self::FogOnly,
            Self::FogOnly => Self::ShroudOnly,
            Self::ShroudOnly => Self::Neither,
            Self::Neither => Self::Both,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Both => "Shroud On, Fog On",
            Self::FogOnly => "Shroud Off, Fog On",
            Self::Neither => "Shroud Off, Fog Off",
            Self::ShroudOnly => "Shroud On, Fog Off",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::FogOnly => "fog",
            Self::Neither => "none",
            Self::ShroudOnly => "shroud",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Both, Self::FogOnly, Self::Neither, Self::ShroudOnly].into_iter().find(|mode| mode.key() == key)
    }

    /// Flags that lift the fog, then the shroud.
    pub fn lifted(self) -> (bool, bool) {
        (matches!(self, Self::Neither | Self::ShroudOnly), matches!(self, Self::Neither | Self::FogOnly))
    }
}

/// Which start positions the setup minimap labels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SetupStartMarkers {
    #[default]
    All,
    Available,
    Allies,
    None,
}

impl SetupStartMarkers {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Show All",
            Self::Available => "Show Available",
            Self::Allies => "Show Allies",
            Self::None => "Show None",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Available => "available",
            Self::Allies => "allies",
            Self::None => "none",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Self::All, Self::Available, Self::Allies, Self::None].into_iter().find(|mode| mode.key() == key)
    }
}

/// Game setup's choices so far; [`SetupDraft::to_setup`] makes the
/// [`GameSetup`] a match starts from, [`SetupDraft::from_setup`] reads one back.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct SetupDraft {
    /// Index into [`ScreenData::maps`].
    pub map: usize,
    pub seed: u64,
    pub seats: Vec<Seat>,
    pub options: GameOptions,
    pub speed: MatchSpeed,
    pub observing: bool,
    pub fog: SetupFog,
    pub random_placement: bool,
    pub preview_visible: bool,
    pub start_markers: SetupStartMarkers,
    /// Pick from the mounted multiplayer palette, or use the seat default.
    pub colour: Option<usize>,
    pub(crate) return_row: usize,
    pub(crate) advanced_backup: Option<(GameOptions, MatchSpeed)>,
}

impl SetupDraft {
    /// The first map, seat 0 the player, the others computers, every seat its
    /// own team, with Random side until each match resolves it.
    pub fn new(data: &ScreenData) -> SetupDraft {
        let mut d = SetupDraft { map: 0, seed: 1, seats: Vec::new(), options: GameOptions::default(), speed: MatchSpeed::Normal, observing: false, fog: SetupFog::default(), random_placement: false, preview_visible: true, start_markers: SetupStartMarkers::All, colour: None, return_row: 0, advanced_backup: None };
        d.options.armada_one_start = crate::frontend::a1_start::initial(&data.content);
        d.set_map(data, 0);
        d
    }

    /// Choose a map: the seats keep their choices as far as the new map has
    /// start slots, new ones are computers.
    pub fn set_map(&mut self, data: &ScreenData, map: usize) {
        self.map = map.min(data.maps.len().saturating_sub(1));
        if self.options.officer_limit as usize >= data.content.rules().officer_limits.len() {
            self.options.officer_limit = 0;
        }
        let slots = data.maps.get(self.map).map_or(0, MapEntry::slots);
        if self.colour.is_some_and(|choice| choice >= data.colours.swatches().len()) {
            self.colour = None;
        }
        self.seats.truncate(slots);
        self.return_row = self.return_row.min(slots.saturating_sub(1));
        while self.seats.len() < slots {
            let i = self.seats.len();
            self.seats.push(Seat {
                control: SeatControl::Computer,
                race: RANDOM_SIDE.to_owned(),
                team: i as u8,
            });
        }
        if data.maps.get(self.map).is_some_and(|map| matches!(map.def.objective, sta_content::MapObjective::Assault { .. })) {
            self.random_placement = false;
        }
        let races = data.races_for_map(self.map);
        // A map change may also release a locked alias into an ordinary skirmish.
        for seat in &mut self.seats {
            seat.team %= slots as u8;
            if !seat.race.is_empty() && !races.iter().any(|race| race.eq_ignore_ascii_case(&seat.race)) {
                seat.race = RANDOM_SIDE.to_owned();
            }
        }
        if let Some(map) = data.maps.get(self.map) {
            let locks: Vec<_> = self.row_slots(map, false).iter().map(|slot| map.def.assault_start(slot.0)).collect();
            for (seat, lock) in self.seats.iter_mut().zip(locks) {
                if let Some(lock) = lock {
                    if let Some(team) = lock.team { seat.team = team; }
                    if let Some(race) = &lock.race { seat.race.clone_from(race); }
                }
            }
        }
        if !self.observing && !self.seats.iter().any(|s| s.control == SeatControl::Human)
            && let Some(seat) = self.seats.get_mut(self.return_row)
        {
            seat.control = SeatControl::Human;
        }
    }

    /// Change the local role independently of the map's participant count.
    pub fn set_observing(&mut self, observing: bool) {
        if self.observing == observing {
            return;
        }
        self.observing = observing;
        if observing {
            if let Some((row, seat)) = self.seats.iter_mut().enumerate().find(|(_, s)| s.control == SeatControl::Human) {
                self.return_row = row;
                seat.control = SeatControl::Computer;
            }
        } else {
            let row = self.return_row.min(self.seats.len().saturating_sub(1));
            self.select_control(row, SeatControl::Human);
        }
    }

    fn local_row(&self) -> Option<usize> {
        if self.observing {
            return None;
        }
        self.seats.iter().position(|seat| seat.control == SeatControl::Human)
    }

    pub fn observer_row(&self) -> Option<usize> {
        (self.observing && self.return_row < self.seats.len()).then_some(self.return_row)
    }

    // In Observer the same colour controls the computer occupying the former local row.
    fn colour_row(&self) -> Option<usize> {
        self.local_row().or_else(|| self.observer_row())
    }

    pub fn colour_enabled(&self) -> bool {
        self.colour_row().is_some()
    }

    pub fn show_start_marker(&self, row: usize) -> bool {
        let Some(seat) = self.seats.get(row) else { return false };
        let available = seat.control == SeatControl::Idle;
        let local = self.local_row();
        match self.start_markers {
            SetupStartMarkers::All => true,
            SetupStartMarkers::None => false,
            SetupStartMarkers::Available => available || local == Some(row),
            SetupStartMarkers::Allies => available || local.is_some_and(|local| self.seats[local].team == seat.team),
        }
    }

    pub fn cycle_start_markers(&mut self) {
        use SetupStartMarkers::*;
        self.start_markers = match (self.random_placement, self.start_markers) {
            (true, All) => None,
            (false, All) => Available,
            (false, Available) => Allies,
            _ => All,
        };
    }

    pub fn toggle_placement(&mut self) {
        self.random_placement = !self.random_placement;
        self.start_markers = SetupStartMarkers::All;
    }

    pub fn pick_colour(&mut self, data: &ScreenData, choice: usize) {
        if self.colour_enabled() && choice < data.colours.swatches().len() {
            self.colour = Some(choice);
        }
    }

    /// The default swatch is the actual marked colour of the local start.
    pub fn active_swatch(&self, data: &ScreenData) -> Option<usize> {
        let row = self.colour_row()?;
        let colour = data.colours.owner_colour(PlayerId(data.maps.get(self.map)?.playable_starts().get(row)?.slot));
        let swatches = data.colours.swatches();
        self.colour.filter(|&index| index < swatches.len()).or_else(|| swatches.iter().position(|&swatch| Some(swatch) == colour))
    }

    pub fn effective_colours(&self, data: &ScreenData) -> TeamColours {
        if let Some(choice) = self.colour
            && let Some(&colour) = data.colours.swatches().get(choice)
            && let Some(row) = self.colour_row()
            && let Some(map) = data.maps.get(self.map)
        {
            let players: Vec<_> = map.playable_starts().iter().map(|start| PlayerId(start.slot)).collect();
            if let Some(&local) = players.get(row) {
                return data.colours.with_local_colour(local, colour, &players);
            }
        }
        data.colours.clone()
    }

    /// Keep each row's colour when its assigned start changes for the match.
    pub fn launch_colours(&self, data: &ScreenData) -> Option<TeamColours> {
        if !self.random_placement && self.colour.is_none() {
            return None;
        }
        let colours = self.effective_colours(data);
        if self.random_placement {
            let map = data.maps.get(self.map)?;
            return Some(colours.remap_players(&self.row_slots(map, false), &self.row_slots(map, true)));
        }
        Some(colours)
    }

    fn row_slots(&self, map: &MapEntry, random: bool) -> Vec<PlayerId> {
        let mut slots: Vec<_> = map.playable_starts().iter().map(|start| PlayerId(start.slot)).collect();
        if random {
            let mut seed = self.seed ^ 0x628e_c4ad_e897_a6d3;
            for end in (1..slots.len()).rev() {
                seed = splitmix64(seed);
                slots.swap(end, (seed % (end as u64 + 1)) as usize);
            }
        }
        slots
    }

    pub fn select_control(&mut self, row: usize, control: SeatControl) {
        let Some(old) = self.seats.get(row).map(|s| s.control) else { return };
        if old == control || (self.observing && control == SeatControl::Human) {
            return;
        }
        if old == SeatControl::Human {
            let other = (1..self.seats.len()).map(|offset| (row + offset) % self.seats.len())
                .find(|&index| self.seats[index].control != SeatControl::Mcp)
                .unwrap_or((row + 1) % self.seats.len());
            if other == row {
                return;
            }
            self.seats[other].control = SeatControl::Human;
            self.return_row = other;
        } else if control == SeatControl::Human {
            for s in &mut self.seats {
                if s.control == SeatControl::Human {
                    s.control = SeatControl::Computer;
                }
            }
            self.return_row = row;
        }
        if control == SeatControl::Mcp {
            for seat in &mut self.seats {
                if seat.control == SeatControl::Mcp {
                    seat.control = SeatControl::Computer;
                }
            }
        }
        self.seats[row].control = control;
    }

    pub fn cycle_control(&mut self, row: usize) {
        let Some(seat) = self.seats.get(row) else { return };
        let choices = SeatControl::choices(self.observing);
        let next = choices.iter().position(|&choice| choice == seat.control).map_or(0, |i| (i + 1) % choices.len());
        self.select_control(row, choices[next]);
    }

    /// The same start assignment used by `to_setup`, including random placement.
    pub(crate) fn mcp_player(&self, data: &ScreenData) -> Option<PlayerId> {
        let row = self.seats.iter().position(|s| s.control == SeatControl::Mcp)?;
        self.row_slots(data.maps.get(self.map)?, self.random_placement).get(row).copied()
    }

    pub(crate) fn assault_lock<'a>(&self, data: &'a ScreenData, row: usize) -> Option<&'a sta_content::AssaultStart> {
        let map = data.maps.get(self.map)?;
        let slot = self.row_slots(map, false).get(row).copied()?;
        map.def.assault_start(slot.0)
    }

    pub fn cycle_race(&mut self, data: &ScreenData, row: usize) {
        if self.assault_lock(data, row).is_some_and(|lock| lock.race.is_some()) { return; }
        let races = data.races();
        let Some(seat) = self.seats.get_mut(row) else { return };
        if let Some(i) = races.iter().position(|r| *r == seat.race) {
            seat.race = races.get(i + 1).map_or_else(|| RANDOM_SIDE.to_owned(), String::clone);
        } else if let Some(r) = races.first() {
            seat.race = r.clone();
        }
    }

    /// The first chosen side that the map's game type bars, which blocks the launch.
    pub fn barred_race(&self, data: &ScreenData) -> Option<&str> {
        let objective = &data.maps.get(self.map)?.def.objective;
        self.seats.iter().map(|seat| seat.race.as_str())
            .find(|race| *race != RANDOM_SIDE && !data.races.can_play_objective(race, objective))
    }

    pub fn choose_team(&mut self, row: usize, index: usize) {
        let count = self.seats.len();
        let Some(control) = self.seats.get(row).map(|seat| seat.control) else { return };
        if index < count {
            if self.observer_row() == Some(row) {
                self.set_observing(false);
            }
            self.seats[row].team = index as u8;
        } else if index == count && control == SeatControl::Human {
            self.set_observing(true);
        }
    }

    pub fn cycle_team(&mut self, row: usize) {
        let Some(seat) = self.seats.get(row) else { return };
        let choices = self.seats.len() + usize::from(seat.control == SeatControl::Human);
        let index = if self.observer_row() == Some(row) { 0 } else { (usize::from(seat.team) + 1) % choices };
        self.choose_team(row, index);
    }

    /// Resolve random choices against the match seed and the map's authored starts.
    pub fn to_setup(&self, data: &ScreenData) -> Option<GameSetup> {
        let map = data.maps.get(self.map)?;
        let assault = matches!(map.def.objective, sta_content::MapObjective::Assault { .. });
        let starts = self.row_slots(map, self.random_placement && !assault);
        let races = data.races_for_map(self.map);
        let human_count = self.seats.iter().filter(|s| s.control == SeatControl::Human).count();
        if starts.len() < 2 || starts.len() != self.seats.len() || human_count != usize::from(!self.observing)
            || races.is_empty() || self.seats.iter().enumerate().any(|(row, s)| {
                s.race != RANDOM_SIDE && data.seat_race(self.map, row, &s.race, &races).is_none()
            })
        {
            return None;
        }
        let mut players: Vec<_> = self.seats.iter().zip(starts).enumerate().map(|(row, (seat, id))| {
            let race = if seat.race == RANDOM_SIDE {
                let roll = splitmix64(self.seed ^ 0xa1cc_5d20_abca_5197 ^ row as u64);
                races[(roll % races.len() as u64) as usize].clone()
            } else {
                seat.race.clone()
            };
            let lock = map.def.assault_start(id.0);
            let team = lock.and_then(|lock| lock.team).unwrap_or(seat.team);
            let race = lock.and_then(|lock| lock.race.as_ref()).cloned().unwrap_or(race);
            PlayerSetup { id, team: TeamId(team), race, control: seat.control.control() }
        }).collect();
        players.sort_by_key(|player| player.id);
        let mut options = self.options.clone();
        options.all_nodes_seen = self.fog == SetupFog::Neither;
        Some(GameSetup {
            seed: self.seed,
            map: map.def.clone(),
            content: data.content.clone(),
            players,
            options,
        })
    }

    /// The draft a setup came from; `None` when its map is not in the list.
    pub fn from_setup(setup: &GameSetup, data: &ScreenData) -> Option<SetupDraft> {
        let map = data.maps.iter().position(|m| m.def.name == setup.map.name)?;
        let starts = data.maps[map].playable_starts();
        let seats = starts.iter().map(|start| {
            let p = setup.players.iter().find(|p| p.id.0 == start.slot)?;
            Some(Seat { control: SeatControl::of(&p.control), race: p.race.clone(), team: p.team.0 })
        }).collect::<Option<Vec<_>>>()?;
        let human = seats.iter().position(|s| s.control == SeatControl::Human);
        Some(SetupDraft {
            map,
            seed: setup.seed,
            seats,
            options: setup.options.clone(),
            speed: MatchSpeed::Normal,
            observing: human.is_none(),
            fog: SetupFog::default(),
            random_placement: false,
            preview_visible: true,
            start_markers: SetupStartMarkers::All,
            colour: None,
            return_row: human.unwrap_or_default(),
            advanced_backup: None,
        })
    }
}

/// The mod the player chose on the mod select screen (`None`: the base game).
/// Mounting it is the host's: it reads [`ModChosen`](super::ModChosen).
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectedMod(pub Option<String>);

/// The mod whose content is mounted, updated by the host only after a successful mount.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveMod(pub Option<String>);

/// Which row a list screen has picked, before the player confirms.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct Browse {
    /// Map select: index into [`ScreenData::maps`].
    pub map: usize,
    pub(crate) lobby_maps: bool,
    /// Mod select: 0 is the base game, `n` is `mods[n - 1]`.
    pub mod_row: usize,
    pub mod_no_intro: bool,
    pub mod_no_ai: bool,
}

/// Options selected at the launch of the current mod.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ModLaunchOptions {
    pub no_intro: bool,
    pub no_ai: bool,
}
