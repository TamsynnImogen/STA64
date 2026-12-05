//! The debrief is a client record of authoritative simulation events and views.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write;

use sta_assets::cfg_h::CfgH;
use sta_content::{ContentDb, ContentKey};
use sta_sim::event::{Removal, SimEvent};
use sta_sim::replay::Replay;
use sta_sim::view::{UnitFlags, UnitView};
use sta_sim::world::EntityKind;
use sta_sim::{Fixed, PlayerId, WorldView};

const HISTORY_LIMIT: usize = 512;
const SAMPLE_LIMIT: usize = 240;
const SAMPLE_TICKS: u64 = sta_core::TICK_HZ as u64 * 30;
// Military and colony scoring weights (read from Armada II stock data).
const STOCK_WEIGHTS: [f64; 8] = [2000., -100., 200., 5000., -500., 500., 10000., -5000.];
const WEIGHT_KEYS: [&str; 8] = [
    "cfgShipsKilled", "cfgShipsLost", "cfgShipsBuilt", "cfgStationsKilled",
    "cfgStationsLost", "cfgStationsBuilt", "cfgPlanetsColonized", "cfgPlanetsLost",
];

#[derive(Clone, Copy, PartialEq, Eq)]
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

#[derive(Clone, Copy, Default)]
struct Tally {
    built: u32,
    lost: u32,
    killed: u32,
    active: u32,
}

#[derive(Default)]
struct Seat {
    name: String,
    fleet: [Tally; 2],
    classes: BTreeMap<ContentKey, Tally>,
    delivered: [Fixed; 4],
    balance: [Fixed; 4],
    colonized: u32,
    colonies_lost: u32,
    peak: u32,
    eliminated: bool,
    samples: VecDeque<(u64, u32)>,
}

#[derive(Clone, Copy)]
enum EntryKind { Build, Loss, Colony }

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
    pub(super) tick: u64,
    from_tick: u64,
    players: BTreeMap<PlayerId, Seat>,
    weights: [f64; 8],
    history: VecDeque<Entry>,
    next_sample: u64,
    names: BTreeMap<ContentKey, String>,
    resources: [String; 4],
}

fn bucket(db: &ContentDb, unit: &UnitView) -> Option<usize> {
    match EntityKind::of_def(db.unit(unit.def)?) {
        EntityKind::Craft => Some(0),
        EntityKind::Station => Some(1),
        _ => None,
    }
}

impl Report {
    pub(super) fn new(view: &WorldView, db: &ContentDb, title: String, local: PlayerId, replay: Option<&Replay>, cfg: Option<&str>) -> Self {
        let cfg = cfg.map(CfgH::parse);
        let weights = std::array::from_fn(|i| cfg.as_ref().and_then(|cfg| cfg.f32(WEIGHT_KEYS[i]))
            .filter(|v| v.is_finite()).map_or(STOCK_WEIGHTS[i], f64::from));
        let mut report = Self {
            title, result: None, local, tick: view.tick, from_tick: view.tick,
            players: view.players.iter().filter(|p| p.id.is_player()).map(|p| {
                let race = replay.and_then(|r| r.players.iter().find(|s| s.id == p.id)).map(|s| s.race.as_str()).unwrap_or("");
                let name = if race.is_empty() { format!("Player {}", p.id.0 + 1) } else { format!("Player {} · {race}", p.id.0 + 1) };
                (p.id, Seat { name, ..Seat::default() })
            }).collect(),
            weights, history: VecDeque::new(), next_sample: view.tick,
            names: BTreeMap::new(),
            resources: std::array::from_fn(|i| db.resources().name(i).to_owned()),
        };
        report.refresh(view, db, true);
        report
    }

    fn name_def(&mut self, db: &ContentDb, key: ContentKey) {
        self.names.entry(key).or_insert_with(|| db.unit(key).and_then(|d| d.raw.str("unitName"))
            .filter(|s| !s.trim().is_empty()).or_else(|| db.name(key)).unwrap_or("Unit").to_owned());
    }

    pub(super) fn refresh(&mut self, view: &WorldView, db: &ContentDb, sample: bool) {
        self.tick = view.tick;
        for (id, seat) in &mut self.players {
            for group in &mut seat.fleet { group.active = 0; }
            for class in seat.classes.values_mut() { class.active = 0; }
            if let Some(p) = view.players.iter().find(|p| p.id == *id) {
                seat.balance = std::array::from_fn(|i| p.resources.get(i).copied().unwrap_or(Fixed::ZERO));
                seat.eliminated = p.eliminated;
            }
        }
        for unit in &view.units {
            if unit.flags.contains(UnitFlags::DYING) || unit.progress.is_some_and(|p| p < Fixed::ONE) { continue; }
            let Some(group) = bucket(db, unit) else { continue };
            let Some(seat) = self.players.get_mut(&unit.owner) else { continue };
            seat.fleet[group].active += 1;
            seat.classes.entry(unit.def).or_default().active += 1;
            self.name_def(db, unit.def);
        }
        for seat in self.players.values_mut() {
            let strength = seat.fleet.iter().map(|g| g.active).sum();
            seat.peak = seat.peak.max(strength);
            if sample && seat.samples.back().is_none_or(|&(tick, _)| tick != view.tick) {
                if seat.samples.len() >= SAMPLE_LIMIT { seat.samples.pop_front(); }
                seat.samples.push_back((view.tick, strength));
            }
        }
        if sample { self.next_sample = view.tick.saturating_add(SAMPLE_TICKS); }
    }

    pub(super) fn observe(&mut self, before: &WorldView, view: &WorldView, events: &[SimEvent], db: &ContentDb) {
        if before.tick != self.tick {
            // An Instant Action save may replace the world before its first resumed tick.
            for seat in self.players.values_mut() {
                let name = std::mem::take(&mut seat.name);
                *seat = Seat { name, ..Seat::default() };
            }
            self.history.clear();
            self.from_tick = before.tick;
            self.refresh(before, db, true);
        }
        self.tick = view.tick;
        for event in events {
            let entry = match *event {
                SimEvent::Built { id, .. } => {
                    let Some(unit) = view.unit(id).or_else(|| before.unit(id)) else { continue };
                    let Some(group) = bucket(db, unit) else { continue };
                    let Some(seat) = self.players.get_mut(&unit.owner) else { continue };
                    seat.fleet[group].built += 1;
                    seat.classes.entry(unit.def).or_default().built += 1;
                    Entry { tick: view.tick, owner: unit.owner, attacker: None, def: unit.def, kind: EntryKind::Build }
                }
                SimEvent::Destroyed { id, by, cause: Removal::Exploded } => {
                    let Some(unit) = before.unit(id) else { continue };
                    let Some(group) = bucket(db, unit) else { continue };
                    let Some(seat) = self.players.get_mut(&unit.owner) else { continue };
                    seat.fleet[group].lost += 1;
                    seat.classes.entry(unit.def).or_default().lost += 1;
                    let victim = before.players.iter().find(|p| p.id == unit.owner);
                    let attacker = by.and_then(|id| before.unit(id).or_else(|| view.unit(id))).map(|u| u.owner)
                        .filter(|&owner| owner != unit.owner && self.players.contains_key(&owner))
                        .filter(|&owner| victim.is_some_and(|victim| {
                            before.players.iter().find(|p| p.id == owner).is_some_and(|p| p.team != victim.team)
                                && !victim.relations.iter().any(|&(id, relation)| id == owner && relation == sta_sim::view::Relation::Ally)
                        }));
                    if let Some(seat) = attacker.and_then(|owner| self.players.get_mut(&owner)) {
                        seat.fleet[group].killed += 1;
                    }
                    Entry { tick: view.tick, owner: unit.owner, attacker, def: unit.def, kind: EntryKind::Loss }
                }
                SimEvent::Delivered { player, resource, amount } => {
                    if let Some(total) = self.players.get_mut(&player).and_then(|s| s.delivered.get_mut(resource as usize)) {
                        *total = *total + amount;
                    }
                    continue;
                }
                _ => continue,
            };
            self.push(db, entry);
        }
        for colony in &view.colonies {
            let Some(unit) = view.unit(colony.id) else { continue };
            let Some(previous) = before.unit(colony.id).filter(|p| p.owner != unit.owner) else { continue };
            if let Some(seat) = self.players.get_mut(&previous.owner) { seat.colonies_lost += 1; }
            if let Some(seat) = self.players.get_mut(&unit.owner) {
                seat.colonized += 1;
                self.push(db, Entry { tick: view.tick, owner: unit.owner, attacker: None, def: unit.def, kind: EntryKind::Colony });
            }
        }
        if view.tick >= self.next_sample { self.refresh(view, db, true); }
    }

    fn push(&mut self, db: &ContentDb, entry: Entry) {
        self.name_def(db, entry.def);
        if self.history.len() >= HISTORY_LIMIT { self.history.pop_front(); }
        self.history.push_back(entry);
    }

    pub(super) fn seats(&self) -> impl Iterator<Item = (PlayerId, &str)> + '_ {
        self.players.iter().map(|(&id, p)| (id, p.name.as_str()))
    }

    pub(super) fn duration(&self) -> String {
        if self.from_tick == 0 { return clock(self.tick); }
        format!("{} – {}", clock(self.from_tick), clock(self.tick))
    }

    pub(super) fn samples(&self, player: PlayerId) -> impl DoubleEndedIterator<Item = (u64, u32)> + '_ {
        self.players.get(&player).into_iter().flat_map(|s| s.samples.iter().copied())
    }

    fn points(&self, seat: &Seat) -> f64 {
        let [ship, station] = seat.fleet;
        [ship.killed, ship.lost, ship.built, station.killed, station.lost, station.built, seat.colonized, seat.colonies_lost]
            .into_iter().zip(self.weights).map(|(count, weight)| f64::from(count) * weight).sum()
    }

    pub(super) fn rows(&self, tab: Tab, player: PlayerId) -> Vec<Row> {
        let row = |label: &str, detail: String| (label.to_owned(), detail);
        let name = |key| self.names.get(&key).map_or("Unit", String::as_str);
        if tab == Tab::Score {
            let mut seats: Vec<_> = self.players.values().collect();
            seats.sort_by(|a, b| self.points(b).total_cmp(&self.points(a)));
            return seats.into_iter().map(|s| row(&s.name,
                format!("{:.0} military points · {}", self.points(s), if s.eliminated { "Eliminated" } else { "Active" }))).collect();
        }
        let Some(seat) = self.players.get(&player) else { return Vec::new(); };
        let active = |t: &Tally| format!("{} active · {} built · {} lost", t.active, t.built, t.lost);
        match tab {
            Tab::Score => unreachable!(),
            Tab::Military => vec![
                row("Ships", format!("{} killed · {}", seat.fleet[0].killed, active(&seat.fleet[0]))),
                row("Stations", format!("{} destroyed · {}", seat.fleet[1].killed, active(&seat.fleet[1]))),
                row("Colonies", format!("{} gained · {} lost", seat.colonized, seat.colonies_lost)),
                row("Peak forces sampled", seat.peak.to_string()),
            ],
            Tab::Economy => self.resources.iter().enumerate()
                .map(|(i, label)| row(label, format!("{:.0} available · {:.0} delivered", seat.balance[i].to_f32(), seat.delivered[i].to_f32()))).collect(),
            Tab::Timeline => seat.samples.iter().rev().map(|&(tick, n)| row(&clock(tick), format!("{n} ships and stations"))).collect(),
            Tab::Ships | Tab::Tally => seat.classes.iter()
                .filter(|(_, t)| tab == Tab::Tally || t.active > 0)
                .map(|(&def, t)| row(name(def), active(t))).collect(),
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
            for (id, name) in self.seats() {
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

fn clock(tick: u64) -> String {
    let seconds = tick / u64::from(sta_core::TICK_HZ);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
