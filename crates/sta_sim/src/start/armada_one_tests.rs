use super::*;
use crate::WorldSource;
use crate::replay::{Recorder, Replay};
use crate::setup::{Control, GameOptions};
use sta_content::a1_start::Stock;
use sta_content::{A1BaseOfficers, ContentDb, RaceDef, Rules, fake};
use sta_core::TeamId;
use std::sync::Arc;

fn n(value: i32) -> Fixed { Fixed::from_int(value) }

const SELECTION: Stock = Stock { dilithium: 4102, crew: 6703, officers: 181 };

pub(crate) fn scenario(mode: StartingUnits) -> (GameSetup, Races) {
    let fake = fake::db();
    let mut builder = ContentDb::builder().profile(Profile::Sta1Classic);
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    // The generic moon fixture uses an Armada II planet class.
    for mut unit in fake.units().filter(|u| u.odf != "fx_moon").cloned() {
        if unit.odf == "fx_station" {
            unit.a1_base_officers = Some(A1BaseOfficers { gain: 20, maximum_upgrades: 0, upgrade: None });
        }
        builder = builder.unit(unit);
    }
    let rules = Rules::from_header("int cfgMaxOfficers = 71;\nint cfgMaxCrew = 9010;\nint cfgStartingCrew = 3651;\nint cfgStartingDilithium = 2501;\n").0;
    let mut map = fake::two_bases();
    map.objects[0] = sta_content::MapObject {
        odf: "fx_station".into(), owner: Some(0), label: None, pos: map.starts[0].pos, ..map.objects[0].clone()
    };
    map.a1_teams = (0..8).map(|i| Team {
        stock: Stock { dilithium: 5300 + i, crew: 3200 + i, officers: 136 + i },
        max_dilithium: Some(n(7700 + i)),
        max_crew: 6300 + i,
    }).collect();
    let setup = GameSetup {
        seed: 31, map: Arc::new(map), content: Arc::new(builder.build().unwrap().with_rules(rules)),
        players: [Control::Human, Control::Ai("test".into())].into_iter().enumerate().map(|(i, control)| PlayerSetup {
            id: PlayerId(i as u8), team: TeamId(i as u8), race: "fx".into(), control,
        }).collect(),
        options: GameOptions {
            armada_one_start: Some(Start { units: mode, stock: SELECTION }),
            ..GameOptions::default()
        },
    };
    let races = Races::from_defs(vec![RaceDef {
        stem: "fx".into(), name: "fx".into(), display_key: None, slot: Some(0),
        interface: None, interface_sprites: None, interface_sprites_override_global: false,
        single_player_music: None, multiplayer_music: None, music_tracks: Vec::new(),
        standard_units: vec!["fx_yard".into(), "fx_station".into()],
        minimal_units: vec!["fx_miner".into()],
        super_units: vec!["fx_miner".into(), "fx_frigate".into(), "fx_miner".into()],
        stock: [0; 4], lots_stock: [0; 4], normal_crew: None, lots_crew: None,
    }]);
    (setup, races)
}

fn fleet<'a>(s: &'a GameSetup, sim: &Sim, seat: u8) -> Vec<&'a str> {
    sim.view().units.iter().filter(|unit| unit.owner == PlayerId(seat))
        .map(|unit| s.content.name(unit.def).unwrap()).collect()
}

#[test]
fn modes_replace_each_seats_fleet_and_apply_the_three_numbers_independently() {
    let mut hashes = BTreeSet::new();
    for (units, expected, gain) in [
        (StartingUnits::Standard, vec!["fx_yard", "fx_station"], 20),
        (StartingUnits::Minimal, vec!["fx_miner"], 0),
        (StartingUnits::Super, vec!["fx_miner", "fx_frigate", "fx_miner"], 0),
    ] {
        let (s, races) = scenario(units);
        assert!(hashes.insert(loadouts_hash(&s, &races)));
        let (sim, warnings) = Sim::from_setup_with_starts(&s, &races);
        assert!(warnings.is_empty(), "{warnings:?}");
        for seat in [0, 1] {
            assert_eq!(fleet(&s, &sim, seat), expected);
            let player = &sim.view().players[usize::from(seat)];
            assert_eq!(player.resources[0], n(SELECTION.dilithium));
            assert_eq!(player.crew, Some(n(SELECTION.crew)));
            assert_eq!(player.officers[1], n(SELECTION.officers + gain));
            assert_eq!(sim.crew_capacity(PlayerId(seat)), Some(n(9010)));
        }
    }
}

#[test]
fn map_units_preserve_each_populated_seat_and_use_standard_for_an_empty_one() {
    let (mut s, races) = scenario(StartingUnits::Map);
    for authored in ["fx_station", "fx_frigate"] {
        Arc::make_mut(&mut s.map).objects[0].odf = authored.into();
        let (sim, warnings) = Sim::from_setup_with_starts(&s, &races);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(fleet(&s, &sim, 0), [authored]);
        assert_eq!(fleet(&s, &sim, 1), ["fx_yard", "fx_station"]);
        for (seat, player) in sim.view().players.iter().enumerate() {
            let team = s.map.a1_teams[seat];
            assert_eq!(player.resources[0], n(team.stock.dilithium));
            assert_eq!(player.crew, Some(n(team.stock.crew)));
            assert_eq!(player.officers[1], n(team.stock.officers + if seat == 1 { 20 } else { 0 }));
            assert_eq!(sim.crew_capacity(player.id), Some(n(team.max_crew)));
            assert_eq!(sim.economy.a1_dilithium_cap(&s.content, player.id), team.max_dilithium);
        }
    }
}

#[test]
fn low_and_zero_map_totals_survive_a_snapshot_and_replay_with_a_station() {
    let (mut s, races) = scenario(StartingUnits::Map);
    for officers in [0, 10, 140] {
        Arc::make_mut(&mut s.map).a1_teams[0].stock = Stock { dilithium: 0, crew: 0, officers };
        let mut rec = Recorder::new_with_starts(&s, &races);
        let player = &rec.sim().view().players[0];
        assert_eq!(player.resources[0], Fixed::ZERO);
        assert_eq!(player.crew, Some(Fixed::ZERO));
        assert_eq!(player.officers[1], n(officers));
        rec.step(&[]);
        let digest = rec.sim().digest();
        let back = Sim::from_snapshot(&rec.sim().snapshot(), Some(s.content.clone())).unwrap();
        assert_eq!(back.digest(), digest);
        assert_eq!(back.view().players[0].officers[1], n(officers));
        let r = Replay::decode(&rec.finish().encode()).unwrap();
        assert_eq!(r.options, s.options);
        assert_eq!(r.map.a1_teams, s.map.a1_teams);
        assert_eq!(r.play_with_starts(s.content.clone(), &races).unwrap().digest(), digest);
    }
}

#[test]
fn other_profiles_and_missions_ignore_the_skirmish_selectors() {
    let (mut s, races) = scenario(StartingUnits::Super);
    Arc::make_mut(&mut s.map).mission = Some("fixture".into());
    let with = Sim::from_setup_with_starts(&s, &races).0;
    let choice = s.options.armada_one_start.take();
    assert_eq!(with.digest(), Sim::from_setup_with_starts(&s, &races).0.digest());
    s.content = Arc::new(fake::db());
    Arc::make_mut(&mut s.map).mission = None;
    let base = Sim::from_setup_with_starts(&s, &races).0;
    s.options.armada_one_start = choice;
    assert_eq!(base.digest(), Sim::from_setup_with_starts(&s, &races).0.digest());
}
