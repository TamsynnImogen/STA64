//! The stage machines of the four fleet classes (read from the Armada II executable, static; not
//! measured; Roots' changes in [`super::rules`]).
//!
//! - **Move fleet** (idle, transit): a new destination sends the fleet there in its formation;
//!   the transit ends when every live member is near the destination or after a time-out. A
//!   destination set during a transit is sent once the fleet is idle again, but the arrival test
//!   already measures against it.
//! - **Siege fleet** (idle, rally, breach, attack, defence): it gathers in column at a rally point
//!   short of the destination, toward its first member; when gathered (or after a time-out) it
//!   forms the column in place and breaks through: the enemy armed stations in a square around
//!   the rally point, nearest first, are attacked one at a time by the artillery ships, else the
//!   line ships, while a spotter flies close to a defence the fleet cannot see. With no defence
//!   left it moves to the destination in column and stays there in its attack stage, attacking
//!   defences that appear and never leaving it. With neither artillery nor line ships it falls
//!   back to its defence stage, which gathers it again from where it is. There is no retreat:
//!   fleet strength and losses are never read. Each breach and attack tick the line ships answer
//!   an attack on a member.
//! - **Attack fleet** (idle, rally, move in, attack): a short wait, then a move in the X
//!   formation; it attacks once fewer than a quarter of its list is far from the destination and
//!   one member is close (no time-out: it can wait for ever), then every member attacks what it
//!   sees until no member has been hit for a while and a minimum time has passed, when it forms up
//!   in place and goes idle.
//! - **Defend fleet** (idle, rally, defence; made by mods only): it gathers at the destination,
//!   then guards the allied stations around it, answering attacks with every member, and moves to
//!   a random point near the destination when quiet for a while (never by warp).

use sta_core::EntityId;
use sta_sim::command::{AlertState, Edit, Order};
use sta_sim::view::Relation;
use sta_sim::world::EntityKind;

use super::rules::{Assault, List, RallyCheck};
use super::store::{Fleet, Kind, Live, P3, Stage, Turn};
use crate::api::a2::objects::has_cloak;
use crate::api::pos_f64;

/// The siege fleet moves in the column formation, the attack fleet in the X formation.
const COLUMN: i64 = 1;
const X: i64 = 2;

pub(super) fn run(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    match f.kind {
        Kind::Move => move_fleet(t, f, live),
        Kind::Siege => siege_fleet(t, f, live),
        Kind::Attack => attack_fleet(t, f, live),
        Kind::Defend => defend_fleet(t, f, live),
    }
}

fn enter(t: &Turn<'_>, f: &mut Fleet, stage: Stage) {
    f.stage = stage;
    f.since = t.now;
}

fn dist(a: P3, b: P3) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

fn all_within(live: &[Live], at: P3, radius: f64) -> bool {
    live.iter().all(|l| dist(l.pos, at) <= radius)
}

fn in_list(live: &[Live], list: List) -> Vec<&Live> {
    live.iter().filter(|l| l.list == list).collect()
}

fn move_fleet(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    match f.stage {
        Stage::Idle if f.dest_set => {
            t.send(f, live, f.dest, f.formation, f.warp);
            f.dest_set = false;
            enter(t, f, Stage::Transit);
        }
        Stage::Transit if all_within(live, f.dest, t.rules.move_arrival) || t.elapsed(f.since, t.rules.move_timeout) => {
            enter(t, f, Stage::Idle);
        }
        _ => {}
    }
}

/// The rally point: the offset from the destination toward the first live member.
fn rally_point(t: &Turn<'_>, f: &Fleet, live: &[Live]) -> P3 {
    let from = live[0].pos;
    let d = (from.0 - f.dest.0, from.1 - f.dest.1, from.2 - f.dest.2);
    let len = dist(from, f.dest);
    if len == 0.0 {
        return f.dest;
    }
    let k = t.rules.rally_offset / len;
    (f.dest.0 + d.0 * k, f.dest.1 + d.1 * k, f.dest.2 + d.2 * k)
}

fn gather(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    f.rally = rally_point(t, f, live);
    t.send(f, live, f.rally, COLUMN, f.warp);
    enter(t, f, Stage::Rally);
}

fn siege_fleet(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    match f.stage {
        // The destination flag is not cleared: a later destination only reaches the attack
        // stage's move.
        Stage::Idle if f.dest_set => gather(t, f, live),
        Stage::Rally => {
            let arrived = match t.rules.rally_check {
                RallyCheck::AllShips => all_within(live, f.rally, t.rules.rally_radius),
                // The last member of the list; one still being built counts as not there.
                RallyCheck::LastShip => {
                    let last = f.members.last().map(|&raw| EntityId(raw));
                    live.iter().find(|l| Some(l.id) == last).is_some_and(|l| dist(l.pos, f.rally) <= t.rules.rally_radius)
                }
            };
            let timed_out = !arrived && t.elapsed(f.since, t.rules.rally_timeout);
            if arrived || timed_out {
                if timed_out || t.rules.formup_on_arrival {
                    t.form_in_place(live, COLUMN);
                }
                build_breach_list(t, f);
                enter(t, f, Stage::Breach);
            }
        }
        Stage::Breach => {
            refresh_breach_list(t, f);
            if f.breach.list.is_empty() {
                t.send(f, live, f.dest, COLUMN, f.warp);
                enter(t, f, Stage::Attack);
            }
            let assault = assault_ships(t, live);
            if assault.is_empty() {
                // Overrides the attack stage just entered: gather again next tick.
                defend_against_attacks(t, f, live);
                enter(t, f, Stage::Defense);
            } else {
                take_out_next_defence(t, f, live, &assault);
                defend_against_attacks(t, f, live);
            }
        }
        Stage::Attack => {
            refresh_breach_list(t, f);
            let assault = assault_ships(t, live);
            if !f.breach.list.is_empty() && !assault.is_empty() {
                take_out_next_defence(t, f, live, &assault);
            }
            defend_against_attacks(t, f, live);
        }
        Stage::Defense => gather(t, f, live),
        _ => {}
    }
}

/// The members that attack the defences.
fn assault_ships(t: &Turn<'_>, live: &[Live]) -> Vec<EntityId> {
    let ids = |list: List| live.iter().filter(|l| l.list == list).map(|l| l.id).collect::<Vec<_>>();
    match t.rules.assault {
        Assault::WholeFleet => live.iter().map(|l| l.id).collect(),
        Assault::TypeLists => {
            let artillery = ids(List::Artillery);
            if artillery.is_empty() { ids(List::Line) } else { artillery }
        }
    }
}

/// The enemy armed stations in the square around the rally point, nearest to it first. One under construction is no
/// building yet and takes no attack order.
///
/// Bug-compatible: the engine also compares the distance to the rally point and to the
/// destination against the squared radius, a test nearly always true, so the area is the square.
fn build_breach_list(t: &mut Turn<'_>, f: &mut Fleet) {
    let half = t.rules.rally_offset + t.rules.turret_buffer;
    let team = f.team;
    let c = &*t.c;
    let mut found: Vec<(f64, EntityId)> = c
        .view
        .units
        .iter()
        .filter(|u| !u.flags.contains(sta_sim::view::UnitFlags::DYING) && !sta_sim::context::under_construction(u))
        .filter(|u| team.is_some_and(|team| c.relation(team, u.owner) == Relation::Enemy))
        .filter(|u| c.def(u).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station && !d.hardpoints.is_empty()))
        .filter_map(|u| {
            let p = pos_f64(u.pos);
            ((p.0 - f.rally.0).abs() <= half && (p.2 - f.rally.2).abs() <= half).then(|| (dist(p, f.rally), u.id))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    f.breach.list = found.into_iter().map(|(_, id)| id).collect();
    f.breach.index = 0;
    f.breach.assigned = false;
    f.breach.spotter = None;
    f.breach.built_at = Some(t.now);
}

fn refresh_breach_list(t: &mut Turn<'_>, f: &mut Fleet) {
    if f.breach.built_at.is_none_or(|at| t.elapsed(at, t.rules.recompute_defences)) {
        build_breach_list(t, f);
    }
}

/// Work on the current defence: move on when it is gone, send a spotter when the fleet cannot
/// see it, and give it to the assault ships once.
fn take_out_next_defence(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live], assault: &[EntityId]) {
    if f.breach.list.is_empty() {
        return;
    }
    if f.breach.index >= f.breach.list.len() {
        build_breach_list(t, f);
        return;
    }
    let target = f.breach.list[f.breach.index];
    if t.c.alive(target).is_none() {
        f.breach.index += 1;
        f.breach.assigned = false;
        return;
    }
    spot(t, f, live, target);
    if !f.breach.assigned {
        let spotter = f.breach.spotter.map(|(s, _)| s);
        let units: Vec<EntityId> = assault.iter().copied().filter(|id| Some(*id) != spotter).collect();
        if !units.is_empty() {
            t.order(units, |units| Order::Attack { units, target });
        }
        f.breach.assigned = true;
    }
}

/// A defence whose middle is not over ground in the fleet's team's sight (read from the executable, static; a large
/// one can be seen by its edge before that) gets a spotter: the first member able to spot from the
/// scout, other, line, frigate and artillery lists, which cloaks (nothing happens without a
/// cloaking device) and flies to a point inside its sensor range of the target.
fn spot(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live], target: EntityId) {
    let Some(team) = f.team else { return };
    if t.c.unit(target).is_some_and(|u| t.c.view.spot_in_sight(team, u.pos)) {
        return;
    }
    if let Some((s, on)) = f.breach.spotter
        && on == target
        && live.iter().any(|l| l.id == s && l.can_spot)
    {
        return;
    }
    let order = [List::Scout, List::Other, List::Line, List::Frigate, List::Artillery];
    let Some(spotter) = order.iter().find_map(|list| live.iter().find(|l| l.list == *list && l.can_spot)) else {
        f.breach.spotter = None;
        return;
    };
    f.breach.spotter = Some((spotter.id, target));
    let Some(at) = t.c.unit(target).map(|u| pos_f64(u.pos)) else { return };
    let stand_off = (spotter.sensor - t.rules.spotting_buffer).max(0.0);
    let len = dist(spotter.pos, at);
    let k = if len > stand_off { (len - stand_off) / len } else { 0.0 };
    let to = (spotter.pos.0 + (at.0 - spotter.pos.0) * k, spotter.pos.1 + (at.1 - spotter.pos.1) * k, spotter.pos.2 + (at.2 - spotter.pos.2) * k);
    let to = crate::api::to_vec3(to.0, to.1, to.2);
    t.order(vec![spotter.id], |units| Order::Cloak { units, on: true });
    // A spotter with a cloaking device goes to green alert after the cloak call (read from the
    // executable, static). The engine asks its other conditions for cloaking (research, energy,
    // a working system) here too; the device alone decides in STA64.
    if has_cloak(t.c, spotter.id) {
        t.c.edit(Edit::Alert(spotter.id, AlertState::Green));
    }
    t.order(vec![spotter.id], |units| Order::Move { units, to, queue: false, mode: None });
}

/// The first member of the victim lists hit lately by a live craft that is no station calls the
/// line ships (that are not on low movement autonomy and are enemies of the attacker) to attack
/// the attacker; the same victim at most once per throttle period.
fn defend_against_attacks(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    let lists = t.rules.victim_lists;
    let window = t.rules.under_attack_window;
    let defenders: Vec<&Live> = in_list(live, List::Line);
    answer_attacks(t, f, lists.iter().flat_map(|list| in_list(live, *list)).map(|l| l.id).collect(), window, &defenders);
}

fn answer_attacks(t: &mut Turn<'_>, f: &mut Fleet, victims: Vec<EntityId>, window: f64, defenders: &[&Live]) {
    let Some(team) = f.team else { return };
    for victim in victims {
        let Some(by) = t.hit_within(victim, window) else { continue };
        let attacker = t.c.alive(by).filter(|u| t.c.def(u).is_none_or(|d| EntityKind::of_def(d) == EntityKind::Craft)).map(|u| u.owner);
        let Some(owner) = attacker else { continue };
        if f.defended.is_some_and(|(v, at)| v == victim && !t.elapsed(at, t.rules.defender_throttle)) {
            return;
        }
        // A defender repairing another ship is skipped (under the Fleet Operations hook also one
        // on its way to repair). The hook's skip of a ship warping alone on the player's order
        // needs no rule: that order took it out of the fleet.
        let units: Vec<EntityId> = defenders
            .iter()
            .filter(|l| l.autonomy != 0 && t.relation(team, owner) == Relation::Enemy && !super::store::repair_busy(t, l.id))
            .map(|l| l.id)
            .collect();
        if !units.is_empty() {
            t.order(units, |units| Order::Attack { units, target: by });
        }
        f.defended = Some((victim, t.now));
        return;
    }
}

fn attack_fleet(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    match f.stage {
        Stage::Idle if f.dest_set => enter(t, f, Stage::Rally),
        Stage::Rally if t.elapsed(f.since, t.rules.attack_rally_wait) => {
            t.send(f, live, f.dest, X, f.warp);
            enter(t, f, Stage::MoveIn);
        }
        Stage::MoveIn => {
            // The share counts the whole list, members still being built included.
            let far = live.iter().filter(|l| dist(l.pos, f.dest) > t.rules.attack_far).count();
            let failed = far as f64 / f.members.len() as f64 >= t.rules.attack_failure_rate;
            let close = live.iter().any(|l| dist(l.pos, f.dest) < t.rules.attack_close);
            if !failed && close {
                t.order(live.iter().map(|l| l.id).collect(), |units| Order::AttackAny { units });
                f.mark = t.now;
                enter(t, f, Stage::Attack);
            }
        }
        Stage::Attack => {
            let hit = live.iter().any(|l| t.hit_within(l.id, t.rules.attack_quiet).is_some());
            if !hit && t.now.saturating_sub(f.mark) > super::rules::ticks(t.rules.attack_min_time) {
                t.form_in_place(live, 0);
                f.dest_set = false;
                enter(t, f, Stage::Idle);
            }
        }
        _ => {}
    }
}

fn defend_fleet(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    match f.stage {
        Stage::Idle if f.dest_set => {
            f.rally = f.dest;
            t.send(f, live, f.rally, X, f.warp);
            enter(t, f, Stage::Rally);
        }
        Stage::Rally => {
            if all_within(live, f.rally, t.rules.defend_rally_radius) || t.elapsed(f.since, t.rules.defend_rally_timeout) {
                t.form_in_place(live, 0);
                f.stations_at = None;
                refresh_stations(t, f);
                f.mark = t.now;
                t.order(live.iter().map(|l| l.id).collect(), |units| Order::AttackAny { units });
                enter(t, f, Stage::Defense);
            }
        }
        Stage::Defense => {
            refresh_stations(t, f);
            let quiet = !live.iter().any(|l| t.hit_within(l.id, t.rules.defend_under_attack).is_some());
            if quiet && t.now.saturating_sub(f.mark) > super::rules::ticks(t.rules.defend_wait) {
                let to = random_point(t, f);
                // Never by warp, whatever `TryToWarp` says.
                t.send(f, live, to, X, false);
                f.mark = t.now;
            }
            let mut victims = f.stations.clone();
            for list in [List::Artillery, List::Frigate, List::Other, List::Scout, List::Line] {
                victims.extend(in_list(live, list).iter().map(|l| l.id));
            }
            let all: Vec<&Live> = live.iter().collect();
            answer_attacks(t, f, victims, t.rules.defend_under_attack, &all);
        }
        _ => {}
    }
}

/// The allied live stations in the square around the destination.
fn refresh_stations(t: &mut Turn<'_>, f: &mut Fleet) {
    if f.stations_at.is_some_and(|at| !t.elapsed(at, t.rules.defend_recompute)) {
        return;
    }
    let half = t.rules.defend_area;
    let c = &*t.c;
    f.stations = c
        .view
        .units
        .iter()
        .filter(|u| !u.flags.contains(sta_sim::view::UnitFlags::DYING))
        .filter(|u| f.team.is_some_and(|team| team != u.owner && c.relation(team, u.owner) == Relation::Ally))
        .filter(|u| c.def(u).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station))
        .filter(|u| {
            let p = pos_f64(u.pos);
            (p.0 - f.dest.0).abs() <= half && (p.2 - f.dest.2).abs() <= half
        })
        .map(|u| u.id)
        .collect();
    f.stations_at = Some(t.now);
}

/// A point at a random distance below the defend area from the destination in a random 3D
/// direction. Its x and z are kept inside the map less the `MAP_EDGE_BUFFER` of `RTS_CFG.h` on
/// each side, its height stays as drawn (read from the executable, static). Drawn from the mission
/// seed, the fleet and the tick, so a replay draws the same point.
fn random_point(t: &Turn<'_>, f: &Fleet) -> P3 {
    let mut state = t.c.seed ^ (u64::from(t.fid) << 40) ^ t.now;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let dir = loop {
        let v = (next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0);
        let len = dist(v, (0.0, 0.0, 0.0));
        if len > 1e-6 && len <= 1.0 {
            break (v.0 / len, v.1 / len, v.2 / len);
        }
    };
    let r = next() * t.rules.defend_area;
    let mut p = (f.dest.0 + dir.0 * r, f.dest.1 + dir.1 * r, f.dest.2 + dir.2 * r);
    if let Some((lo, hi)) = t.c.map_bounds {
        let (lo, hi) = (pos_f64(lo), pos_f64(hi));
        let edge = t.c.content.as_deref().map_or(0.0, |db| f64::from(db.rules().cfg.map_edge_margin().to_f32()));
        // The far side first, so a map narrower than two buffers ends at the near one.
        p.0 = p.0.min(hi.0 - edge).max(lo.0 + edge);
        p.2 = p.2.min(hi.2 - edge).max(lo.2 + edge);
    }
    p
}
