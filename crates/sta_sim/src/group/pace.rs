//! Group pace rules (SIM-78, ADR 0011 G7; Armada II family).
//!
//! Evidence: read from the executable, static; `FORMATION_LEADER_SLOWDOWN` read
//! from data (CON-59); not measured (TOOL-26).

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::a1::is_a1_profile;
use crate::group::formation_move::is_formation_move_profile;
use crate::group::rotate_offset;

/// Per-member cruise and warp speed caps computed by [`Sim::group_pace_caps`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaceCap {
    A1LeaderThrottle(Fixed),
    A1FollowerSpeed(Fixed),
    MaxSpeeds { impulse: Option<Fixed>, warp: Option<Fixed> },
}

/// The share of its leader's speed at which a follower `ahead` of its place flies: 1 at the place, falling to a fifth
/// one leader lead (`path_lead`) ahead of it. `None` behind the place, where it catches up at its own speed.
pub(crate) fn follower_share(ahead: Fixed, path_lead: Fixed) -> Option<Fixed> {
    if ahead < Fixed::ZERO {
        return None;
    }
    let lead = path_lead.max(crate::kinematics::arrive_distance());
    let f = (Fixed::ONE - ahead / lead).max(Fixed::ZERO).min(Fixed::ONE);
    Some(Fixed::from_f64(0.8) * f + Fixed::from_f64(0.2))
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
    /// - In `MoveMode::Formation`, a follower behind its live slot is uncapped
    ///   and catches up at its own speed; one level with or ahead of its slot
    ///   (not in G6 solo-plan mode) is capped at `leader_speed * (0.8 * f + 0.2)`,
    ///   where `f` falls linearly from `1` at the slot to `0` one leader lead
    ///   (`path_lead.max(arrive_distance)`) ahead of it.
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
            let leader_offset = g.leader_member().offset;
            let fwd = leader_u.heading;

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
                let rot = rotate_offset(rel, fwd);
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
                let dx = u.pos.x - slot_now.x;
                let dz = u.pos.z - slot_now.z;
                let ahead = dx * fwd.0 + dz * fwd.1;
                if let Some(factor) = follower_share(ahead, leader_u.stats.path_lead) {
                    let warping = self.is_group_member_warping(u);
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

    use sta_content::Profile;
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
        let order = Order::MoveWarp { units: ids.clone(), to: v(0, 60_000), queue: false, mode: None };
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

    /// Three warp ships, staggered, sent far across the map by one warp move in formation and run to the end, as
    /// a player group or a script fleet: the leader, and per ship the tick its warp ended.
    fn warp_exits(script_fleet: bool) -> (EntityId, Vec<(EntityId, u64)>) {
        let db = std::sync::Arc::new(approach_tests::db(Profile::Sta2Classic, Some(1100)));
        let mut sim = approach_tests::sim_with(db.clone());
        let ship = db.key("st_destroy").unwrap();
        let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(ship, PlayerId(1), v(i * 150, -i * 400), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        let order = Order::MoveWarp { units: ids.clone(), to: v(0, 7_500), queue: false, mode: None };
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
        let ahead = player.iter().map(|r| r.0).find(|id| *id != leader && exit(&player, *id) == exit(&player, leader));
        let ahead = ahead.expect("player group (G7): a follower near its slot is held to the leader and leaves warp with it");
        assert!(exit(&fleet, ahead) < exit(&fleet, leader), "script fleet: that follower leaves warp on its own, before the leader: {fleet:?}");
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
            cmd(2, Order::MoveWarp { units: vec![ids[2]], to: v(0, 9000), queue: false, mode: None }),
        ]);
        let ordered: Vec<_> = out.events.iter().filter(|e| matches!(e, crate::SimEvent::Ordered { .. })).collect();
        assert_eq!(ordered, [&crate::SimEvent::Ordered { units: vec![ids[2]], player: PlayerId(1), seq: 2, kind: crate::OrderedKind::MoveWarp, by_script: false }], "a group move raises nothing");
        // The same seat and seq again, this time a script's move in the seat's name: told apart.
        let out = sim.step(&[Command { player: PlayerId(1), seq: 2, kind: CommandKind::ScriptOrder(Order::MoveWarp { units: vec![ids[2]], to: v(0, 9500), queue: false, mode: None }) }]);
        assert!(out.events.contains(&crate::SimEvent::Ordered { units: vec![ids[2]], player: PlayerId(1), seq: 2, kind: crate::OrderedKind::MoveWarp, by_script: true }));
        let leader = sim.groups.of_entity(ids[0]).unwrap().leader;
        let out = sim.step(&[cmd(3, Order::Attack { units: vec![ids[2]], target: foe })]);
        let rows = &out.view.attrs.order_rows;
        assert_eq!(rows.iter().map(|r| (r.unit, r.leader, r.attack)).collect::<Vec<_>>(), [(ids[0], Some(leader), None), (ids[1], Some(leader), None), (ids[2], None, Some(foe))]);
    }
}
