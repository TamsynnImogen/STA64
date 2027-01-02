//! The debrief is a client record of authoritative simulation events and views.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sta_assets::cfg_h::CfgH;
use sta_content::admirals_log::individual::{BuildRow, BuildSort, ShipClass, filter_shows, sort_rows};
use sta_content::def::LogOrigin;
use sta_content::{ContentDb, ContentKey, RaceLogLabels};
use sta_core::{EntityId, TeamId};
use sta_sim::craft_names::CraftName;
use sta_sim::event::{Departure, Removal, SimEvent};
use sta_sim::present::{Arg, Presentation};
use sta_sim::replay::Replay;
use sta_sim::view::{RefitRecord, Relation, UnitFlags, UnitView};
use sta_sim::world::EntityKind;
use sta_sim::{Fixed, PlayerId, WorldView};

use crate::shared::craft_names;
use crate::ui::SEPARATOR;

use super::rules::LogRules;
use super::scoring::{Counts, Facts, Score, Totals, Weights, score};

const HISTORY_LIMIT: usize = 512;
/// Colonisation points kept per seat for the Timeline.
const COLONY_LIMIT: usize = 256;
/// Seconds between two strength snapshots when `RTS_CFG.h` has no `cfgTIMELINE_FREQ` (read from the
/// executable, static).
const TIMELINE_FREQ_BUILTIN: f32 = 2.0;
/// Snapshots kept: when one more would pass this, every second snapshot is kept (the first stays) and
/// the interval doubles, so the whole match is always covered (read from the executable, static).
const SNAPSHOT_LIMIT: usize = 1219;
/// The `RTS_CFG.h` entry of the snapshot frequency (a lookup name; read from the executable, static).
const TIMELINE_FREQ_KEY: &str = "cfgTIMELINE_FREQ";
/// Ship records kept; the oldest ended ones go first.
const SHIP_LIMIT: usize = 1024;
const BATTLE_LIMIT: usize = 256;
/// A battle ends when its place has seen no new fighter and no loss for longer than this (read from the executable,
/// static).
const BATTLE_QUIET_TICKS: u64 = sta_core::TICK_HZ as u64 * 300;
/// A hit is passed over while the last one taken in for the same target is no older than this (read from the executable,
/// static).
const HIT_PAUSE_TICKS: u64 = sta_core::TICK_HZ as u64 * 300;
/// The race whose boarders assimilate what they take (a lookup name the engine compares case-insensitively; read from
/// the executable, static).
const ASSIMILATING_RACE: &str = "borg";
/// The string-table keys a Ships entry's commissioned and recycled lines use when the race ODF
/// names none (lookup names; read from the executable, static).
pub(super) const DEFAULT_CREATION_LABEL: &str = "ADM_COMMISSIONED";
pub(super) const DEFAULT_RECYCLED_LABEL: &str = "ADM_DECOMMISSIONED";
/// A race's label key is read up to this many characters (read from the executable, static).
const LABEL_KEY_CHARS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Score,
    Military,
    Economy,
    Timeline,
    Battles,
    Ships,
    Build,
    Tally,
}

impl Tab {
    pub(super) const ALL: [Self; 8] = [Self::Score, Self::Military, Self::Economy, Self::Timeline, Self::Battles, Self::Ships, Self::Build, Self::Tally];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Score => "Score",
            Self::Military => "Military",
            Self::Economy => "Economy",
            Self::Timeline => "Timeline",
            Self::Battles => "Battles",
            Self::Ships => "Ships",
            Self::Build => "Build",
            Self::Tally => "Tally",
        }
    }
}

/// A map as a list of its pairs: JSON takes only text for a key.
mod pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<K: Serialize, V: Serialize, S: Serializer>(map: &BTreeMap<K, V>, to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(map)
    }

    pub(super) fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<K, V>, D::Error> {
        Ok(Vec::<(K, V)>::deserialize(from)?.into_iter().collect())
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Tally {
    built: u32,
    lost: u32,
    killed: u32,
    active: u32,
    /// When the first of this class was built (class tallies only).
    first: Option<u64>,
    /// Enemy ships this class destroyed (class tallies only).
    kills: u32,
    /// Ships of this class lost to an enemy (class tallies only).
    destroyed: u32,
}

/// How a recorded ship ended.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Fate {
    /// Exploded, with the seat that destroyed it when an enemy did.
    Destroyed(Option<PlayerId>),
    /// Retired by a decommission order.
    Recycled,
    /// The engine itself turned it into another ship (or two), or joined it with others.
    Became(LogOrigin),
    /// Boarders took it, or assimilated it ([`LogOrigin::Taken`], [`LogOrigin::Assimilated`]), for this seat.
    Taken(PlayerId, LogOrigin),
    /// An unowned scavenger brought it home.
    Salvaged,
    /// Taken out by a script or a construction site's end.
    Gone,
}

/// An entry of the Ships screen: the craft that opened it, and how many times that craft had changed sides by then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct EntryId {
    ship: EntityId,
    turn: u32,
}

impl EntryId {
    fn first(ship: EntityId) -> Self {
        Self { ship, turn: 0 }
    }
}

/// One ship or station of the log's Ships screen.
#[derive(Serialize, Deserialize)]
struct Ship {
    owner: PlayerId,
    /// The class the entry was opened with. A later craft that goes on under it does not change it, and
    /// its losses and kills count for this class (read from the executables and the hooks, static).
    def: ContentKey,
    /// The ship's own name, empty when it has none.
    name: String,
    class: ShipClass,
    /// Built in the match (the others stood in the world when the log began).
    built: bool,
    /// How it came about; `Built` for the ones that stood in the world.
    origin: LogOrigin,
    born: u64,
    end: Option<(u64, Fate)>,
    /// The craft that destroyed it. A log saved before this was kept has none.
    #[serde(default)]
    killer: Option<Killer>,
}

/// The craft that destroyed a recorded ship, as the log knew it then.
#[derive(Clone, Serialize, Deserialize)]
struct Killer {
    /// Its own name, empty when it has none.
    name: String,
    def: ContentKey,
    owner: PlayerId,
}

/// A live ship and the entry it goes by.
#[derive(Serialize, Deserialize)]
struct Holder {
    entry: EntryId,
    /// The name the ship had when the log last looked; `None` before the first look.
    seen: Option<OwnName>,
}

impl Holder {
    fn of(entry: EntryId) -> Self {
        Self { entry, seen: None }
    }
}

/// What a ship is called.
#[derive(PartialEq, Serialize, Deserialize)]
enum OwnName {
    Unnamed,
    /// Drawn from its class's list.
    Drawn(CraftName),
    /// Held as text.
    Given(String),
}

/// A battle: fighting at one place without a long pause.
#[derive(Serialize, Deserialize)]
struct Battle {
    start: u64,
    /// The last new fighter or loss at the place.
    last: u64,
    open: bool,
    /// The planet it is fought at, `NONE` on a map without planets.
    marker: EntityId,
    fighters: BTreeSet<EntityId>,
    /// The seats of the fighters.
    involved: BTreeSet<PlayerId>,
    /// Fighters destroyed or taken while it lasted, per seat.
    #[serde(with = "pairs")]
    lost: BTreeMap<PlayerId, u32>,
}

#[derive(Default, Serialize, Deserialize)]
struct Seat {
    name: String,
    fleet: [Tally; 2],
    #[serde(with = "pairs")]
    classes: BTreeMap<ContentKey, Tally>,
    team: TeamId,
    race: String,
    /// Resources delivered to a station per slot (the log's "gathered").
    gathered: [f32; 4],
    /// Build costs paid when a job started per slot (INTERIM: the original's own "spent" events are
    /// not mapped yet, see TODO.md).
    spent: [f32; 4],
    /// Research pods created (the science column).
    pods: f32,
    colonized: u32,
    colonies_lost: u32,
    /// Highest live ship count and station count sampled.
    peak: [u32; 2],
    planets: u32,
    planets_peak: u32,
    eliminated: bool,
    winner: bool,
    /// Per opposing seat: ships this seat destroyed of it, and lost to it.
    #[serde(with = "pairs")]
    versus: BTreeMap<PlayerId, (u32, u32)>,
    /// When this seat colonised a planet.
    colony_ticks: VecDeque<u64>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum EntryKind { Build, Loss, Colony }

#[derive(Serialize, Deserialize)]
struct Entry {
    tick: u64,
    owner: PlayerId,
    attacker: Option<PlayerId>,
    def: ContentKey,
    kind: EntryKind,
}

pub(super) type Row = (String, String);

pub(super) struct Report {
    pub(super) title: String,
    pub(super) result: Option<&'static str>,
    pub(super) local: PlayerId,
    /// A campaign mission: the player buttons then say how each side stands to the player.
    pub(super) campaign: bool,
    pub(super) tick: u64,
    from_tick: u64,
    players: BTreeMap<PlayerId, Seat>,
    /// How the local player stands to each other seat, as the last world looked at had it.
    relations: BTreeMap<PlayerId, Relation>,
    weights: Weights,
    /// The seats' Score screen figures, built when the log opens (the engine builds them at dialog
    /// start); `None` until then.
    built: Option<BTreeMap<PlayerId, Score>>,
    history: VecDeque<Entry>,
    next_sample: u64,
    /// Ticks between two strength snapshots now, and as the config sets them.
    sample_ticks: u64,
    base_sample_ticks: u64,
    /// Each snapshot's tick and every seat's strength (in seat order): the summed raw build cost of
    /// its craft and stations.
    snapshots: Vec<(u64, Vec<u64>)>,
    names: BTreeMap<ContentKey, String>,
    /// Each unit definition's base ODF name, which the Ships screen looks its picture up by.
    bases: BTreeMap<ContentKey, String>,
    /// Each unit definition's ship class, which the Tally screen has a row for.
    words: BTreeMap<ContentKey, ShipClass>,
    ships: BTreeMap<EntryId, Ship>,
    /// Every live ship or station the log knows. Two ships share an entry when a replacement weapon
    /// keeps its owner and does not register the result.
    holders: BTreeMap<EntityId, Holder>,
    /// Ships a mission script took out of the log (`RemoveFromAdLog`) and did not put back: the log opens no
    /// entry for them again.
    struck: BTreeSet<EntityId>,
    /// The newest of the simulation's replacement rows the log has taken in ([`WorldView::refit_log`],
    /// ascending by the new craft).
    last_row: EntityId,
    battles: Vec<Battle>,
    /// When the last hit on each craft was taken in.
    hits: BTreeMap<EntityId, u64>,
    /// The race ODFs' Ships screen label keys, by race name.
    labels: BTreeMap<String, RaceLogLabels>,
    resources: [String; 4],
}

/// What a save keeps of a log. The rest comes from the content and the match's setup.
#[derive(Deserialize)]
struct SavedReport {
    tick: u64,
    from_tick: u64,
    #[serde(with = "pairs")]
    players: BTreeMap<PlayerId, Seat>,
    history: VecDeque<Entry>,
    next_sample: u64,
    sample_ticks: u64,
    snapshots: Vec<(u64, Vec<u64>)>,
    #[serde(with = "pairs")]
    ships: BTreeMap<EntryId, Ship>,
    #[serde(with = "pairs")]
    holders: BTreeMap<EntityId, Holder>,
    /// A log saved before this was kept has none.
    #[serde(default)]
    struck: BTreeSet<EntityId>,
    last_row: EntityId,
    battles: Vec<Battle>,
    #[serde(with = "pairs")]
    hits: BTreeMap<EntityId, u64>,
}

/// A log as a save keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedLog(Value);

impl SavedLog {
    /// `None` for a value that is no log.
    pub fn read(value: &Value) -> Option<Self> {
        SavedReport::deserialize(value).ok().map(|_| Self(value.clone()))
    }

    pub fn json(&self) -> &Value {
        &self.0
    }
}

/// The Timeline screen's records.
pub(super) struct Timeline {
    pub seats: Vec<PlayerId>,
    /// Per snapshot, oldest first, each seat's strength in `seats` order.
    pub snapshots: Vec<Vec<u64>>,
    /// Each snapshot's tick.
    pub ticks: Vec<u64>,
    /// Per seat, in `seats` order: when it colonised a planet and when it took part in a battle.
    pub colonies: Vec<Vec<u64>>,
    pub battles: Vec<Vec<u64>>,
}

/// Ticks between two strength snapshots: `cfgTIMELINE_FREQ` is the seconds between them (read from
/// the executable, static). The engine has no guard for a value that is not positive (it snapshots
/// every step); STA64 keeps the engine's own default for such a value and for a missing entry (STA64's
/// own rule, N).
fn sample_ticks(cfg: Option<&CfgH>) -> u64 {
    let freq = cfg.and_then(|c| super::scoring::number(c, TIMELINE_FREQ_KEY))
        .filter(|f| f.is_finite() && *f > 0.0).unwrap_or(TIMELINE_FREQ_BUILTIN);
    ((f64::from(sta_core::TICK_HZ) * f64::from(freq)).round() as u64).max(1)
}

/// A Ships screen entry, with what its text lines need.
pub(super) struct ShipEntry {
    /// The unit's base ODF name.
    pub base: String,
    /// The ship's own name, empty when it has none.
    pub name: String,
    /// The class as its ODF names it: a string-table key or the text itself.
    pub class: String,
    pub built: bool,
    pub origin: LogOrigin,
    pub born: u64,
    pub end: Option<(u64, ShipEnd)>,
    /// The race's label keys for the commissioned and the recycled line.
    pub creation_key: String,
    pub recycled_key: String,
}

/// The craft that destroyed a ship, for the lines that end its entry.
pub(super) struct Destroyer {
    /// Its own name, empty when it has none.
    pub name: String,
    /// Its class as its ODF names it: a string-table key or the text itself.
    pub class: String,
    /// The name of its side.
    pub side: String,
}

/// What a player button's second line says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SecondLine {
    /// The team label and the seat's team number, counted from one.
    Team(u32),
    /// How the local player stands to the seat; `None` when the local player has no seat.
    Standing(Option<Relation>),
}

pub(super) enum ShipEnd {
    /// Destroyed, by the craft named when the log has one.
    Destroyed(Option<Destroyer>),
    Recycled,
    /// Turned into, joined to or split into other ships.
    Became(LogOrigin),
    /// Taken or assimilated, by the named seat.
    Taken(String, LogOrigin),
    Salvaged,
    Gone,
}

/// The string-table key of a change of class, and STA64's own word where the install has no such text.
/// The engine uses the same one for the ship before and the ship after (lookup names; read from the
/// executables, static). `None` for the origins that are no change of class.
pub(super) fn change_label(how: LogOrigin) -> Option<(&'static str, &'static str)> {
    match how {
        LogOrigin::Evolved => Some(("ADM_EVOLVED", "Transformed")),
        LogOrigin::Fused => Some(("ADM_REJOINED", "Joined")),
        LogOrigin::Separated => Some(("ADM_SEPARATED", "Split up")),
        LogOrigin::Built | LogOrigin::Taken | LogOrigin::Assimilated => None,
    }
}

/// The string-table key of the line that ends the entry of a ship boarders took, and STA64's own word where the install has
/// no such text (lookup names; read from the executable, static).
pub(super) fn taken_label(how: LogOrigin) -> (&'static str, &'static str) {
    match how {
        LogOrigin::Assimilated => ("ADM_ASSIM_BY", "Assimilated by"),
        LogOrigin::Built | LogOrigin::Evolved | LogOrigin::Fused | LogOrigin::Separated | LogOrigin::Taken => ("ADM_TAKEN_BY", "Captured by"),
    }
}

/// The same of a derelict a scavenger brought home (lookup name; read from the executable, static).
pub(super) const SALVAGED_LABEL: (&str, &str) = ("ADM_SALVAGED", "Towed away");

impl ShipEntry {
    /// Whether a line says how the ship came. The engine writes none for one that was taken or
    /// assimilated: the line that ended its entry on the other side says it (read from the
    /// executables, static).
    pub(super) fn says_origin(&self) -> bool {
        !matches!(self.origin, LogOrigin::Taken | LogOrigin::Assimilated)
    }

    /// The entry's text lines: the names, how it came, and how it ended (a ship that was removed or
    /// replaced without a trace has no line for that; the craft that destroyed it takes a second line).
    pub(super) fn line_count(&self) -> usize {
        let end = match self.end {
            None | Some((_, ShipEnd::Gone)) => 0,
            Some((_, ShipEnd::Destroyed(Some(_)))) => 2,
            Some(_) => 1,
        };
        1 + usize::from(self.says_origin()) + end
    }
}

/// One Battles screen row.
pub(super) struct BattleRow {
    pub number: usize,
    pub start: u64,
    pub own: u32,
    pub allied: u32,
    pub enemy: u32,
}

/// One Tally screen row: a ship class, not a unit type (read from the executable, static).
pub(super) struct TallyRow {
    /// The class's string-table key.
    pub class: String,
    pub built: u32,
    pub lost: u32,
    pub kills: u32,
    pub destroyed: u32,
}

/// The Tally screen's effectiveness texts.
pub(super) struct Effectiveness {
    /// Kills as a percentage of kills plus losses.
    pub rating: Option<u32>,
    pub most: Option<String>,
    pub least: Option<String>,
    /// Per opposing seat: its name, ships destroyed of it, ships lost to it.
    pub versus: Vec<(String, u32, u32)>,
}

/// Ships (0) or stations (1). A Roots producer with a build hardpoint is a ship
/// (`UnitDef::roots_yard_as_ship`).
fn bucket(db: &ContentDb, def: ContentKey) -> Option<usize> {
    let def = db.unit(def)?;
    match EntityKind::of_def(def) {
        EntityKind::Craft => Some(0),
        EntityKind::Station if def.roots_yard_as_ship(db.profile()) => Some(0),
        EntityKind::Station => Some(1),
        _ => None,
    }
}

/// The simulation's row of the craft `id`, if it took another's place.
fn row_of(view: &WorldView, id: EntityId) -> Option<&RefitRecord> {
    view.refit_log.binary_search_by_key(&id, |row| row.vessel).ok().map(|i| &view.refit_log[i])
}

fn newest_row(view: &WorldView) -> EntityId {
    view.refit_log.last().map_or(EntityId::NONE, |row| row.vessel)
}

/// Whether the seats fight each other.
fn hostile(world: &WorldView, a: PlayerId, b: PlayerId) -> bool {
    let seat = |id| world.players.iter().find(|p| p.id == id);
    a != b && seat(a).zip(seat(b)).is_some_and(|(a, b)| {
        a.team != b.team && !b.relations.iter().any(|&(id, relation)| id == a.id && relation == sta_sim::view::Relation::Ally)
    })
}

/// Where a battle around `at` is entered: at the nearest planet, however far, or for the whole map when it has none (read
/// from the executable, static).
fn battle_marker(world: &WorldView, db: &ContentDb, at: sta_core::Vec3) -> EntityId {
    let apart = |a: Fixed, b: Fixed| (i128::from(a.to_bits()) - i128::from(b.to_bits())).pow(2);
    world.units.iter()
        .filter(|u| db.unit(u.def).is_some_and(|d| d.planet_role == Some(sta_content::PlanetRole::Producer)))
        .min_by_key(|u| apart(u.pos.x, at.x) + apart(u.pos.y, at.y) + apart(u.pos.z, at.z)).map_or(EntityId::NONE, |u| u.id)
}

/// The class of the ship or station `id`, now or just before.
fn def_of(before: &WorldView, view: &WorldView, id: EntityId) -> Option<ContentKey> {
    before.unit(id).or_else(|| view.unit(id)).map(|u| u.def)
}

impl Report {
    pub(super) fn new(view: &WorldView, db: &ContentDb, title: String, local: PlayerId, replay: Option<&Replay>, cfg: Option<&CfgH>) -> Self {
        let weights = cfg.map_or_else(Weights::builtin, Weights::from_cfg);
        let mut report = Self {
            title, result: None, local, campaign: false, tick: view.tick, from_tick: view.tick, relations: BTreeMap::new(),
            players: view.players.iter().filter(|p| p.id.is_player()).map(|p| {
                let race = replay.and_then(|r| r.players.iter().find(|s| s.id == p.id)).map(|s| s.race.as_str()).unwrap_or("");
                // The plain player name: the classic player buttons show only it.
                let name = format!("Player {}", p.id.0 + 1);
                (p.id, Seat { name, team: p.team, race: race.to_owned(), ..Seat::default() })
            }).collect(),
            weights, built: None, history: VecDeque::new(), next_sample: view.tick,
            sample_ticks: sample_ticks(cfg), base_sample_ticks: sample_ticks(cfg), snapshots: Vec::new(),
            names: BTreeMap::new(), bases: BTreeMap::new(), words: BTreeMap::new(), ships: BTreeMap::new(), holders: BTreeMap::new(), struck: BTreeSet::new(), last_row: newest_row(view), battles: Vec::new(), hits: BTreeMap::new(), labels: BTreeMap::new(),
            resources: std::array::from_fn(|i| db.resources().name(i).to_owned()),
        };
        report.refresh(view, db, true);
        report
    }

    /// The log as a save keeps it.
    pub(super) fn save(&self) -> SavedLog {
        fn list<K, V>(map: &BTreeMap<K, V>) -> Vec<(&K, &V)> {
            map.iter().collect()
        }
        SavedLog(json!({
            "tick": self.tick, "from_tick": self.from_tick, "players": list(&self.players), "history": self.history,
            "next_sample": self.next_sample, "sample_ticks": self.sample_ticks, "snapshots": self.snapshots,
            "ships": list(&self.ships), "holders": list(&self.holders), "struck": self.struck, "last_row": self.last_row,
            "battles": self.battles, "hits": list(&self.hits),
        }))
    }

    /// Goes on with the log of a save. One of other seats is left alone: the log then starts at the load.
    pub(super) fn restore(&mut self, saved: &SavedLog, db: &ContentDb) {
        let Ok(saved) = SavedReport::deserialize(&saved.0) else { return };
        if !saved.players.keys().eq(self.players.keys()) { return; }
        let SavedReport { tick, from_tick, players, history, next_sample, sample_ticks, snapshots, ships, holders, struck, last_row, battles, hits } = saved;
        (self.tick, self.from_tick, self.players, self.history) = (tick, from_tick, players, history);
        (self.next_sample, self.sample_ticks, self.snapshots) = (next_sample, sample_ticks.max(1), snapshots);
        (self.ships, self.holders, self.struck, self.last_row) = (ships, holders, struck, last_row);
        (self.battles, self.hits) = (battles, hits);
        let defs: BTreeSet<ContentKey> = self.players.values().flat_map(|s| s.classes.keys().copied())
            .chain(self.ships.values().map(|s| s.def)).chain(self.history.iter().map(|e| e.def))
            // A killer is not always a ship of the lists' own entries: its class has to be named too.
            .chain(self.ships.values().filter_map(|s| s.killer.as_ref().map(|k| k.def))).collect();
        for def in defs { self.name_def(db, def); }
        self.fill_labels(db);
    }

    /// The seats' races when no replay names them.
    pub(super) fn set_races(&mut self, races: &[(PlayerId, String)]) {
        for (id, race) in races {
            if let Some(seat) = self.players.get_mut(id) { seat.race.clone_from(race); }
        }
    }

    fn name_def(&mut self, db: &ContentDb, key: ContentKey) {
        self.bases.entry(key).or_insert_with(|| db.name(key).unwrap_or_default().to_owned());
        if let Some(unit) = db.unit(key) {
            self.words.entry(key).or_insert_with(|| ShipClass::of_def(unit, db.profile(), EntityKind::of_def(unit) == EntityKind::Station));
        }
        self.names.entry(key).or_insert_with(|| db.unit(key).and_then(|d| d.raw.quoted("unitName"))
            .filter(|s| !s.trim().is_empty()).or_else(|| db.name(key)).unwrap_or("Unit").to_owned());
    }

    pub(super) fn refresh(&mut self, view: &WorldView, db: &ContentDb, sample: bool) {
        self.tick = view.tick;
        if let Some(local) = view.players.iter().find(|p| p.id == self.local) {
            self.relations = local.relations.iter().copied().collect();
        }
        for (id, seat) in &mut self.players {
            for group in &mut seat.fleet { group.active = 0; }
            for class in seat.classes.values_mut() { class.active = 0; }
            seat.planets = view.colonies.iter().filter(|c| view.unit(c.id).is_some_and(|u| u.owner == *id)).count() as u32;
            if let Some(p) = view.players.iter().find(|p| p.id == *id) {
                seat.eliminated = p.eliminated;
            }
        }
        // Strength: the raw build cost over all four resources of every craft object there is, one still under
        // construction or already dying included, whether or not the lists have a group for it (read from the
        // executable, static).
        let mut strength: BTreeMap<PlayerId, u64> = self.players.keys().map(|&id| (id, 0)).collect();
        for unit in &view.units {
            let Some(seat) = self.players.get_mut(&unit.owner) else { continue };
            if let Some(def) = db.unit(unit.def).filter(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station)) {
                let cost: f32 = def.build.cost.iter().take(4).map(|c| c.to_f32().max(0.0)).sum();
                *strength.entry(unit.owner).or_default() += cost as u64;
            }
            if unit.flags.contains(UnitFlags::DYING) || unit.progress.is_some_and(|p| p < Fixed::ONE) { continue; }
            let Some(group) = bucket(db, unit.def) else { continue };
            seat.fleet[group].active += 1;
            seat.classes.entry(unit.def).or_default().active += 1;
            self.name_def(db, unit.def);
            self.meet(view, db, unit);
        }
        // A ship that leaves the world without a `Destroyed` was recycled, unless another took its place
        // or it was nobody's (`observe` lets go of those).
        let ships = &mut self.ships;
        self.holders.retain(|&id, holder| {
            let present = view.unit(id).is_some();
            if !present && let Some(ship) = ships.get_mut(&holder.entry) { ship.end = Some((view.tick, Fate::Recycled)); }
            present
        });
        self.hits.retain(|&id, _| view.unit(id).is_some());
        self.note_names(view, db);
        self.fill_labels(db);
        for seat in self.players.values_mut() {
            for (peak, group) in seat.peak.iter_mut().zip(&seat.fleet) { *peak = (*peak).max(group.active); }
            seat.planets_peak = seat.planets_peak.max(seat.planets);
        }
        if sample && self.snapshots.last().is_none_or(|&(tick, _)| tick != view.tick) {
            if self.snapshots.len() >= SNAPSHOT_LIMIT {
                // Keep every second snapshot, the first included, and sample half as often.
                let kept = self.snapshots.iter().step_by(2).cloned().collect();
                self.snapshots = kept;
                self.sample_ticks = self.sample_ticks.saturating_mul(2);
            }
            self.snapshots.push((view.tick, strength.into_values().collect()));
        }
        if sample { self.next_sample = view.tick.saturating_add(self.sample_ticks); }
    }

    pub(super) fn observe(&mut self, before: &WorldView, view: &WorldView, events: &[SimEvent], db: &ContentDb) {
        if before.tick != self.tick {
            // An Instant Action save may replace the world before its first resumed tick.
            for seat in self.players.values_mut() {
                let (name, race, team) = (std::mem::take(&mut seat.name), std::mem::take(&mut seat.race), seat.team);
                *seat = Seat { name, race, team, ..Seat::default() };
            }
            self.history.clear();
            self.snapshots.clear();
            self.sample_ticks = self.base_sample_ticks;
            self.ships.clear();
            self.holders.clear();
            self.struck.clear();
            self.last_row = newest_row(before);
            self.battles.clear();
            self.hits.clear();
            self.from_tick = before.tick;
            self.refresh(before, db, true);
        }
        self.tick = view.tick;
        self.fill_labels(db);
        for battle in &mut self.battles { battle.open &= view.tick.saturating_sub(battle.last) <= BATTLE_QUIET_TICKS; }
        let rules = LogRules::of(db.profile());
        // Ships that others took the place of. Those that are gone afterwards end neither recycled nor
        // lost: a replacement writes nothing to their entries (read from the hooks, static).
        let mut replaced = self.take_rows(view, db);
        // The new owners of the ships boarders took in this tick, where that changes lists.
        let mut taken = BTreeMap::new();
        for event in events {
            let entry = match *event {
                SimEvent::Present(Presentation::Call { ref name, ref args }) => {
                    match (name.as_str(), args.as_slice()) {
                        ("A2.RemoveFromAdLog", &[Arg::Int(raw)]) => {
                            if let Ok(raw) = u32::try_from(raw) { self.strike(db, EntityId(raw)); }
                        }
                        ("A2.AddToAdLog", &[Arg::Entity(id)]) => self.relist(view, db, id),
                        _ => {}
                    }
                    continue;
                }
                SimEvent::BuildStarted { builder, what } => {
                    // INTERIM: the cost of a job counts as spent when it starts (not measured against
                    // the original's own spending events).
                    let owner = view.unit(builder).or_else(|| before.unit(builder)).map(|u| u.owner);
                    if let (Some(seat), Some(def)) = (owner.and_then(|o| self.players.get_mut(&o)), db.unit(what)) {
                        for (spent, cost) in seat.spent.iter_mut().zip(&def.build.cost) { *spent += cost.to_f32().max(0.0); }
                    }
                    continue;
                }
                SimEvent::Built { id, .. } => {
                    let Some(unit) = view.unit(id).or_else(|| before.unit(id)) else { continue };
                    // INTERIM: a research pod is a unit with a system upgrade (the original counts the
                    // pods its research stations create).
                    if db.unit(unit.def).is_some_and(|d| d.system_upgrade.is_some())
                        && let Some(seat) = self.players.get_mut(&unit.owner)
                    {
                        seat.pods += 1.0;
                    }
                    let Some(group) = bucket(db, unit.def) else { continue };
                    if !self.players.contains_key(&unit.owner) { continue; }
                    if let Some(ship) = self.holders.get(&id).and_then(|h| self.ships.get_mut(&h.entry)) {
                        // It has its entry, so it is counted.
                        ship.built = true;
                    } else {
                        self.count_built(unit.owner, unit.def, group, view.tick);
                        self.track(db, unit, true, view.tick);
                    }
                    Entry { tick: view.tick, owner: unit.owner, attacker: None, def: unit.def, kind: EntryKind::Build }
                }
                SimEvent::Transformed { ref old, ref new, how } => {
                    for &id in new {
                        if let Some(ship) = self.holders.get(&id).and_then(|h| self.ships.get_mut(&h.entry)) {
                            // An evolver's product was reported as built before.
                            ship.origin = how;
                        } else if let Some(unit) = view.unit(id) {
                            self.open(db, EntryId::first(id), unit.owner, unit.def, how, view.tick);
                        }
                    }
                    for id in old { self.end(*id, view.tick, Fate::Became(how)); }
                    continue;
                }
                SimEvent::Replaced { old, new, .. } => {
                    // The rows told of a ship that has its entry by now, but for a producer used up by its
                    // one product: that one is recycled.
                    if self.holders.contains_key(&new) { continue; }
                    // A class change on capture: the entry goes on. A result that is neither ship nor
                    // station has none, and the old entry stays without an end.
                    if view.unit(new).is_some_and(|u| bucket(db, u.def).is_some())
                        && let Some(entry) = self.holders.get(&old).map(|h| h.entry)
                    {
                        self.holders.insert(new, Holder::of(entry));
                    }
                    replaced.push(old);
                    continue;
                }
                // The rows told of a successor that has an entry; without one the old entry has no end.
                SimEvent::Departed { id, how: Departure::Replaced } => {
                    replaced.push(id);
                    continue;
                }
                SimEvent::Departed { id, how: Departure::Salvaged } => {
                    self.end(id, view.tick, Fate::Salvaged);
                    continue;
                }
                SimEvent::Boarded { id, by, ref race } => {
                    if rules.taken_changes_lists && let Some(def) = def_of(before, view, id) {
                        self.taken(db, id, def, by, race, view.tick);
                        taken.insert(id, by);
                    }
                    continue;
                }
                SimEvent::Hit { target, by, .. } => {
                    self.hit(before, view, db, target, by);
                    continue;
                }
                SimEvent::Destroyed { id, cause, .. }
                    if cause != Removal::Exploded && !(cause == Removal::Decommissioned && rules.loss_on_the_way_to_the_yard) =>
                {
                    self.end(id, view.tick, if cause == Removal::Decommissioned { Fate::Recycled } else { Fate::Gone });
                    continue;
                }
                SimEvent::Destroyed { id, by, cause: _ } => {
                    // A replacement lost in the tick it came is in neither view, only in its row.
                    let Some((owner, def)) = before.unit(id).map(|u| (u.owner, u.def))
                        .or_else(|| row_of(view, id).map(|row| (row.owner, row.definition))) else { continue };
                    let owner = taken.get(&id).copied().unwrap_or(owner);
                    let listed = self.listed_class(id).unwrap_or(def);
                    let Some(group) = bucket(db, listed) else { continue };
                    let Some(seat) = self.players.get_mut(&owner) else { continue };
                    seat.fleet[group].lost += 1;
                    seat.classes.entry(listed).or_default().lost += 1;
                    let attacker = by.and_then(|id| before.owner_of(id).or_else(|| view.owner_of(id)))
                        .filter(|&killer| self.players.contains_key(&killer) && hostile(before, killer, owner));
                    if let Some(seat) = attacker.and_then(|owner| self.players.get_mut(&owner)) {
                        seat.fleet[group].killed += 1;
                    }
                    if let Some(attacker) = attacker {
                        // An effect object's kill is its team's alone: it is no class of the lists.
                        let killer = by.and_then(|id| self.listed_class(id).or_else(|| def_of(before, view, id)))
                            .filter(|&def| bucket(db, def).is_some());
                        if let Some(killer) = killer {
                            self.name_def(db, killer);
                            if let Some(seat) = self.players.get_mut(&attacker) {
                                seat.classes.entry(killer).or_default().kills += 1;
                            }
                        }
                        if let Some(seat) = self.players.get_mut(&attacker) { seat.versus.entry(owner).or_default().0 += 1; }
                        if let Some(seat) = self.players.get_mut(&owner) {
                            seat.versus.entry(attacker).or_default().1 += 1;
                            seat.classes.entry(listed).or_default().destroyed += 1;
                        }
                    }
                    let killer = by.and_then(|by| self.killer(before, view, db, by));
                    if let Some(ship) = self.holders.get(&id).and_then(|h| self.ships.get_mut(&h.entry)) { ship.killer = killer; }
                    self.end(id, view.tick, Fate::Destroyed(attacker));
                    if let Some(unit) = before.unit(id) {
                        let marker = battle_marker(before, db, unit.pos);
                        if let Some(battle) = self.open_battle(marker) { battle.last = view.tick; }
                    }
                    if by.is_some() { self.battle_loss(id, owner); }
                    Entry { tick: view.tick, owner, attacker, def, kind: EntryKind::Loss }
                }
                SimEvent::Delivered { player, resource, amount } => {
                    if let Some(total) = self.players.get_mut(&player).and_then(|s| s.gathered.get_mut(resource as usize)) {
                        *total += amount.to_f32();
                    }
                    continue;
                }
                _ => continue,
            };
            self.push(db, entry);
        }
        // A ship that came without being built, as a script's or a free miner, has its entry from this tick on.
        for event in events {
            if let SimEvent::Spawned { id } = *event && let Some(unit) = view.unit(id) { self.meet(view, db, unit); }
        }
        for id in replaced {
            if view.unit(id).is_none() { self.holders.remove(&id); }
        }
        // No order of a player ends a ship without a seat, so one that is gone was not recycled (a
        // replacement that warped in and was not admitted).
        let players = &self.players;
        self.holders.retain(|&id, _| view.unit(id).is_some() || before.unit(id).is_some_and(|u| players.contains_key(&u.owner)));
        self.note_names(view, db);
        for colony in &view.colonies {
            let Some(unit) = view.unit(colony.id) else { continue };
            let Some(previous) = before.unit(colony.id).filter(|p| p.owner != unit.owner) else { continue };
            if let Some(seat) = self.players.get_mut(&previous.owner) { seat.colonies_lost += 1; }
            if let Some(seat) = self.players.get_mut(&unit.owner) {
                seat.colonized += 1;
                if seat.colony_ticks.len() >= COLONY_LIMIT { seat.colony_ticks.pop_front(); }
                seat.colony_ticks.push_back(view.tick);
                self.push(db, Entry { tick: view.tick, owner: unit.owner, attacker: None, def: unit.def, kind: EntryKind::Colony });
            }
        }
        if view.tick >= self.next_sample { self.refresh(view, db, true); }
    }

    /// Writes the name of every ship that is new or was renamed since the last look into the entry it goes by: the
    /// engine's name setter does, and so does a new craft, which renames the entry it took over (read from the
    /// executable, static). Of two ships that share an entry the one named last counts.
    fn note_names(&mut self, view: &WorldView, db: &ContentDb) {
        for (&id, holder) in &mut self.holders {
            let Some(unit) = view.unit(id) else { continue };
            let given = craft_names::given(view, id);
            let drawn = view.craft_name(id);
            let same = match (&holder.seen, given, drawn) {
                (Some(OwnName::Given(seen)), Some(name), _) => seen == name,
                (Some(OwnName::Drawn(seen)), None, Some(name)) => *seen == name,
                (Some(OwnName::Unnamed), None, None) => true,
                _ => false,
            };
            if same { continue; }
            holder.seen = Some(match (given, drawn) {
                (Some(name), _) => OwnName::Given(name.to_owned()),
                (None, Some(name)) => OwnName::Drawn(name),
                (None, None) => OwnName::Unnamed,
            });
            if let Some(ship) = self.ships.get_mut(&holder.entry) {
                ship.name = given.map(str::to_owned)
                    .or_else(|| craft_names::pool_name(db.unit(unit.def)?, drawn)).unwrap_or_default();
            }
        }
    }

    /// Reads the Ships screen label keys of every seat's race once.
    fn fill_labels(&mut self, db: &ContentDb) {
        for race in self.players.values().map(|s| s.race.as_str()).filter(|r| !r.is_empty()) {
            if !self.labels.contains_key(race) {
                self.labels.insert(race.to_owned(), db.race_log_labels(race).cloned().unwrap_or_default());
            }
        }
    }

    /// Opens the entry of a finished ship the log does not know yet: it stood in the world already, or came without being
    /// built. The engine counts the built ships from the entries, so it counts too (read from the executable, static). In a
    /// loaded match its row says under whose entry it goes, and how it came.
    fn meet(&mut self, view: &WorldView, db: &ContentDb, unit: &UnitView) {
        let Some(group) = bucket(db, unit.def) else { return };
        if !self.players.contains_key(&unit.owner) || self.holders.contains_key(&unit.id) || self.struck.contains(&unit.id)
            || unit.flags.contains(UnitFlags::DYING) || unit.progress.is_some_and(|p| p < Fixed::ONE)
        {
            return;
        }
        let row = row_of(view, unit.id);
        // One whose entry has ended may still be in the world for a moment.
        if self.ships.get(&EntryId::first(row.map_or(unit.id, |row| row.log_id))).is_some_and(|s| s.end.is_some()) { return; }
        match row {
            Some(row) => self.join(db, row),
            None => {
                self.count_built(unit.owner, unit.def, group, view.tick);
                self.track(db, unit, false, view.tick);
            }
        }
    }

    /// Starts the record of a ship or station. Anything but a craft or a station is not part of the log.
    fn track(&mut self, db: &ContentDb, unit: &UnitView, built: bool, tick: u64) {
        let entry = EntryId::first(unit.id);
        self.enter(db, entry, unit.owner, unit.def, built, LogOrigin::Built, tick);
        if self.ships.contains_key(&entry) { self.holders.insert(unit.id, Holder::of(entry)); }
    }

    #[allow(clippy::too_many_arguments)]
    fn enter(&mut self, db: &ContentDb, id: EntryId, owner: PlayerId, def: ContentKey, built: bool, origin: LogOrigin, tick: u64) {
        let Some(unit) = db.unit(def).filter(|_| bucket(db, def).is_some()) else { return };
        let class = ShipClass::of_def(unit, db.profile(), EntityKind::of_def(unit) == EntityKind::Station);
        if self.ships.len() >= SHIP_LIMIT {
            // An ended entry goes first, or one no live ship goes by any more.
            let held: BTreeSet<EntryId> = self.holders.values().map(|h| h.entry).collect();
            if let Some(old) = self.ships.iter().find(|(id, s)| s.end.is_some() || !held.contains(id)).map(|(&id, _)| id) {
                self.ships.remove(&old);
            }
        }
        self.name_def(db, def);
        self.ships.insert(id, Ship { owner, def, name: String::new(), class, built, origin, born: tick, end: None, killer: None });
    }

    /// Opens the entry of a ship that came of others. The engine counts its built ships from the
    /// entries, so it counts as built (read from the executables, static).
    fn open(&mut self, db: &ContentDb, id: EntryId, owner: PlayerId, def: ContentKey, origin: LogOrigin, tick: u64) {
        let Some(group) = bucket(db, def) else { return };
        self.enter(db, id, owner, def, true, origin, tick);
        self.holders.insert(id.ship, Holder::of(id));
        self.count_built(owner, def, group, tick);
    }

    /// A mission script takes the ship `id` out of the log (`RemoveFromAdLog`): every entry opened for that ship goes,
    /// whether the ship still lives or not, and with it its count as built, which the engine takes from the entries
    /// (read from the executable, static). The log opens no entry for it again until the script puts it back.
    fn strike(&mut self, db: &ContentDb, id: EntityId) {
        let gone: Vec<EntryId> = self.ships.keys().filter(|entry| entry.ship == id).copied().collect();
        for entry in &gone {
            let Some(ship) = self.ships.remove(entry) else { continue };
            let Some(seat) = self.players.get_mut(&ship.owner) else { continue };
            if let Some(group) = bucket(db, ship.def) { seat.fleet[group].built = seat.fleet[group].built.saturating_sub(1); }
            if let Some(class) = seat.classes.get_mut(&ship.def) { class.built = class.built.saturating_sub(1); }
        }
        self.holders.retain(|_, holder| !gone.contains(&holder.entry));
        self.struck.insert(id);
    }

    /// A mission script puts a live ship into the log (`AddToAdLog`): one it took out gets a new entry from now on.
    fn relist(&mut self, view: &WorldView, db: &ContentDb, id: EntityId) {
        if !self.struck.remove(&id) { return; }
        if let Some(unit) = view.unit(id) { self.meet(view, db, unit); }
    }

    fn count_built(&mut self, owner: PlayerId, def: ContentKey, group: usize, tick: u64) {
        let Some(seat) = self.players.get_mut(&owner) else { return };
        seat.fleet[group].built += 1;
        let class = seat.classes.entry(def).or_default();
        class.built += 1;
        class.first.get_or_insert(tick);
    }

    /// Puts the craft of a row under the entry the row names, with a record of it, which counts as built, when there is
    /// none.
    fn join(&mut self, db: &ContentDb, row: &RefitRecord) {
        let entry = EntryId::first(row.log_id);
        if !self.ships.contains_key(&entry) {
            let Some(group) = bucket(db, row.entry) else { return };
            let own = row.log_id == row.vessel;
            self.enter(db, entry, row.owner, row.entry, own, row.origin, row.clock);
            self.count_built(row.owner, row.entry, group, row.clock);
        }
        self.holders.insert(row.vessel, Holder::of(entry));
    }

    /// Takes in the simulation's new replacement rows, oldest first, and returns the craft whose place
    /// was taken.
    fn take_rows(&mut self, view: &WorldView, db: &ContentDb) -> Vec<EntityId> {
        let from = view.refit_log.partition_point(|row| row.vessel <= self.last_row);
        for row in &view.refit_log[from..] {
            if row.log_id == row.vessel {
                self.open(db, EntryId::first(row.vessel), row.owner, row.definition, row.origin, row.clock);
            } else {
                self.join(db, row);
            }
            self.last_row = row.vessel;
        }
        view.refit_log[from..].iter().map(|row| row.source).collect()
    }

    /// Writes how the ship `id` ended into the entry it goes by. A second ship that shares the entry
    /// overwrites it, as in the engine (static).
    fn end(&mut self, id: EntityId, tick: u64, fate: Fate) {
        let Some(holder) = self.holders.remove(&id) else { return };
        if let Some(ship) = self.ships.get_mut(&holder.entry) { ship.end = Some((tick, fate)); }
    }

    /// The craft `by` as the entry of a ship it destroyed names it: by the name, class and side of the entry it goes by,
    /// else as the world shows it. A killer that is no ship or station of a seat is not named: the engine names only a
    /// craft it keeps a record of (read from the executable, static).
    fn killer(&mut self, before: &WorldView, view: &WorldView, db: &ContentDb, by: EntityId) -> Option<Killer> {
        if let Some(ship) = self.holders.get(&by).and_then(|h| self.ships.get(&h.entry)) {
            return Some(Killer { name: ship.name.clone(), def: ship.def, owner: ship.owner });
        }
        let world = if before.unit(by).is_some() { before } else { view };
        let unit = world.unit(by)?;
        if bucket(db, unit.def).is_none() || !self.players.contains_key(&unit.owner) { return None; }
        self.name_def(db, unit.def);
        let name = craft_names::given(world, by).map(str::to_owned)
            .or_else(|| craft_names::pool_name(db.unit(unit.def)?, world.craft_name(by))).unwrap_or_default();
        Some(Killer { name, def: unit.def, owner: unit.owner })
    }

    /// The class of the entry a live ship goes by.
    fn listed_class(&self, id: EntityId) -> Option<ContentKey> {
        self.holders.get(&id).and_then(|h| self.ships.get(&h.entry)).map(|s| s.def)
    }

    /// Ends the entry of a ship boarders took and opens one on the list of the seat `by`, which counts as built there like
    /// every entry (read from the executable, static).
    fn taken(&mut self, db: &ContentDb, id: EntityId, def: ContentKey, by: PlayerId, race: &str, tick: u64) {
        let how = if race.eq_ignore_ascii_case(ASSIMILATING_RACE) { LogOrigin::Assimilated } else { LogOrigin::Taken };
        let old = self.holders.get(&id).map(|h| h.entry);
        if let Some(owner) = old.and_then(|entry| self.ships.get(&entry)).map(|ship| ship.owner) {
            self.battle_loss(id, owner);
        }
        self.end(id, tick, Fate::Taken(by, how));
        self.open(db, EntryId { ship: id, turn: old.map_or(0, |entry| entry.turn + 1) }, by, def, how, tick);
    }

    /// The battle still going on at `marker`.
    fn open_battle(&mut self, marker: EntityId) -> Option<&mut Battle> {
        self.battles.iter_mut().rfind(|b| b.open && b.marker == marker)
    }

    /// Takes in a hit on a craft or station by an enemy's: both fight in the battle at the place nearest the target. A
    /// target counts again only after a pause (read from the executable, static). Seats only: STA64's own rule.
    fn hit(&mut self, before: &WorldView, view: &WorldView, db: &ContentDb, target: EntityId, by: EntityId) {
        let unit = |id| before.unit(id).or_else(|| view.unit(id)).filter(|u| bucket(db, u.def).is_some());
        let Some((target, shooter)) = unit(target).zip(unit(by)) else { return };
        if !hostile(before, shooter.owner, target.owner)
            || self.hits.get(&target.id).is_some_and(|&last| view.tick.saturating_sub(last) <= HIT_PAUSE_TICKS)
        {
            return;
        }
        self.hits.insert(target.id, view.tick);
        let marker = battle_marker(before, db, target.pos);
        if self.open_battle(marker).is_none() {
            if self.battles.len() >= BATTLE_LIMIT { self.battles.remove(0); }
            self.battles.push(Battle {
                start: view.tick, last: view.tick, open: true, marker,
                fighters: BTreeSet::new(), involved: BTreeSet::new(), lost: BTreeMap::new(),
            });
        }
        let battle = self.open_battle(marker).expect("a battle is open here");
        battle.last = view.tick;
        battle.fighters.extend([target.id, shooter.id]);
        battle.involved.extend([target.owner, shooter.owner]);
    }

    /// Counts a fighter that its seat lost in every battle it is in.
    fn battle_loss(&mut self, id: EntityId, owner: PlayerId) {
        for battle in self.battles.iter_mut().filter(|b| b.open && b.fighters.contains(&id)) {
            *battle.lost.entry(owner).or_default() += 1;
        }
    }

    fn push(&mut self, db: &ContentDb, entry: Entry) {
        self.name_def(db, entry.def);
        if self.history.len() >= HISTORY_LIMIT { self.history.pop_front(); }
        self.history.push_back(entry);
    }

    pub(super) fn seats(&self) -> impl Iterator<Item = (PlayerId, &str)> + '_ {
        self.players.iter().map(|(&id, p)| (id, p.name.as_str()))
    }

    /// The seats as the themed dialog and the text export name them: the name and the race.
    pub(super) fn labelled_seats(&self) -> impl Iterator<Item = (PlayerId, String)> + '_ {
        self.players.iter().map(|(&id, p)| (id, Self::label(p)))
    }

    fn label(seat: &Seat) -> String {
        if seat.race.is_empty() { seat.name.clone() } else { format!("{}{SEPARATOR}{}", seat.name, seat.race) }
    }

    pub(super) fn duration(&self) -> String {
        if self.from_tick == 0 { return clock(self.tick); }
        format!("{} – {}", clock(self.from_tick), clock(self.tick))
    }

    /// A seat's strength snapshots as `(tick, strength)`, oldest first.
    pub(super) fn samples(&self, player: PlayerId) -> impl DoubleEndedIterator<Item = (u64, u64)> + '_ {
        let index = self.players.keys().position(|&id| id == player);
        self.snapshots.iter().filter_map(move |(tick, strengths)| Some((*tick, *strengths.get(index?)?)))
    }

    /// What the Timeline screen draws: the strength snapshots (one strength per seat, in seat order)
    /// and each seat's colonisation and battle points.
    pub(super) fn timeline(&self) -> Timeline {
        Timeline {
            seats: self.players.keys().copied().collect(),
            ticks: self.snapshots.iter().map(|(tick, _)| *tick).collect(),
            snapshots: self.snapshots.iter().map(|(_, strengths)| strengths.clone()).collect(),
            colonies: self.players.values().map(|s| s.colony_ticks.iter().copied().collect()).collect(),
            battles: self.players.keys().map(|id| self.battles.iter().filter(|b| b.involved.contains(id)).map(|b| b.start).collect()).collect(),
        }
    }

    fn facts(seat: &Seat) -> Facts {
        let counts = |t: &Tally| Counts { killed: t.killed, lost: t.lost, built: t.built };
        Facts {
            ships: counts(&seat.fleet[0]), stations: counts(&seat.fleet[1]),
            colonized: seat.colonized, planets_lost: seat.colonies_lost,
            gathered: seat.gathered, spent: seat.spent,
            // Not fed yet: exchange purchases and sales, and trade profit (see TODO.md).
            bought: [0.0; 4], sold: [0.0; 4], trade_profit: 0.0,
            pods: seat.pods, winner: seat.winner, race: seat.race.clone(),
        }
    }

    /// Builds the Score, Military and Economy figures as the engine does when the log dialog starts:
    /// each seat's economy total carries over from the previous log built for its slot, which the
    /// biomatter race's path never resets (an original bug kept on purpose, BEHAVIOUR_CHANGES.md).
    pub(super) fn build(&mut self, totals: &mut Totals) {
        let built = self.players.iter().map(|(&id, seat)| {
            (id, score(&self.weights, &Self::facts(seat), totals.entry(id.0).or_default()))
        }).collect();
        self.built = Some(built);
    }

    fn score_of(&self, id: PlayerId, seat: &Seat) -> Score {
        self.built.as_ref().and_then(|built| built.get(&id)).copied()
            .unwrap_or_else(|| score(&self.weights, &Self::facts(seat), &mut 0))
    }

    /// The seats that won, from the result: the local team on a victory, the standing seats of the
    /// other teams on a defeat, nobody when the game was abandoned. INTERIM: STA64's own derivation; the
    /// engine asks its own winner flag per team, which is not mapped yet.
    pub(super) fn mark_winners(&mut self, local_won: Option<bool>) {
        let local_team = self.players.get(&self.local).map(|s| s.team);
        for seat in self.players.values_mut() {
            seat.winner = match local_won {
                Some(true) => Some(seat.team) == local_team,
                Some(false) => Some(seat.team) != local_team && !seat.eliminated,
                None => false,
            };
        }
    }

    pub(super) fn is_winner(&self, id: PlayerId) -> bool {
        self.players.get(&id).is_some_and(|s| s.winner)
    }

    /// The seat's race (the race ODF's `name`), when known.
    pub(super) fn race(&self, id: PlayerId) -> Option<&str> {
        self.players.get(&id).map(|s| s.race.as_str()).filter(|r| !r.is_empty())
    }

    pub(super) fn team(&self, id: PlayerId) -> Option<TeamId> {
        self.players.get(&id).map(|s| s.team)
    }

    /// A player button's second line. A campaign mission, and any match without teams, says how the local player
    /// stands to the seat; a skirmish or network match with teams names the seat's team (read from the executable,
    /// static). A match has teams here when two seats share one, and the local seat stands to itself as an ally:
    /// both are STA64's reading of its own setup (I). The engine leaves the line of a seat without a start position
    /// empty; every STA64 seat has one.
    pub(super) fn second_line(&self, id: PlayerId) -> SecondLine {
        let teams = self.players.values().any(|a| self.players.values().filter(|b| b.team == a.team).count() > 1);
        if !self.campaign && teams {
            return SecondLine::Team(self.team(id).map_or(0, |t| u32::from(t.0) + 1));
        }
        if !self.players.contains_key(&self.local) { return SecondLine::Standing(None); }
        let same_team = self.team(id) == self.team(self.local);
        let unsaid = if same_team { Relation::Ally } else { Relation::Enemy };
        SecondLine::Standing(Some(if id == self.local { Relation::Ally } else { self.relations.get(&id).copied().unwrap_or(unsaid) }))
    }

    /// The cells of a table screen (Score, Military, Economy), one row per seat, one text per column in
    /// the engine's column order; empty for the other screens. `text(key, fallback)` gives a game string.
    /// Cell lines name each figure with the engine's own string keys (lookup names; read from the
    /// executable, static); INTERIM: the separators between label and figure are not established.
    pub(super) fn table(&self, tab: Tab, text: &dyn Fn(&str, &str) -> String) -> Vec<(PlayerId, Vec<String>)> {
        let line = |key: &str, fallback: &str, value: &dyn std::fmt::Display| format!("{} {value}", text(key, fallback).trim_end());
        self.players.iter().filter_map(|(&id, seat)| {
            let score = self.score_of(id, seat);
            let cells = match tab {
                Tab::Score => [score.game_points, score.military, score.economy, score.science, score.total].map(|v| v.to_string()).to_vec(),
                Tab::Military => {
                    let group = |t: &Tally, peak: u32| {
                        let ratio = if t.lost > 0 { format!("{:.2}", t.killed as f32 / t.lost as f32) } else { "0.00".to_owned() };
                        [line("ADLOG_MILITARY_KILLED", "Kills scored", &t.killed), line("ADLOG_MILITARY_LOST", "Losses", &t.lost),
                            line("ADLOG_MILITARY_RATIO", "Kills per loss", &ratio), line("ADLOG_MILITARY_BUILT", "Produced", &t.built),
                            line("ADLOG_MILITARY_MAX", "Peak", &peak)].join("\n")
                    };
                    vec![
                        group(&seat.fleet[0], seat.peak[0]),
                        group(&seat.fleet[1], seat.peak[1]),
                        [line("ADLOG_MILITARY_COLONIZED", "Settled", &seat.colonized), line("ADLOG_MILITARY_LOST", "Losses", &seat.colonies_lost),
                            line("ADLOG_MILITARY_MAX", "Peak", &seat.planets_peak)].join("\n"),
                        score.military.to_string(),
                    ]
                }
                Tab::Economy => {
                    let bio = super::scoring::is_biomatter_race(&seat.race);
                    let whole = |v: f32| v as i32;
                    let gathered = |slot: usize| line("ADLOG_RESOURCE_GATHERED", "Harvested", &whole(seat.gathered[slot]));
                    let spent = |slot: usize| line("ADLOG_RESOURCE_SPENT", "Used", &whole(seat.spent[slot]));
                    // Not recorded yet: exchange purchases and sales, crew and trade profit (see TODO.md).
                    let traded = || [line("ADLOG_RESOURCE_BOUGHT", "Purchased", &0), line("ADLOG_RESOURCE_SOLD", "Exchanged away", &0)];
                    let dash = || "-".to_owned();
                    let full = |slot: usize| { let [b, s] = traded(); [gathered(slot), spent(slot), b, s].join("\n") };
                    if bio {
                        vec![dash(), dash(), [gathered(3), line("ADLOG_BIOMATTER_CONVERTED", "Biomatter processed", &whole(seat.spent[3]))].join("\n"),
                            dash(), dash(), score.economy.to_string()]
                    } else {
                        vec![full(0), [gathered(1), spent(1)].join("\n"), full(2),
                            [line("ADLOG_CREW_ENLISTED", "Recruited", &0), line("ADLOG_CREW_ASSIGNED", "On duty", &0), line("ADLOG_CREW_KILLED", "Crew lost", &0)].join("\n"),
                            line("ADLOG_TRADE_PROFIT", "Trade income", &0), score.economy.to_string()]
                    }
                }
                _ => return None,
            };
            Some((id, cells))
        }).collect()
    }

    fn seat_name(&self, id: PlayerId) -> String {
        self.players.get(&id).map_or_else(String::new, |s| s.name.clone())
    }

    fn class_name(&self, def: ContentKey) -> String {
        self.names.get(&def).cloned().unwrap_or_else(|| "Unit".to_owned())
    }

    /// The Ships screen's entries of a seat that the filter button lists, in the order they came.
    pub(super) fn ships(&self, player: PlayerId, filter: usize) -> Vec<ShipEntry> {
        let Some(seat) = self.players.get(&player) else { return Vec::new() };
        let labels = self.labels.get(&seat.race);
        let key = |custom: Option<&String>, default: &str| custom.map_or(default, String::as_str).chars().take(LABEL_KEY_CHARS).collect::<String>();
        let mut ships: Vec<_> = self.ships.iter().filter(|(_, s)| s.owner == player && filter_shows(filter, s.class)).collect();
        ships.sort_by_key(|(id, s)| (s.born, **id));
        ships.into_iter().map(|(_, s)| ShipEntry {
            base: self.bases.get(&s.def).cloned().unwrap_or_default(),
            name: s.name.clone(),
            class: self.class_name(s.def),
            built: s.built,
            origin: s.origin,
            born: s.born,
            end: s.end.map(|(tick, fate)| (tick, match fate {
                Fate::Destroyed(_) => ShipEnd::Destroyed(s.killer.as_ref().map(|k| Destroyer {
                    name: k.name.clone(), class: self.class_name(k.def), side: self.seat_name(k.owner),
                })),
                Fate::Recycled => ShipEnd::Recycled,
                Fate::Became(how) => ShipEnd::Became(how),
                Fate::Taken(by, how) => ShipEnd::Taken(self.seat_name(by), how),
                Fate::Salvaged => ShipEnd::Salvaged,
                Fate::Gone => ShipEnd::Gone,
            })),
            creation_key: key(labels.and_then(|l| l.creation.as_ref()), DEFAULT_CREATION_LABEL),
            recycled_key: key(labels.and_then(|l| l.recycled.as_ref()), DEFAULT_RECYCLED_LABEL),
        }).collect()
    }

    /// The Build screen's rows: one per class the seat built, sorted as the screen is.
    pub(super) fn build_rows(&self, player: PlayerId, sort: BuildSort) -> Vec<BuildRow> {
        let Some(seat) = self.players.get(&player) else { return Vec::new() };
        let mut rows: Vec<_> = seat.classes.iter().filter(|(_, t)| t.built > 0 || t.lost > 0)
            .map(|(&def, t)| BuildRow { class: self.class_name(def), stardate: t.first.unwrap_or(u64::MAX), built: t.built, lost: t.lost })
            .collect();
        sort_rows(&mut rows, sort);
        rows
    }

    /// The Battles screen's rows, latest first, of the battles the seat took part in: ships lost by
    /// the seat, by its allies (its team and its allied relations) and by its enemies.
    pub(super) fn battle_rows(&self, player: PlayerId) -> Vec<BattleRow> {
        let team = self.players.get(&player).map(|s| s.team);
        self.battles.iter().enumerate().filter(|(_, b)| b.involved.contains(&player)).map(|(i, b)| {
            let sum = |want: &dyn Fn(PlayerId, TeamId) -> bool| b.lost.iter()
                .filter(|(id, _)| self.players.get(id).is_some_and(|s| want(**id, s.team))).map(|(_, n)| *n).sum();
            BattleRow {
                number: i + 1, start: b.start,
                own: b.lost.get(&player).copied().unwrap_or(0),
                allied: sum(&|id, t| id != player && Some(t) == team),
                enemy: sum(&|_, t| Some(t) != team),
            }
        }).rev().collect()
    }

    /// The Tally screen's rows: one per ship class the seat owns or has owned a unit of, in the order of the class
    /// words. The engine's rows are its ship classes, each named by its own string-table key (read from the
    /// executable, static); which classes it lists for a seat that never had one of them is not read (N).
    pub(super) fn tally_rows(&self, player: PlayerId) -> Vec<TallyRow> {
        let Some(seat) = self.players.get(&player) else { return Vec::new() };
        let mut rows: BTreeMap<ShipClass, TallyRow> = BTreeMap::new();
        for (def, t) in seat.classes.iter().filter(|(_, t)| t.active > 0 || t.built > 0 || t.lost > 0 || t.kills > 0) {
            let Some(&class) = self.words.get(def) else { continue };
            let row = rows.entry(class).or_insert_with(|| TallyRow { class: class.text_key().to_owned(), built: 0, lost: 0, kills: 0, destroyed: 0 });
            row.built += t.built;
            row.lost += t.lost;
            row.kills += t.kills;
            row.destroyed += t.destroyed;
        }
        rows.into_values().collect()
    }

    /// The Tally screen's effectiveness: kills as a share of kills and losses, the class with the most
    /// kills and the class with the worst share, and the record against each opposing seat.
    /// INTERIM: the engine's rating formula is not established (N).
    pub(super) fn effectiveness(&self, player: PlayerId) -> Effectiveness {
        let rows = self.tally_rows(player);
        let share = |kills: u32, lost: u32| (kills * 100).checked_div(kills + lost);
        let (kills, lost) = rows.iter().fold((0, 0), |(k, l), r| (k + r.kills, l + r.lost));
        let most = rows.iter().filter(|r| r.kills > 0).max_by_key(|r| (r.kills, std::cmp::Reverse(r.class.clone()))).map(|r| r.class.clone());
        let least = rows.iter().filter(|r| r.lost > 0)
            .min_by_key(|r| (share(r.kills, r.lost).unwrap_or(0), r.class.clone())).map(|r| r.class.clone());
        let versus = self.players.get(&player).map(|s| s.versus.iter().map(|(&id, &(k, l))| (self.seat_name(id), k, l)).collect()).unwrap_or_default();
        Effectiveness { rating: share(kills, lost), most, least, versus }
    }

    pub(super) fn rows(&self, tab: Tab, player: PlayerId) -> Vec<Row> {
        let row = |label: &str, detail: String| (label.to_owned(), detail);
        let name = |key| self.names.get(&key).map_or("Unit", String::as_str);
        if tab == Tab::Score {
            return self.players.iter().map(|(&id, s)| {
                let score = self.score_of(id, s);
                row(&Self::label(s), format!("{} game points{SEPARATOR}{} military{SEPARATOR}{} economy{SEPARATOR}{} science{SEPARATOR}{} total{}",
                    score.game_points, score.military, score.economy, score.science, score.total,
                    if s.eliminated { format!("{SEPARATOR}Eliminated") } else { String::new() }))
            }).collect();
        }
        let Some(seat) = self.players.get(&player) else { return Vec::new(); };
        let active = |t: &Tally| format!("{} active{SEPARATOR}{} built{SEPARATOR}{} lost", t.active, t.built, t.lost);
        match tab {
            Tab::Score => unreachable!(),
            Tab::Military => {
                let group = |label: &str, t: &Tally, peak: u32| {
                    let ratio = if t.lost > 0 { format!("{:.2}", f64::from(t.killed) / f64::from(t.lost)) } else { "0.00".to_owned() };
                    row(label, format!("{} killed{SEPARATOR}{} lost{SEPARATOR}{} built{SEPARATOR}{} max{SEPARATOR}ratio {ratio}", t.killed, t.lost, t.built, peak))
                };
                vec![
                    group("Ships", &seat.fleet[0], seat.peak[0]),
                    group("Stations", &seat.fleet[1], seat.peak[1]),
                    row("Planets", format!("{} colonized{SEPARATOR}{} lost{SEPARATOR}{} max", seat.colonized, seat.colonies_lost, seat.planets_peak)),
                    row("Total", self.score_of(player, seat).military.to_string()),
                ]
            }
            Tab::Economy => {
                // The biomatter race's cells for the other resources, crew and trade are "-".
                let bio = super::scoring::is_biomatter_race(&seat.race);
                let cell = |slot: usize, extra: bool| {
                    let whole = |v: f32| v as i32;
                    let mut text = format!("{} gathered{SEPARATOR}{} spent", whole(seat.gathered[slot]), whole(seat.spent[slot]));
                    if extra { text.push_str(&format!("{SEPARATOR}0 bought{SEPARATOR}0 sold")); }
                    text
                };
                let dash = || "-".to_owned();
                vec![
                    row(&self.resources[0], if bio { dash() } else { cell(0, true) }),
                    row(&self.resources[1], if bio { dash() } else { cell(1, false) }),
                    if bio { row(&self.resources[3], cell(3, false)) } else { row(&self.resources[2], cell(2, true)) },
                    row("Crew", dash()),
                    row("Trade", if bio { dash() } else { "0 profit".to_owned() }),
                    row("Total", self.score_of(player, seat).economy.to_string()),
                ]
            }
            Tab::Timeline => self.samples(player).rev().map(|(tick, n)| row(&clock(tick), format!("{n} build cost of live ships and stations"))).collect(),
            // One row per ship, by its own name, as the Ships screen of the classic looks lists them. The words are
            // STA64's own.
            Tab::Ships => self.ships(player, 0).into_iter().map(|ship| {
                let label = if ship.name.is_empty() { ship.class.clone() } else { format!("{} ({})", ship.name, ship.class) };
                let mut detail = format!("from {}", clock(ship.born));
                let end = match &ship.end {
                    None | Some((_, ShipEnd::Gone)) => None,
                    Some((tick, ShipEnd::Destroyed(Some(by)))) => {
                        let who = if by.name.is_empty() { by.class.clone() } else { format!("{} ({})", by.name, by.class) };
                        Some((tick, format!("destroyed by {who}, {}", by.side)))
                    }
                    Some((tick, ShipEnd::Destroyed(None))) => Some((tick, "destroyed".to_owned())),
                    Some((tick, ShipEnd::Recycled)) => Some((tick, "recycled".to_owned())),
                    Some((tick, ShipEnd::Became(_))) => Some((tick, "became another ship".to_owned())),
                    Some((tick, ShipEnd::Taken(by, _))) => Some((tick, format!("taken by {by}"))),
                    Some((tick, ShipEnd::Salvaged)) => Some((tick, "towed away".to_owned())),
                };
                if let Some((tick, how)) = end { let _ = write!(detail, "{SEPARATOR}{how} {}", clock(*tick)); }
                (label, detail)
            }).collect(),
            Tab::Tally => seat.classes.iter().map(|(&def, t)| row(name(def), active(t))).collect(),
            Tab::Battles | Tab::Build => self.history.iter().rev()
                .filter(|e| (e.owner == player || e.attacker == Some(player))
                    && matches!((tab, e.kind), (Tab::Build, EntryKind::Build | EntryKind::Colony) | (Tab::Battles, EntryKind::Loss)))
                .map(|e| {
                    let what = match e.kind {
                        EntryKind::Build => "Built",
                        EntryKind::Colony => "Colonized",
                        EntryKind::Loss if e.attacker == Some(player) => "Destroyed",
                        EntryKind::Loss => "Lost",
                    };
                    (format!("{what} {}", name(e.def)), clock(e.tick))
                }).collect(),
        }
    }

    pub(super) fn text(&self) -> String {
        let mut out = format!("Admiral’s Log\n{}\n{}\n{}\n", self.title, self.duration(), self.result.unwrap_or("In progress"));
        for tab in Tab::ALL {
            let _ = writeln!(out, "\n{}", tab.title());
            for (id, name) in self.labelled_seats() {
                if tab != Tab::Score { let _ = writeln!(out, "{name}"); }
                for (name, value) in self.rows(tab, id) {
                    let _ = writeln!(out, "  {name}  {value}");
                }
                if tab == Tab::Score { break; }
            }
        }
        out
    }
}

pub(super) fn clock(tick: u64) -> String {
    let seconds = tick / u64::from(sta_core::TICK_HZ);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
