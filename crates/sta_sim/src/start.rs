//! Starting forces (INT-M3): what each seat has at tick 0 besides the map's
//! own objects.
//!
//! [`Sim::from_setup`] places the map's objects only. [`Sim::from_setup_with_starts`]
//! selects a race start or preserves the seat's Armada I map fleet. A race
//! start is the selected [`Loadout`]
//! (`sta_content::Races`): the units on the start's spawn grid
//! ([`START_SPACING`] apart, the first authored entry nearest the start) and
//! the starting stock; hidden helper pods and effects then run their
//! lifecycle (`start_effects.rs`, SIM-28). A seat with no start position on the
//! map gets nothing, as before. Both the game and the map corpus test build
//! their skirmishes through this one function.
//!
//! Fleet Operations and Dominion War races list engine helpers among their
//! `standardUnits` (Roots' Federation: `all_ai_pod`, `all_start`,
//! `fed_effectsS`): `hidden = 1` pods with an empty model and minimap icon.
//! They are placed like any entry, and the view shows them to no player
//! ([`crate::world::EntityKind::hidden`]). What they do after tick 0 (expiry,
//! the replace weapons that swap them for AI and unit-cap pods) is SIM-28's;
//! see docs/START_HELPERS.md.

use sta_content::a1_start::{Start, Team};
use sta_content::{Loadout, Profile, Races, StartPos, StartingUnits, Warning};
use sta_core::{Fixed, PlayerId};
use std::collections::BTreeSet;

use crate::command::TeamOp;
use crate::setup::{GameSetup, PlayerSetup};
use crate::world::EntityKind;
use crate::Sim;

/// Distance between starting units, map units.
pub const START_SPACING: i32 = 250;

impl Sim {
    /// [`Sim::from_setup_with_warnings`], then each seat's starting forces on
    /// its start position (`MapDef::start_for(seat id)`).
    pub fn from_setup_with_starts(s: &GameSetup, races: &Races) -> (Sim, Vec<Warning>) {
        let starts: Vec<_> = s.players.iter().filter_map(|p| {
            Some((p, s.map.start_for(p.id.0)?, SeatStart::resolve(s, races, p)))
        }).collect();
        let mut replaced = Vec::new();
        if armada_one_skirmish(s) {
            for (p, _, start) in &starts {
                // Keep a seat's authored fleet if the replacement cannot be resolved.
                if !start.loadout.units.is_empty() {
                    replaced.push(p.id);
                }
            }
        }
        let (mut sim, mut warnings) = Sim::spawn_setup(s, &replaced);
        let mut warned = BTreeSet::new();
        for (p, position, start) in starts {
            if !start.keep_fleet && let Some(race) = races.get_playable(&p.race).or_else(|| races.get(&p.race)) {
                let (family, entries) = race.start_units(start.units);
                for (index, odf) in entries.iter().enumerate() {
                    if let Some(key) = s.content.key(odf).filter(|&key| s.content.unit(key).is_some()) {
                        // Placed; whatever of its lifecycle the sim does not run is listed once.
                        if warned.insert((race.stem.clone(), index)) {
                            warnings.extend(crate::start_effects::warnings(&s.content, &format!("{}.odf", race.stem), &race.name, odf, key));
                        }
                        continue;
                    }
                    if warned.insert((race.stem.clone(), index)) {
                        warnings.push(Warning::new(
                            format!("{}.odf", race.stem),
                            format!("race {}: {family} entry for {odf}.odf is unresolved or unsupported; not spawned", race.name),
                        ));
                    }
                }
            }
            sim.place_start(p.id, position, &start.loadout);
            if let Some(table) = start.table {
                if let Some(cap) = table.max_dilithium {
                    sim.edit_team_pool(p.id, TeamOp::DilithiumCapacityA1, cap);
                }
                if table.max_crew > 0 {
                    sim.edit_team_pool(p.id, TeamOp::CapacityRaw, Fixed::from_int(table.max_crew));
                }
            }
            if let Some(total) = start.officers {
                // Only stations placed by the map are included in its total.
                // A Standard fallback's new station adds its gain on top.
                let gains = if start.keep_fleet {
                    sim.production.a1_station_gains(&sim.units, &s.content, p.id)
                } else {
                    Fixed::ZERO
                };
                let base = Fixed::from_bits(Fixed::from_int(total).to_bits().saturating_sub(gains.to_bits()));
                sim.economy.set_personnel(p.id, start.loadout.crew, Some(base.max(Fixed::from_int(-1_000_000_000))));
                continue;
            }
            let a1 = s.content.a1_officers();
            let limit = (!a1).then(|| s.content.rules().officer_limit(s.options.officer_limit as usize))
                .flatten().map(Fixed::from_int);
            if !a1 && limit.is_none() && !s.content.rules().officer_limits.is_empty() {
                warnings.push(Warning::new("RTS_CFG.h", format!("officer choice {} is unavailable for player {}", s.options.officer_limit, p.id.0)));
            }
            sim.economy.set_personnel(p.id, start.loadout.crew, limit);
        }
        (sim, warnings)
    }

    /// Place `loadout` for `player` on `start` and set its stock.
    pub fn place_start(&mut self, player: PlayerId, start: &StartPos, loadout: &sta_content::Loadout) {
        let places = start.spawn_points(loadout.units.len(), Fixed::from_int(START_SPACING));
        for (&key, (pos, heading)) in loadout.units.iter().zip(places) {
            let key = self.content.as_deref().map_or(key, |db| self.owner_class(db, key, player));
            self.spawn_def(key, player, pos, heading);
        }
        self.economy.set_stock(player, loadout.stock);
        self.economy.set_personnel(player, loadout.crew, None);
    }
}

fn armada_one_skirmish(s: &GameSetup) -> bool {
    s.content.profile() == Profile::Sta1Classic && s.map.mission.is_none()
}

pub(crate) fn fleet_def(def: &sta_content::UnitDef) -> bool {
    def.a1_officer_upgrade_gain.is_none()
        && matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
}

struct SeatStart {
    units: StartingUnits,
    keep_fleet: bool,
    table: Option<Team>,
    officers: Option<i32>,
    loadout: Loadout,
}

impl SeatStart {
    fn resolve(s: &GameSetup, races: &Races, p: &PlayerSetup) -> Self {
        let choice = s.options.armada_one_start.filter(|_| armada_one_skirmish(s));
        let units = choice.map_or(StartingUnits::Standard, |c| c.units);
        let map = units == StartingUnits::Map;
        let table = if map { s.map.a1_teams.get(usize::from(p.id.0)).copied() } else { None };
        let keep_fleet = map && s.map.owned_by(p.id.0).any(|o| {
            s.content.key(&o.odf).and_then(|k| s.content.unit(k)).is_some_and(fleet_def)
        });
        // No original reads ctfUnits# (static). Do not resolve or report
        // missing race units when the seat keeps its authored fleet.
        let mut loadout = if keep_fleet {
            Loadout { units: Vec::new(), stock: [Fixed::ZERO; 4], crew: None, source: "map".into() }
        } else {
            races.loadout_with_units(&s.content, &p.race, s.options.starting_resources, units)
        };
        let stock = if map {
            table.map(|team| team.stock)
        } else {
            choice.map(|Start { stock, .. }| stock)
        }.filter(|stock| stock.valid());
        if let Some(values) = stock {
            loadout.stock = [Fixed::from_int(values.dilithium), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
            loadout.crew = Some(Fixed::from_int(values.crew));
        } else if keep_fleet {
            let header = s.content.rules().legacy_start();
            let number = |v: i64| Fixed::from_int(v.clamp(0, 1_000_000_000) as i32);
            loadout.stock[0] = header.dilithium.map(number).unwrap_or(Fixed::ZERO);
            loadout.crew = header.crew.map(number);
        }
        Self { units, keep_fleet, table, officers: stock.map(|v| v.officers), loadout }
    }
}

/// The additional units placed on the spawn grid for a seat, and its
/// initial stock. Authored map objects already have their own positions.
/// Deployment, spawning and the replay check use the same resolution.
pub fn match_loadout(s: &GameSetup, races: &Races, p: &PlayerSetup) -> Loadout {
    SeatStart::resolve(s, races, p).loadout
}

/// A portable hash of what [`Sim::from_setup_with_starts`] would give each
/// seat of `s` from `races`: per seat that has a start on the map, the seat
/// id, the resolved units (by content name, in spawn order), the stock and the
/// crew. A replay stores it so that a replay rebuilt on other race data is
/// refused instead of desyncing; the rules themselves stay in the race ODFs.
/// FNV-1a over fixed-width little-endian fields, equal on every platform.
pub fn loadouts_hash(s: &GameSetup, races: &Races) -> u64 {
    fn eat(h: &mut u64, bytes: &[u8]) {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in &s.players {
        if s.map.start_for(p.id.0).is_none() {
            continue;
        }
        let loadout = match_loadout(s, races, p);
        eat(&mut h, &[p.id.0]);
        eat(&mut h, &(loadout.units.len() as u32).to_le_bytes());
        for &key in &loadout.units {
            let name = s.content.name(key).unwrap_or("");
            eat(&mut h, &(name.len() as u32).to_le_bytes());
            eat(&mut h, name.as_bytes());
        }
        for v in loadout.stock {
            eat(&mut h, &v.to_bits().to_le_bytes());
        }
        match loadout.crew {
            Some(c) => {
                eat(&mut h, &[1]);
                eat(&mut h, &c.to_bits().to_le_bytes());
            }
            None => eat(&mut h, &[0]),
        }
    }
    h
}

#[cfg(test)]
pub(crate) mod armada_one_tests;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::{fake, RaceDef, Races};
    use sta_core::TeamId;

    use super::*;
    use crate::setup::{Control, GameOptions};
    use crate::WorldSource;

    fn setup() -> GameSetup {
        let player = |i: u8| PlayerSetup { id: PlayerId(i), team: TeamId(i), race: "fx".into(), control: Control::Idle };
        GameSetup {
            seed: 3,
            map: Arc::new(fake::two_bases()),
            content: Arc::new(fake::db()),
            players: vec![player(0), player(1), player(2)],
            options: GameOptions::default(),
        }
    }

    #[test]
    fn armada_one_standard_start_replaces_only_the_participating_map_fleet() {
        let mut s = setup();
        let map = Arc::make_mut(&mut s.map);
        let template = map.objects[0].clone();
        for (odf, owner) in [
            ("fx_station", Some(0)), ("fx_frigate", Some(1)),
            ("fx_station", Some(2)), ("fx_frigate", None),
        ] {
            map.objects.push(sta_content::MapObject {
                odf: odf.into(), owner, label: None, ..template.clone()
            });
        }
        let fleet = |s: &GameSetup, sim: Sim| sim.view().units.iter()
            .filter(|u| matches!(s.content.name(u.def), Some("fx_station" | "fx_frigate")))
            .map(|u| u.owner).collect::<Vec<_>>();
        assert_eq!(fleet(&s, Sim::from_setup_with_starts(&s, &Races::default()).0).len(), 4);
        let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic);
        for w in s.content.weapons() { b = b.weapon(w.clone()); }
        for u in s.content.units() { b = b.unit(u.clone()); }
        s.content = Arc::new(b.build().unwrap());
        assert_eq!(fleet(&s, Sim::from_setup(&s)).len(), 4);
        let (standard, _) = Sim::from_setup_with_starts(&s, &Races::default());
        assert_eq!(fleet(&s, standard), [PlayerId(2), crate::world::NEUTRAL]);
        Arc::make_mut(&mut s.map).mission = Some("fixture".into());
        assert_eq!(fleet(&s, Sim::from_setup_with_starts(&s, &Races::default()).0).len(), 4);
    }

    #[test]
    fn each_seat_with_a_start_gets_its_race_loadout() {
        let s = setup();
        let (sim, _) = Sim::from_setup_with_starts(&s, &Races::default());
        let view = sim.view();
        for seat in [0u8, 1] {
            let mine: Vec<_> = view.units.iter().filter(|u| u.owner == PlayerId(seat)).map(|u| s.content.name(u.def).unwrap()).collect();
            assert_eq!(mine, ["fx_yard", "fx_miner"], "seat {seat}");
            assert_eq!(view.players[seat as usize].resources[0], Fixed::from_int(4000));
        }
        // Slot 2 has no start position on the map: nothing.
        assert!(view.units.iter().all(|u| u.owner != PlayerId(2)));
        // The yard stands within a grid step of the start.
        let yard = view.units.iter().find(|u| u.owner == PlayerId(0)).unwrap();
        assert!((yard.pos.x - Fixed::from_int(-4000)).abs() <= Fixed::from_int(START_SPACING) && yard.pos.z.abs() <= Fixed::from_int(START_SPACING));
    }

    #[test]
    fn capture_the_flag_keeps_the_standard_force_and_replay_hash() {
        use sta_content::{ContentDb, MapObjective, Profile, UnitDef};

        let (races, warnings) = Races::load_with_profile(Profile::Sta2Classic, &mut |name, version| {
            match (name, version) {
                ("races.odf", 0) => Some("numberOfRaces=1\nrace0=fx".into()),
                ("fx.odf", 0) => Some("name=fx\ninstantActionSlot=0\nstandardUnits1=regular\nctfUnits1=other".into()),
                _ => None,
            }
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut s = setup();
        s.content = Arc::new(ContentDb::builder()
            .profile(Profile::Sta2Classic)
            .unit(UnitDef::new("regular", "craft"))
            .unit(UnitDef::new("other", "craft"))
            .build().unwrap());
        let standard = loadouts_hash(&s, &races);
        Arc::make_mut(&mut s.map).objective = MapObjective::CaptureTheFlag;
        assert_eq!(loadouts_hash(&s, &races), standard);
        let loadout = match_loadout(&s, &races, &s.players[0]);
        assert_eq!(loadout.units, [s.content.key("regular").unwrap()]);
    }

    #[test]
    fn starts_are_deterministic() {
        let s = setup();
        let r = Races::default();
        assert_eq!(Sim::from_setup_with_starts(&s, &r).0.digest(), Sim::from_setup_with_starts(&s, &r).0.digest());
        assert_ne!(Sim::from_setup_with_starts(&s, &r).0.digest(), Sim::from_setup(&s).digest());
    }

    #[test]
    fn skirmish_spawns_every_authored_standard_unit_above_stock_a2s_nine_slots() {
        let mut race_odf = String::from("name=fx\ninstantActionSlot=0\n");
        for n in 1..=12 {
            race_odf.push_str(&format!("standardUnits{n}=fx_miner\n"));
        }
        race_odf.push_str("standardUnits40=fx_yard\n");
        let (races, warnings) = Races::load_with(&mut |name, version| match (name, version) {
            ("races.odf", 0) => Some("race0=fx".into()),
            ("fx.odf", 0) => Some(race_odf.clone()),
            _ => None,
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        let s = setup();
        let (sim, warnings) = Sim::from_setup_with_starts(&s, &races);
        assert!(warnings.is_empty(), "{warnings:?}");
        let view = sim.view();
        for seat in [PlayerId(0), PlayerId(1)] {
            let units = view.visible_to(seat).into_iter().filter(|u| u.owner == seat);
            let units = names(&s, units);
            assert_eq!(&units[..12], ["fx_miner"; 12]);
            assert_eq!(&units[12..], ["fx_yard"]);
        }
    }

    #[test]
    fn unresolved_authored_entries_warn_once_across_seats() {
        // Authored placement is covered here; missing FO lifecycle effects are separate.
        let s = setup();
        let races = Races::from_defs(vec![RaceDef {
            stem: "fx".into(), name: "fx".into(), display_key: None, slot: Some(0),
            interface: None, interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
            standard_units: vec!["fx_station".into(), "missing".into(), "fx_beam".into(), "fx_station".into()],
            minimal_units: vec!["fx_miner".into()], super_units: Vec::new(), stock: [7, 0, 0, 0],
            lots_stock: [0; 4], normal_crew: None, lots_crew: None,
        }]);
        let (sim, warnings) = Sim::from_setup_with_starts(&s, &races);
        let mine: Vec<_> = sim.view().units.iter()
            .filter(|u| u.owner == PlayerId(0))
            .map(|u| s.content.name(u.def).unwrap()).collect();
        assert_eq!(mine, ["fx_station", "fx_station"]);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().all(|w| w.file == "fx.odf" && w.message.contains("race fx")));
        assert!(warnings.iter().any(|w| w.message.contains("missing.odf") && w.message.contains("unresolved or unsupported")));
        assert!(warnings.iter().any(|w| w.message.contains("fx_beam.odf") && w.message.contains("unresolved or unsupported")));
        assert_eq!(sim.view().players[0].resources[0], Fixed::from_int(7));
    }

    /// `fake::db()` plus `fx_pod`, a start helper shaped like Roots'
    /// `all_ai_pod` / `fed_effectsS` with its `hidden` key as given.
    fn helper_setup(hidden: Option<&str>) -> (GameSetup, Races) {
        let fake = fake::db();
        let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        let mut pod = sta_content::UnitDef::new("fx_pod", "pod");
        pod.race = "fx".into();
        pod.hull = Fixed::from_int(100);
        pod.model = "effect_empty".into();
        // As the ODF loader types `hidden` (whole number, nonzero is on).
        pod.hidden = hidden.is_some_and(|h| h.parse::<i64>().is_ok_and(|v| v != 0));
        b = b.unit(pod);
        let mut s = setup();
        s.content = Arc::new(b.build().unwrap());
        s.players[1].control = Control::Ai("test".into());
        let races = Races::from_defs(vec![RaceDef {
            stem: "fx".into(), name: "fx".into(), display_key: None, slot: Some(0),
            interface: None, interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
            standard_units: vec!["fx_pod".into(), "fx_yard".into(), "fx_pod".into(), "fx_miner".into()],
            minimal_units: Vec::new(), super_units: Vec::new(), stock: [7, 0, 0, 0],
            lots_stock: [0; 4], normal_crew: None, lots_crew: None,
        }]);
        (s, races)
    }

    fn names<'a>(s: &GameSetup, units: impl IntoIterator<Item = &'a crate::UnitView>) -> Vec<String> {
        units.into_iter().map(|u| s.content.name(u.def).unwrap().to_owned()).collect()
    }

    #[test]
    fn hidden_start_entries_exist_but_no_player_sees_or_picks_them() {
        let (s, races) = helper_setup(Some("1"));
        let (mut sim, warnings) = Sim::from_setup_with_starts(&s, &races);
        assert!(warnings.is_empty(), "{warnings:?}");
        for _ in 0..90 {
            sim.step(&[]);
        }
        let view = sim.view();
        for seat in [0u8, 1] {
            let p = PlayerId(seat);
            // Placed in authored order, so scripts and later lifecycle rules find them...
            let all: Vec<_> = view.units.iter().filter(|u| u.owner == p).collect();
            assert_eq!(names(&s, all.iter().copied()), ["fx_pod", "fx_yard", "fx_pod", "fx_miner"], "seat {seat}");
            for u in &all {
                let pod = s.content.name(u.def) == Some("fx_pod");
                assert_eq!(u.flags.contains(crate::view::UnitFlags::SELECTABLE), !pod, "seat {seat} {:?}", u.id);
            }
            // ...but neither their owner nor anyone else sees them.
            for viewer in [0u8, 1, 2] {
                let seen = view.visible_to(PlayerId(viewer));
                assert!(seen.iter().all(|u| s.content.name(u.def) != Some("fx_pod")), "viewer {viewer}");
            }
            let mine = view.visible_to(p).into_iter().filter(|u| u.owner == p);
            assert_eq!(names(&s, mine), ["fx_yard", "fx_miner"], "seat {seat}");
        }
    }

    #[test]
    fn the_hidden_key_decides_not_the_class() {
        // The same pod with `hidden = 0`, or no key, is an ordinary visible unit.
        for hidden in [Some("0"), None] {
            let (s, races) = helper_setup(hidden);
            let (sim, _) = Sim::from_setup_with_starts(&s, &races);
            let view = sim.view();
            let mine: Vec<_> = view.visible_to(PlayerId(0)).into_iter().filter(|u| u.owner == PlayerId(0)).collect();
            assert_eq!(names(&s, mine.iter().copied()), ["fx_pod", "fx_yard", "fx_pod", "fx_miner"], "{hidden:?}");
            assert!(mine.iter().all(|u| u.flags.contains(crate::view::UnitFlags::SELECTABLE)), "{hidden:?}");
        }
    }

    #[test]
    fn hiding_changes_the_view_only() {
        // The same start with `hidden = 1` and `hidden = 0` runs the same world:
        // after 30 ticks every unit's state is equal apart from SELECTABLE, and
        // only the visible sets differ. (The digests differ by the content hash
        // alone, since the two ODFs differ.)
        let run = |hidden| {
            let (s, races) = helper_setup(Some(hidden));
            let (mut sim, _) = Sim::from_setup_with_starts(&s, &races);
            for _ in 0..30 {
                sim.step(&[]);
            }
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(s.content.clone())).unwrap();
            assert_eq!(restored.view(), sim.view(), "hidden = {hidden}");
            sim.view()
        };
        let (hid, shown) = (run("1"), run("0"));
        let strip = |v: &crate::WorldView| -> Vec<_> {
            v.units.iter().cloned().map(|mut u| {
                u.flags = u.flags.with(crate::view::UnitFlags::SELECTABLE, false);
                u
            }).collect()
        };
        assert_eq!(strip(&hid), strip(&shown));
        assert_eq!(hid.players, shown.players);
        assert_ne!(hid.visibility, shown.visibility);
    }
}
