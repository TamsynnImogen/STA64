//! Draw scales and seat colours missions write (#2028 batch H1): kept, shown, saved, hashed once written
//! and a scale dropped with its unit. Invented names and values.

use sta_content::{ContentDb, MapDef, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

use crate::command::{Command, CommandKind, Edit};
use crate::script_draw::ScriptDrawRows;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::snapshot::SnapshotError;
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

/// Two seats and two craft of seat 0.
fn sim() -> (Sim, [EntityId; 2]) {
    let db = Arc::new(ContentDb::builder().unit(UnitDef::new("d_ship", "ship")).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let key = db.key("d_ship").unwrap();
    let ids = [0.0, 900.0].map(|x| sim.spawn_def(key, PlayerId(0), Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap());
    (sim, ids)
}

fn v(x: f64, y: f64, z: f64) -> [Fixed; 3] {
    [x, y, z].map(Fixed::from_f64)
}

fn reload(sim: &Sim) -> Sim {
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    back
}

#[test]
fn scales_and_seat_colours_are_kept_shown_saved_and_hashed() {
    let (mut sim, [a, b]) = sim();
    let before = sim.digest();
    assert!(!sim.apply_edit(PlayerId(0), &Edit::EntityScale(a, v(2.0, 2.0, 2.0))), "scripts and the bench only");
    assert!(!sim.apply_edit(PlayerId(0), &Edit::SeatColour(PlayerId(0), v(1.0, 0.0, 0.0))), "scripts and the bench only");
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(EntityId(9999), v(2.0, 2.0, 2.0))), "nothing there");
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::SeatColour(PlayerId(5), v(1.0, 0.0, 0.0))), "no such seat");
    assert_eq!(sim.digest(), before, "nothing written, nothing hashed");
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(b, v(0.5, 3.0, -1.0))));
    assert!(sim.apply_edit(PlayerId::BENCH, &Edit::EntityScale(a, v(2.0, 2.0, 2.0))));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SeatColour(PlayerId(1), v(0.25, 2.0, -0.5))));
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    let sim = reload(&sim);
    let view = sim.view();
    assert_eq!(view.appearance.script_scales, [(a, v(2.0, 2.0, 2.0)), (b, v(0.5, 3.0, -1.0))]);
    assert_eq!(view.appearance.seat_colours, [(PlayerId(1), v(0.25, 2.0, -0.5))], "unclamped");
    assert_eq!(view.appearance.script_scale(b), Some(v(0.5, 3.0, -1.0)));
    assert_eq!(view.appearance.seat_colour(PlayerId(0)), None);
}

#[test]
fn a_removed_or_dying_unit_takes_its_scale_with_it() {
    let remove = |id| [Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Remove(id)) }];
    let (mut plain, [a, b]) = sim();
    plain.step(&remove(a));
    let (mut sim, _) = sim();
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(a, v(2.0, 2.0, 2.0))));
    sim.step(&remove(a));
    assert!(sim.view().appearance.script_scales.is_empty());
    assert_eq!(sim.digest(), plain.digest(), "nothing of the write is left in the digest");
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(b, v(2.0, 2.0, 2.0))));
    let f = &mut sim.units.get_mut(b).unwrap().flags;
    *f = f.with(UnitFlags::DYING, true);
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(b, v(3.0, 3.0, 3.0))), "no write on a dying unit");
    sim.step(&[]);
    assert!(sim.script_draw.is_empty());
}

/// The snapshot of `sim` with its draw record replaced by `rows`, loaded.
fn load_with(sim: &Sim, rows: &ScriptDrawRows) -> Result<Sim, SnapshotError> {
    let bytes = sim.snapshot();
    let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
    let own = postcard::to_allocvec(&sim.script_draw.rows()).unwrap();
    // The records appended after it: the remembered drop-off stations, the resource plans, the
    // invincible flags, the converted Mine attacks, the freight motions, the `HardpointShift` nodes and the build-time modifier.
    let mut after = postcard::to_allocvec(&sim.economy.remembered_rows()).unwrap();
    after.extend(postcard::to_allocvec(&sim.economy.plan_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.game_speed_setting).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.invincible_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.ship_attack_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.freight_motions()).unwrap());
    after.extend(postcard::to_allocvec(&sim.weapons.shift_nodes_rec()).unwrap());
    after.extend(postcard::to_allocvec(&sim.production.build_time_percent()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.beam_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.mining_difficulty_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.invalid_targets.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.probe_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.enemy_of_all.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.last_special_beneficial.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.pending_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.warp_ins.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.map_depth).unwrap());
    after.extend(postcard::to_allocvec(sim.production.ai_build_time_rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.economy.ai_cost_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.unit_cost()).unwrap());
    after.extend(postcard::to_allocvec(&sim.wormhole_transit.emptied).unwrap());
    after.extend(postcard::to_allocvec(sim.scout_plans.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.plan_skips_tech).unwrap());
    after.extend(postcard::to_allocvec(&sim.flyby_runs.iter().map(|(id, run)| (id, *run)).collect::<Vec<_>>()).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.point_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.scripted_mission).unwrap());
    after.extend(postcard::to_allocvec(&sim.ferengi.salvage_record()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ai_team_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ferengi.homebound_record()).unwrap());
    after.extend(postcard::to_allocvec(sim.base_sites.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.threat_peaks.rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.objectives.seats().undecided()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.rounds()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.weapons_dropped).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.orders.saved()).unwrap());
    after.extend(postcard::to_allocvec(&sim.retreat_spots.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.next_tick_rec()).unwrap());
    after.extend(postcard::to_allocvec(&sim.gone_objects.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.ordnance.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.groups.filed().collect::<Vec<_>>()).unwrap());
    after.extend(postcard::to_allocvec(&sim.over_stations.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ai_levels).unwrap());
    after.extend(postcard::to_allocvec(&sim.wormhole_transit.ahead).unwrap());
    after.extend(postcard::to_allocvec(&sim.match_switches()).unwrap());
    after.extend(postcard::to_allocvec(&sim.death_rings.rec()).unwrap());
    after.extend(postcard::to_allocvec(&(sim.production.memory_rec(), sim.economy.trade_exit_rows())).unwrap());
    after.extend(postcard::to_allocvec(&sim.last_races.rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.subsystems.difficulty_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.weapons.banks_rec()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.pulses()).unwrap());
    after.extend(postcard::to_allocvec(&sim.script_fields_rec()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.push_waves()).unwrap());
    let rest = body.strip_suffix(after.as_slice()).expect("the later record is last");
    let mut out = rest.strip_suffix(own.as_slice()).expect("the record is before it").to_vec();
    out.extend(postcard::to_allocvec(rows).unwrap());
    out.extend(after);
    out.extend_from_slice(trailer);
    Sim::from_snapshot(&out, sim.content.clone())
}

fn corrupt(r: Result<Sim, SnapshotError>) -> bool {
    matches!(r, Err(SnapshotError::Corrupt(_)))
}

#[test]
fn a_snapshot_with_bad_draw_rows_is_refused() {
    let (sim, [a, b]) = sim();
    let one = v(1.0, 1.0, 1.0);
    assert!(load_with(&sim, &(vec![(a, one), (b, one)], vec![(PlayerId(0), one), (PlayerId(1), one)])).is_ok());
    assert!(corrupt(load_with(&sim, &(vec![(b, one), (a, one)], vec![]))), "scales out of order");
    assert!(corrupt(load_with(&sim, &(vec![], vec![(PlayerId(1), one), (PlayerId(0), one)]))), "colours out of order");
    assert!(corrupt(load_with(&sim, &(vec![(EntityId(9999), one)], vec![]))), "a unit that is gone");
    assert!(corrupt(load_with(&sim, &(vec![], vec![(PlayerId(4), one)]))), "a seat the match does not have");
    let mut dying = self::sim().0;
    let f = &mut dying.units.get_mut(a).unwrap().flags;
    *f = f.with(UnitFlags::DYING, true);
    assert!(corrupt(load_with(&dying, &(vec![(a, one)], vec![]))), "a dying unit");
}

#[test]
fn a_snapshot_cut_inside_the_draw_record_is_refused() {
    let (mut sim, [a, _]) = sim();
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::EntityScale(a, v(2.0, 2.0, 2.0))));
    let bytes = sim.snapshot();
    let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
    let mut cut = body[..body.len() - 4].to_vec();
    cut.extend_from_slice(trailer);
    assert!(corrupt(Sim::from_snapshot(&cut, sim.content.clone())));
}
