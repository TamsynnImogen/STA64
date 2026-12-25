//! `Edit::ScriptReplace` (#2028 batch S1): what the Fleet Operations hook's `ReplaceObject`
//! carries over and when it links the new unit to the old one. Invented names and values.

use std::sync::Arc;

use sta_content::def::{PromotionDef, RankDef};
use sta_content::{ContentDb, MapDef, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, FreighterHold, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::specials::CloakState;
use crate::view::UnitFlags;
use crate::{Sim, SimEvent, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// `fake::db()` and the cloakers of the specials fixture on `profile`, plus a ranked patrol
/// craft (promotion at 10) and a freighter with a hold of 30 for each resource.
fn content(profile: Profile) -> Arc<ContentDb> {
    content_with(profile, Vec::new(), |_| {})
}

/// [`content`] with `weapons` added and `edit` applied to every unit.
pub(super) fn content_with(profile: Profile, weapons_extra: Vec<sta_content::WeaponDef>, edit: impl Fn(&mut sta_content::UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = crate::specials::fixture::defs();
    let (stock_units, stock_weapons) = crate::specials::fixture::stock_defs();
    // Shots fly (and show in the view's shot rows) under the ordnance flight rules.
    let mut features = fake.features().clone();
    features.ordnance_flight = true;
    let mut b = ContentDb::builder().profile(profile).features(features);
    for w in fake.weapons().cloned().chain(weapons).chain(stock_weapons).chain(weapons_extra) {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned().chain(units).chain(stock_units) {
        // A cruiser with an engine system (its engines start online).
        if u.odf == "fx_cruiser" {
            u.system_hit_points[0] = n(50);
        }
        edit(&mut u);
        b = b.unit(u);
    }
    let mut patrol = fake.units().find(|u| u.odf == "fx_frigate").unwrap().clone();
    patrol.odf = "rx_patrol".into();
    patrol.rank = Some(RankDef { level: 1, worth_xp: n(1), promotion: Some(PromotionDef { odf: "fx_frigate".into(), required_xp: n(10), stock: [Fixed::ZERO; 4], crew: Fixed::ZERO }) });
    let mut hauler = fake.units().find(|u| u.odf == "fx_miner").unwrap().clone();
    hauler.odf = "rx_hauler".into();
    hauler.holds = Some([n(30); sta_content::resources::SLOTS]);
    // A craft class without an engine system: its engines never come online.
    let mut hulk = fake.units().find(|u| u.odf == "fx_cruiser").unwrap().clone();
    hulk.odf = "rx_hulk".into();
    hulk.system_hit_points[0] = Fixed::ZERO;
    for u in [&mut patrol, &mut hauler, &mut hulk] {
        edit(u);
    }
    Arc::new(b.unit(patrol).unit(hauler).unit(hulk).build().unwrap())
}

fn world(profile: Profile) -> (Sim, Arc<ContentDb>) {
    world_of(content(profile))
}

/// A two-seat game on `db`.
pub(super) fn world_of(db: Arc<ContentDb>) -> (Sim, Arc<ContentDb>) {
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    (sim, db)
}

/// `odf` for `owner`, `ahead` units along +z, facing +z.
pub(super) fn spawn(sim: &mut Sim, db: &ContentDb, odf: &str, owner: u8, ahead: i32) -> EntityId {
    sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), Vec3::from_f32([0.0, 0.0, ahead as f32]), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn script(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }
}

/// Replace `old` by `odf` in a step; the new unit and the step's events.
fn replace(sim: &mut Sim, old: EntityId, odf: ContentKey) -> (EntityId, Vec<SimEvent>) {
    let events = sim.step(&[script(Edit::ScriptReplace { request: 9, old, odf })]).events;
    let new = events.iter().find_map(|e| match *e {
        SimEvent::ScriptSpawned { request: 9, id } => Some(id),
        _ => None,
    }).expect("a receipt");
    (new, events)
}

#[test]
fn only_a_craft_replaced_by_a_craft_is_linked() {
    for (from, to) in [("fx_station", "fx_yard"), ("fx_frigate", "fx_station")] {
        let (mut sim, db) = world(Profile::Fo4);
        let old = spawn(&mut sim, &db, from, 1, 0);
        sim.labels.insert(old, "post".into());
        let (new, events) = replace(&mut sim, old, db.key(to).unwrap());
        assert!(!sim.units.contains(old), "{from} -> {to}: the old unit goes");
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Replaced { .. })), "{from} -> {to}: other handles see it gone");
        assert!(sim.replacements.actors.get(new).is_none(), "{from} -> {to}: no replacement link");
        assert_eq!(sim.labels.get(new).map(String::as_str), Some("post"), "{from} -> {to}: the label is the builder's");
    }
}

#[test]
fn a_replacement_craft_keeps_the_motion_while_its_engines_run() {
    let (mut sim, db) = world(Profile::Fo4);
    let old = spawn(&mut sim, &db, "fx_frigate", 1, 0);
    {
        let u = sim.units.get_mut(old).unwrap();
        u.speed = n(40);
        u.omega = Fixed::from_f64(0.25);
    }
    let speed_omega = |sim: &Sim, id| sim.units.get(id).map(|u| (u.speed, u.omega)).unwrap();
    // As the edit lands, before the step moves anything.
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 1, old, odf: db.key("fx_cruiser").unwrap() }));
    let new = sim.units.iter().map(|u| u.id).max().unwrap();
    assert_eq!(speed_omega(&sim, new), (n(40), Fixed::from_f64(0.25)));
    // A class without engine hit points starts with its engines offline: it starts still.
    sim.units.get_mut(new).unwrap().speed = n(40);
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 2, old: new, odf: db.key("rx_hulk").unwrap() }));
    let hulk = sim.units.iter().map(|u| u.id).max().unwrap();
    assert_eq!(speed_omega(&sim, hulk), (Fixed::ZERO, Fixed::ZERO));
}

#[test]
fn ordnance_in_flight_at_the_old_craft_goes_on_to_the_new_one() {
    let (mut sim, db) = world(Profile::Fo4);
    let shooter = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
    let old = spawn(&mut sim, &db, "fx_frigate", 2, 300);
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target: old }) }]);
    for _ in 0..300 {
        if sim.view().shot_rows.iter().any(|s| s.target == old) {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.view().shot_rows.iter().any(|s| s.target == old), "a torpedo in flight");
    let (new, _) = replace(&mut sim, old, db.key("fx_cruiser").unwrap());
    // The frigate's own shots at the cruiser are not at issue.
    let targets: Vec<EntityId> = sim.view().shot_rows.iter().filter(|s| s.shooter == shooter).map(|s| s.target).collect();
    assert!(!targets.is_empty() && targets.iter().all(|&t| t == new), "{targets:?}");
}

#[test]
fn a_cloaked_craft_replaced_by_another_cloaker_stays_cloaked() {
    let (mut sim, db) = world(Profile::Fo4);
    let old = spawn(&mut sim, &db, "fx_cloaker_plain", 1, 0);
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![old], on: true }) }]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert_eq!(sim.specials.cloak_state(old), Some(CloakState::Cloaked));
    let (new, _) = replace(&mut sim, old, db.key("fx_cloaker_phase").unwrap());
    assert_eq!(sim.specials.cloak_state(new), Some(CloakState::Cloaked));
    assert!(sim.units.get(new).unwrap().flags.contains(UnitFlags::CLOAKED));
    // A craft with no device takes none.
    let (plain, _) = replace(&mut sim, new, db.key("fx_frigate").unwrap());
    assert_eq!(sim.specials.cloak_state(plain), None);
    assert!(!sim.units.get(plain).unwrap().flags.contains(UnitFlags::CLOAKED));
}

#[test]
fn a_freighters_load_moves_to_the_new_hold_capped_at_it() {
    let (mut sim, db) = world(Profile::Fo4);
    let old = spawn(&mut sim, &db, "fx_miner", 1, 0);
    sim.step(&[script(Edit::FreighterHold(old, FreighterHold::Amount(n(50))))]);
    let resource = sim.view().mission_objects.freighter(old).unwrap().resource;
    let (new, _) = replace(&mut sim, old, db.key("rx_hauler").unwrap());
    let row = *sim.view().mission_objects.freighter(new).unwrap();
    assert_eq!((row.resource, row.amount), (resource, n(30)));
}

#[test]
fn roots_carries_the_experience_past_the_old_classs_next_rank() {
    // The remainder is kept below zero too.
    for (profile, xp, kept) in [(Profile::Fo4, 25, 15), (Profile::Fo4, 6, -4), (Profile::Fo4, 10, 0), (Profile::Fo3, 25, 0)] {
        let (mut sim, db) = world(profile);
        let old = spawn(&mut sim, &db, "rx_patrol", 1, 0);
        sim.ranks.insert(old, n(xp));
        // Replaced in the edit, before the step's promotions.
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 1, old, odf: db.key("fx_cruiser").unwrap() }));
        let new = sim.units.iter().map(|u| u.id).max().unwrap();
        assert_eq!(sim.experience(new), n(kept), "{profile:?} {xp}");
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("a negative remainder is saved");
        assert_eq!(back.experience(new), n(kept));
    }
}
