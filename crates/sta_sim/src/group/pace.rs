//! Group pace rules (SIM-78, ADR 0011 G7; Armada II family).
//!
//! Evidence: read from the executable, static; `FORMATION_LEADER_SLOWDOWN` read
//! from data (CON-59); not measured (TOOL-26).

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::avoid::goal::STOPPED_SPEED;
use crate::command::MoveMode;
use crate::group::a1::is_a1_profile;
use crate::group::formation_move::{flat_dist_xz, is_formation_move_profile};
use crate::group::rotate_offset;

/// Per-member cruise and warp speed caps computed by [`Sim::group_pace_caps`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaceCap {
    A1LeaderThrottle(Fixed),
    A1FollowerSpeed(Fixed),
    MaxSpeeds { impulse: Option<Fixed>, warp: Option<Fixed> },
}

/// How much of the leader's speed above a fifth of it a formation follower may fly, `0` to `1`; `None`: it flies at
/// its own. `slot`: from the follower to its live slot; `to_chase`: from the leader to its chase point
/// (`pathLeadDistance` ahead on its way, or its aim point where that is nearer), `None` for a leader without a goal;
/// `leader_flies`: it is faster than a stopped craft; `near`: the follower's `tooCloseToTurn`.
///
/// Armada II family (read from the executable, static): the follower flies to its slot at the leader's chase point.
/// It is held back when it has no farther to go there than the leader to the chase point, or is `near` its live
/// slot: the more the farther it is from that slot, and most as it comes `near` its goal. A leader without a goal
/// holds back only who is `near` its slot. Different here: a follower that has passed its slot at the chase point
/// flies at a fifth of the leader's speed. The original gives it no new steering until the slot is ahead of it again;
/// STA64 steers at the slot at the leader's aim point, which may be far ahead.
fn follower_share(slot: (Fixed, Fixed), to_chase: Option<(Fixed, Fixed)>, leader_flies: bool, near: Fixed) -> Option<Fixed> {
    let len = |v: (Fixed, Fixed)| flat_dist_xz(Vec3 { x: v.0, y: Fixed::ZERO, z: v.1 }, Vec3::ZERO);
    let way = to_chase.unwrap_or((Fixed::ZERO, Fixed::ZERO));
    let goal = (slot.0 + way.0, slot.1 + way.1);
    let (leader_left, off, left) = (len(way), len(slot), len(goal));
    if left <= near {
        return leader_flies.then(|| left / near);
    }
    if goal.0 * way.0 + goal.1 * way.1 < Fixed::ZERO {
        return Some(Fixed::ZERO);
    }
    if left > leader_left && off > near {
        return None;
    }
    Some(if off < leader_left { Fixed::ONE - off / leader_left } else { Fixed::ONE })
}

/// [`follower_share`] for a follower at warp in a group the player or the computer player formed; `lead`: the
/// leader's `pathLeadDistance`.
fn share_at_warp(slot: (Fixed, Fixed), to_chase: (Fixed, Fixed), lead: Fixed) -> Option<Fixed> {
    let way = crate::world::unit_heading(to_chase);
    let ahead = -(slot.0 * way.0 + slot.1 * way.1);
    (ahead >= Fixed::ZERO).then(|| (Fixed::ONE - ahead / lead).max(Fixed::ZERO))
}

impl Sim {
    pub(crate) fn is_group_member_warping(&self, u: &crate::Entity) -> bool {
        (self.warp_allowed() && self.scripted.is_warp(u.id) && u.stats.warp_speed > u.stats.max_speed)
            || self.approach_warp.contains(u.id)
    }

    /// Per-member cruise and warp speed caps `(EntityId, PaceCap)` for active
    /// movement groups under the Armada II family rules (ADR 0011 G7),
    /// ascending by `EntityId` (Armada I delegates to
    /// [`Sim::a1_group_pace_caps`]).
    ///
    /// - In both move modes, the leader is capped at
    ///   `group.min_cruise_speed * rules.leader_slowdown` (or
    ///   `group.min_warp_speed * rules.leader_slowdown` when warping).
    /// - Warp-capable members on a `MoveWarp` order are not impulse-capped so
    ///   they can all accelerate past `0.9 * max_speed` and enter warp
    ///   together.
    /// - In `MoveMode::Formation`, a follower not in G6 solo-plan mode is held back by
    ///   [`follower_share`] (at warp [`share_at_warp`]), or flies at its own speed.
    /// - In `MoveMode::Group`, followers are not paced (inferred), except in file past a solid
    ///   ([`Sim::file_pace`]).
    /// - A mission script fleet's group (`Group::script_fleet`, B1b): a follower at warp is
    ///   capped at the group's warp pace alone, not at the leader-relative factor, so one that
    ///   passes its slot keeps warping toward its own end point and leaves warp by its own
    ///   distance to it, whatever the leader does. Armada II's fleet followers fly the group's
    ///   slowest warp speed × `FORMATION_LEADER_SLOWDOWN` while warping, and each one's warp
    ///   ends by its own end-point test (read from the executable, static; the overshoot matches
    ///   bench K1). Player groups keep the rule above (ADR 0011 G7, the cohesion decision).
    pub(crate) fn group_pace_caps(
        &self,
        nebula_caps: &[(EntityId, (Fixed, Fixed))],
    ) -> Vec<(EntityId, PaceCap)> {
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return Vec::new();
        }
        if is_a1_profile(self.content.as_deref()) {
            let mut out = self.a1_group_pace_caps(nebula_caps);
            self.trail_pace(&mut out);
            return out;
        }
        let rules = self.group_rules();
        let slowdown = rules.leader_slowdown.max(Fixed::ZERO);
        let arrive_floor = crate::kinematics::arrive_distance();
        let scale_8 = Fixed::from_f64(0.8);
        let floor_2 = Fixed::from_f64(0.2);
        let mut out = Vec::new();

        for g in &self.groups.groups {
            let Some(leader_u) = self.units.get(g.leader) else {
                continue;
            };
            let group_cap = (g.min_cruise_speed * slowdown).max(Fixed::ZERO);
            let warp_group_cap = (g.min_warp_speed * slowdown).max(Fixed::ZERO);
            let leader_neb = nebula_caps
                .binary_search_by_key(&g.leader, |c| c.0)
                .ok()
                .map_or((Fixed::from_bits(i64::MAX), Fixed::from_bits(i64::MAX)), |i| nebula_caps[i].1);
            let leader_speed = leader_u.stats.max_speed.min(leader_neb.0).min(group_cap);
            let leader_warp_speed = leader_u.stats.warp_speed.min(leader_neb.1).min(warp_group_cap);
            let leader_warping = self.is_group_member_warping(leader_u);
            let leader_impulse = (!leader_warping).then_some(group_cap);
            let leader_warp = (leader_warping && g.min_warp_speed > Fixed::ZERO).then_some(warp_group_cap);
            if leader_impulse.is_some() || leader_warp.is_some() {
                out.push((g.leader, PaceCap::MaxSpeeds { impulse: leader_impulse, warp: leader_warp }));
            }

            if g.mode != MoveMode::Formation {
                continue;
            }
            let lead = leader_u.stats.path_lead.max(arrive_floor);
            let leader_offset = g.leader_member().offset;
            let to_chase = leader_u.target.map(|aim| {
                let way = (aim.x - leader_u.pos.x, aim.z - leader_u.pos.z);
                let left = flat_dist_xz(aim, leader_u.pos);
                if left > lead { (way.0 / left * lead, way.1 / left * lead) } else { way }
            });
            let leader_flies = leader_u.speed > Fixed::from_int(STOPPED_SPEED);

            for m in &g.members {
                if m.entity == g.leader || m.state.solo_target.is_some() {
                    continue;
                }
                let Some(u) = self.units.get(m.entity) else {
                    continue;
                };
                let rel = Vec3 {
                    x: m.offset.x - leader_offset.x,
                    y: m.offset.y - leader_offset.y,
                    z: m.offset.z - leader_offset.z,
                };
                let rot = rotate_offset(rel, leader_u.heading);
                let slot_now = Vec3 {
                    x: leader_u.pos.x + rot.x,
                    y: leader_u.pos.y + rot.y,
                    z: leader_u.pos.z + rot.z,
                };
                if g.script_fleet && self.is_group_member_warping(u) {
                    let in_warp = self.approach_warp.phase(u.id) == Some(crate::movement::approach::IN_WARP);
                    if in_warp && g.min_warp_speed > Fixed::ZERO {
                        out.push((m.entity, PaceCap::MaxSpeeds { impulse: None, warp: Some(warp_group_cap) }));
                    }
                    continue;
                }
                let near = u.stats.too_close_to_turn.max(arrive_floor);
                let slot = (slot_now.x - u.pos.x, slot_now.z - u.pos.z);
                let warping = self.is_group_member_warping(u);
                // At warp STA64 keeps its own measure (ADR 0011 G13): how far the follower is ahead of its slot on
                // the leader's way, against one leader lead.
                let share = if warping { to_chase.and_then(|way| share_at_warp(slot, way, lead)) } else { follower_share(slot, to_chase, leader_flies, near) };
                if let Some(f) = share {
                    let factor = scale_8 * f + floor_2;
                    let impulse = (!warping).then(|| (leader_speed * factor).max(Fixed::ZERO));
                    let in_warp = self.approach_warp.phase(u.id) == Some(crate::movement::approach::IN_WARP);
                    let warp = (warping && in_warp && g.min_warp_speed > Fixed::ZERO).then(|| {
                        let vi = u.stats.max_speed;
                        if leader_warp_speed > vi {
                            vi + (leader_warp_speed - vi) * factor
                        } else {
                            (leader_warp_speed * factor).max(Fixed::ZERO)
                        }
                    });
                    if impulse.is_some() || warp.is_some() {
                        out.push((m.entity, PaceCap::MaxSpeeds { impulse, warp }));
                    }
                }
            }
        }
        self.trail_pace(&mut out);
        self.add_file_pace(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    //! A mission script fleet's followers leave warp each on its own (B1b); a player's group keeps
    //! G7's leader-relative pace. On the approach scene's warp ships; nothing here is game data.

    use sta_content::{BorgFlight, BorgLinear, ContentDb, FlightControl, MoveStats, Profile, UnitDef};
    use sta_core::{EntityId, Fixed, PlayerId, Vec3};

    use super::PaceCap;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, MoveMode, Order};
    use crate::movement::approach::IN_WARP;
    use crate::movement::approach_tests;

    fn v(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    /// Three warp ships of player 1 sent far by one warp move in formation, run until every one
    /// is at warp; then the first follower is put well ahead of its slot (it has passed it, as
    /// the original's followers do when the leader leaves warp first). Its warp cap, as a player
    /// group and as a script fleet's.
    fn follower_warp_cap() -> (Fixed, Fixed, Fixed) {
        let db = std::sync::Arc::new(approach_tests::db(Profile::Sta2Classic, Some(1100)));
        let mut sim = approach_tests::sim_with(db.clone());
        let ship = db.key("st_destroy").unwrap();
        let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(ship, PlayerId(1), v(i * 150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        let order = Order::MoveWarp { units: ids.clone(), to: v(0, 60_000), queue: false };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        for g in &mut sim.groups.groups {
            g.mode = MoveMode::Formation;
        }
        for _ in 0..1200 {
            if ids.iter().all(|id| sim.approach_warp.phase(*id) == Some(IN_WARP)) {
                break;
            }
            sim.step(&[]);
        }
        assert!(ids.iter().all(|id| sim.approach_warp.phase(*id) == Some(IN_WARP)), "all three reach warp");
        let g = sim.groups.of_entity(ids[0]).expect("one group").clone();
        let follower = g.members.iter().map(|m| m.entity).find(|id| *id != g.leader).unwrap();
        let leader_pos = sim.units.get(g.leader).unwrap().pos;
        sim.units.get_mut(follower).unwrap().pos = Vec3 { z: leader_pos.z + Fixed::from_int(3000), ..leader_pos };
        let cap = |sim: &crate::Sim| {
            sim.group_pace_caps(&[]).into_iter().find(|(id, _)| *id == follower).and_then(|(_, c)| match c {
                PaceCap::MaxSpeeds { warp, .. } => warp,
                _ => None,
            })
        };
        let player = cap(&sim).expect("a player follower ahead of its slot is paced");
        assert!(sim.groups.mark_script_fleet(&ids));
        let fleet = cap(&sim).expect("a script fleet follower at warp keeps the group's warp pace");
        (player, fleet, g.min_warp_speed * sim.group_rules().leader_slowdown)
    }

    #[test]
    fn a_script_fleet_follower_past_its_slot_keeps_the_fleet_warp_pace_and_a_player_follower_is_held() {
        let (player, fleet, pace) = follower_warp_cap();
        assert_eq!(fleet, pace, "script fleet: the group's warp minimum times the slowdown, nothing leader-relative");
        assert!(player < pace, "player group (G7): held near the leader, {player:?} under {pace:?}");
    }

    /// The impulse cap of a follower set `behind` its leader on the way of a formation move north to
    /// south, by craft whose hulls keep pointing north (Borg flight control) or turn (`borg` false).
    fn cap_behind(borg: bool, behind: i32, leader_ordered: bool) -> Option<Fixed> {
        let fx = Fixed::from_int;
        let mut u = UnitDef::new("fx_box", "craft");
        u.movement = MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 1.0);
        if borg {
            u.movement.control = FlightControl::Borg;
            let linear = BorgLinear { braccel_control_stiffness: fx(4), front_back_inertia: fx(5), too_slow_to_turn: fx(4) };
            u.movement.borg = Some(BorgFlight { sets: [linear; 2], max_rotation_speed: Fixed::ONE, rotation_acceleration: fx(2), rotation_stiffness: fx(2) });
        }
        u.hull = fx(1000);
        u.radius = fx(30);
        let db = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).unit(u).build().unwrap();
        let mut sim = approach_tests::sim(db);
        let ship = sim.content().unwrap().key("fx_box").unwrap();
        let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(ship, PlayerId(1), v(i * 150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        let order = Order::Move { units: ids.clone(), to: v(150, -7000), queue: false, mode: Some(MoveMode::Formation) };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        for _ in 0..300 {
            sim.step(&[]);
        }
        let g = sim.groups.of_entity(ids[0]).expect("one group").clone();
        let follower = g.members.iter().map(|m| m.entity).find(|id| *id != g.leader).unwrap();
        let leader = sim.units.get_mut(g.leader).unwrap();
        assert_eq!(leader.heading.1 > Fixed::ZERO, borg, "which way the hull points: {:?}", leader.heading);
        if !leader_ordered {
            leader.target = None;
        }
        let at = leader.pos;
        sim.units.get_mut(follower).unwrap().pos = Vec3 { z: at.z + fx(behind), ..at };
        sim.group_pace_caps(&[]).into_iter().find(|(id, _)| *id == follower).and_then(|(_, c)| match c {
            PaceCap::MaxSpeeds { impulse, .. } => impulse,
            _ => None,
        })
    }

    /// A Borg craft flies with any side ahead: its followers are held back when they are ahead on
    /// the way, not when they are on the side the leader's hull points to.
    #[test]
    fn a_follower_is_ahead_or_behind_along_the_leaders_way() {
        for borg in [false, true] {
            assert_eq!(cap_behind(borg, 1500, true), None, "borg {borg}: behind");
            assert!(cap_behind(borg, -1500, true).is_some(), "borg {borg}: ahead");
        }
    }

    #[test]
    fn a_leader_without_a_goal_holds_back_only_who_is_near_its_slot() {
        for borg in [false, true] {
            assert_eq!(cap_behind(borg, -1500, false), None, "borg {borg}");
        }
        let (slot, near) = ((Fixed::from_int(30), Fixed::ZERO), Fixed::from_int(60));
        assert_eq!(super::follower_share(slot, None, true, near), Some(Fixed::from_f64(0.5)));
        assert_eq!(super::follower_share(slot, None, false, near), None, "both have arrived");
    }

    /// The leader's chase point is 200 ahead; the follower's place in that way, `along` ahead of its slot and
    /// `aside` of it.
    #[test]
    fn a_follower_is_held_back_by_the_ways_left_to_the_chase_point() {
        let fx = Fixed::from_int;
        let share = |along: i32, aside: i32| super::follower_share((fx(-aside), fx(-along)), Some((Fixed::ZERO, fx(200))), true, fx(20));
        assert_eq!(share(0, 0), Some(Fixed::ONE), "on its slot: the leader's speed");
        assert_eq!(share(100, 0), Some(Fixed::from_f64(0.5)));
        assert_eq!(share(-30, 0), None, "behind: farther to go than the leader");
        assert_eq!(share(-10, 0), Some(Fixed::ONE - fx(10) / fx(200)), "a little behind: near its slot");
        assert_eq!(share(10, 150), None, "far aside: farther to go than the leader");
        assert_eq!(share(190, 0), Some(Fixed::from_f64(0.5)), "near its goal: by the way left to it");
        assert_eq!(share(900, 0), Some(Fixed::ZERO), "past its goal");
    }

    /// Three warp ships, staggered, sent far across the map by one warp move in formation and run to the end, as
    /// a player group or a script fleet: the leader, and per ship the tick its warp ended.
    fn warp_exits(script_fleet: bool) -> (EntityId, Vec<(EntityId, u64)>) {
        let db = std::sync::Arc::new(approach_tests::db(Profile::Sta2Classic, Some(1100)));
        let mut sim = approach_tests::sim_with(db.clone());
        let ship = db.key("st_destroy").unwrap();
        let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(ship, PlayerId(1), v(i * 150, -i * 400), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        let order = Order::MoveWarp { units: ids.clone(), to: v(0, 7_500), queue: false };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        for g in &mut sim.groups.groups {
            g.mode = MoveMode::Formation;
        }
        if script_fleet {
            assert!(sim.groups.mark_script_fleet(&ids));
        }
        let leader = sim.groups.of_entity(ids[0]).expect("one group").leader;
        let mut warped = [false; 3];
        let mut exits: [Option<u64>; 3] = [None; 3];
        for t in 0..4000u64 {
            sim.step(&[]);
            for (i, id) in ids.iter().enumerate() {
                let in_warp = sim.approach_warp.phase(*id) == Some(IN_WARP);
                if in_warp {
                    warped[i] = true;
                } else if warped[i] && exits[i].is_none() {
                    exits[i] = Some(t);
                }
            }
            if exits.iter().all(Option::is_some) {
                break;
            }
        }
        let rows = ids.iter().zip(exits).map(|(id, exit)| (*id, exit.expect("every ship warps and leaves warp"))).collect();
        (leader, rows)
    }

    #[test]
    fn a_script_fleet_warp_move_run_to_its_end_ends_each_ships_warp_on_its_own() {
        let exit = |rows: &[(EntityId, u64)], id: EntityId| rows.iter().find(|r| r.0 == id).unwrap().1;
        let (leader, player) = warp_exits(false);
        let (fleet_leader, fleet) = warp_exits(true);
        assert_eq!(leader, fleet_leader);
        let ahead = player.iter().map(|r| r.0).find(|id| *id != leader && exit(&player, *id).abs_diff(exit(&player, leader)) <= 5);
        let ahead = ahead.expect("player group (G7): a follower near its slot is held to the leader and leaves warp with it, give or take a few ticks");
        assert!(exit(&fleet, ahead) + 20 < exit(&fleet, leader), "script fleet: that follower leaves warp on its own, before the leader: {fleet:?}");
        let ticks: std::collections::BTreeSet<u64> = fleet.iter().map(|r| r.1).collect();
        assert_eq!(ticks.len(), 3, "script fleet: each ship's warp ends at its own tick: {fleet:?}");
    }

    #[test]
    fn the_sim_reports_one_ship_moves_and_shows_group_leaders_and_attack_orders() {
        let db = std::sync::Arc::new(approach_tests::db(Profile::Sta2Classic, Some(1100)));
        let mut sim = approach_tests::sim_with(db.clone());
        let ship = db.key("st_destroy").unwrap();
        let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(ship, PlayerId(1), v(i * 150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        let foe = sim.spawn_def(ship, PlayerId(2), v(0, 900), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let cmd = |seq, o| Command { player: PlayerId(1), seq, kind: CommandKind::Order(o) };
        let out = sim.step(&[
            cmd(1, Order::Move { units: ids[..2].to_vec(), to: v(0, 5000), queue: false, mode: None }),
            cmd(2, Order::MoveWarp { units: vec![ids[2]], to: v(0, 9000), queue: false }),
        ]);
        let ordered: Vec<_> = out.events.iter().filter(|e| matches!(e, crate::SimEvent::Ordered { .. })).collect();
        assert_eq!(ordered, [&crate::SimEvent::Ordered { units: vec![ids[2]], player: PlayerId(1), seq: 2, kind: crate::OrderedKind::MoveWarp, by_script: false }], "a group move raises nothing");
        // The same seat and seq again, this time a script's move in the seat's name: told apart.
        let out = sim.step(&[Command { player: PlayerId(1), seq: 2, kind: CommandKind::ScriptOrder(Order::MoveWarp { units: vec![ids[2]], to: v(0, 9500), queue: false }) }]);
        assert!(out.events.contains(&crate::SimEvent::Ordered { units: vec![ids[2]], player: PlayerId(1), seq: 2, kind: crate::OrderedKind::MoveWarp, by_script: true }));
        let leader = sim.groups.of_entity(ids[0]).unwrap().leader;
        let out = sim.step(&[cmd(3, Order::Attack { units: vec![ids[2]], target: foe })]);
        let rows = &out.view.attrs.order_rows;
        assert_eq!(rows.iter().map(|r| (r.unit, r.leader, r.attack)).collect::<Vec<_>>(), [(ids[0], Some(leader), None), (ids[1], Some(leader), None), (ids[2], None, Some(foe))]);
    }
}
