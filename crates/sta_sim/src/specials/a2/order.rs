//! Carrying out the order to use a special: its targets, its cost and its recharge.

use super::*;
use crate::combat::fire_node::{self, Muzzle};

/// How a special is asked for.
#[derive(Clone, Copy)]
struct Asks {
    /// Its weapon must be researched.
    research: bool,
    /// A team that cannot pay for it is told what it lacks.
    says_lack: bool,
    /// Terrain artillery asks that the player sees the unit it is aimed at
    /// ([`a_commanded_special_asks_sight`](crate::specials::rules::a_commanded_special_asks_sight)).
    sight: bool,
}

impl Sim {
    /// A player's special order the cast refused, to a craft that may use the weapon but cannot
    /// fire it now (Armada II family; read from the executables, static: neither the press nor
    /// the order asks recharge, special energy, switched-off weapons or a cloak). True when the
    /// craft takes the order.
    ///
    /// - A special without a target gets one try and no order is stored, so nothing waits: it
    ///   drops the craft's warp and its ordered target as any press does ([`Sim::press_special`]); a weapon that is recharging
    ///   or short of energy or ammunition fires no shot and spends nothing, but its
    ///   `regularWeaponDelay` still holds the regular weapons. With the weapons off, or under a
    ///   cloak that does not let the weapon fire, the try does nothing more.
    /// - A special with a target replaces the craft's orders and is held
    ///   ([`Sim::hold_a2_special`]), an aimed one shared with Armada I too: the craft closes in; in reach a recharging or short weapon
    ///   spends the order without a shot, while weapons that are off keep it, tried again every
    ///   tick, until another order, a stop or the target's loss ends it.
    ///
    /// Computer players fire their specials by their own rule, which asks readiness first, and give
    /// no such order; a mission script does, at a target. A weapon with a multi-ship requirement
    /// stores no order in the original and is left out here; its press without a target still counts
    /// (`orders::special_press`).
    pub(crate) fn take_unready_a2_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> bool {
        if !db.features().special_order_approach || self.ai_seats.contains(&player) {
            return false;
        }
        let Some(caster) = self.units.get(id).filter(|u| (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO && !u.is_unfinished()).cloned() else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = ordered_at(db, def, slot, self.specials.assimilated(id)) else { return false };
        let dip = self.diplomacy();
        let may_use = !w.multi_ship
            && !self.specials.stasis(id, self.clock)
            && !self.specials.is_gemini(id)
            && !tech_beam_full(w, def, self.specials.assimilated(id).count())
            && (!self.a2_order_asks_research(db, player) || self.a2_researched(db, &caster, w, dip));
        let unready = self.a2_special_unready(db, id, slot);
        let refused = self.a2_special_refuses(db, id, slot, target);
        if !may_use || !refused && !unready && self.trigger_allows(db, &caster, def, w, dip) && self.a2_special_in_reach(db, id, slot, target) {
            return false;
        }
        if target != Target::None {
            return self.a2_special_hold_valid(db, player, id, slot, target);
        }
        if rule.target() != A2Target::Immediate {
            return false;
        }
        self.press_special(db, player, id, slot, true);
        if unready {
            self.hold_regular_weapons(db, &caster, def, w);
        }
        true
    }

    /// The `regularWeaponDelay` of `id`'s special in `slot` when its order is spent without a
    /// shot: the engine applies it as the trigger takes the order, before the weapon's own update
    /// drops the shot (read from the executable, static).
    pub(crate) fn delay_for_unfired_special(&mut self, db: &ContentDb, id: EntityId, slot: u8) {
        let Some(caster) = self.units.get(id).cloned() else { return };
        let Some(def) = db.unit(caster.def) else { return };
        let Some((_, w, _)) = ordered_at(db, def, slot, self.specials.assimilated(id)) else { return };
        self.hold_regular_weapons(db, &caster, def, w);
    }

    /// Uses `id`'s special in `slot` at `target`, if its weapon is researched and may fire now. `None` when the slot
    /// holds no Armada II family special.
    pub(crate) fn order_a2_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> Option<bool> {
        self.cast_a2_special(db, player, id, slot, target, Asks { research: true, says_lack: false, sight: true })
    }

    /// [`Sim::order_a2_special`] for a player's own command, which says what the team lacks for it
    /// ([`SimEvent::StartRefused`]). A craft that uses its special of its own accord, or tries a held order again,
    /// says nothing: it would repeat the line for as long as it tries.
    pub(crate) fn pressed_a2_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> Option<bool> {
        self.cast_a2_special(db, player, id, slot, target, Asks { research: true, says_lack: true, sight: true })
    }

    /// [`Sim::order_a2_special`] for a special already commanded: a behaviour controller's order to its own craft, a
    /// mission script's order, or a held order that comes in reach. Whether that asks for the research and
    /// for sight of the target is the game's rule (`a_commanded_special_asks_research`, `a_commanded_special_asks_sight`).
    pub(crate) fn commanded_a2_special(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> Option<bool> {
        let research = crate::specials::rules::a_commanded_special_asks_research(db.profile());
        let sight = crate::specials::rules::a_commanded_special_asks_sight(db.profile());
        self.cast_a2_special(db, player, id, slot, target, Asks { research, says_lack: false, sight })
    }

    fn cast_a2_special(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
        asks: Asks,
    ) -> Option<bool> {
        let unit = self.units.get(id)?;
        let def = db.unit(unit.def)?;
        let (_, weapon, _) = weapon_at_with(db, def, slot, self.specials.assimilated(id))?;
        self.with_infestation(db, id, target, weapon.key, |sim| sim.cast_a2_special_native(db, player, id, slot, target, asks))
    }

    fn cast_a2_special_native(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        slot: u8,
        target: Target,
        asks: Asks,
    ) -> Option<bool> {
        let caster = self.units.get(id)?.clone();
        let def = db.unit(caster.def)?;
        let (mount, w, rule) = weapon_at_with(db, def, slot, self.specials.assimilated(id))?;
        debug_assert_eq!(SpecialKind::of(w), Some(SpecialKind::A2(rule.target)));
        if (player.is_player() && caster.owner != player)
            || caster.hull[0] <= Fixed::ZERO
            || caster.is_unfinished()
        {
            return Some(false);
        }
        self.make_first_waits(db, id);
        if w.bio_pulse.is_some() {
            return Some(self.order_bio_pulse(db, player, &[id], slot, target, asks.research));
        }
        if self.a2_special_refuses(db, id, slot, target) {
            return Some(false);
        }
        // CannonImp stores the selected entity's world position at firing
        // and clears its entity target before creating the position ordnance.
        let target = if terrain_artillery(w, rule) && let Target::Entity(id) = target {
            let Some(target) = self.units.get(id).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) else {
                return Some(false);
            };
            if player.is_player() && !self.players.is_empty()
                && (self.wormhole_transit.is_stuffed(id) || db.unit(target.def).is_some_and(EntityKind::hidden))
            {
                return Some(false);
            }
            if asks.sight && player.is_player() && !self.players.is_empty() {
                let shared = crate::sensors::compute_memo(
                    &mut self.nav.sight, &self.units, Some(db), Diplomacy::new(&self.players, &self.relations),
                    &self.specials, &self.subsystems, self.clock, self.bounds,
                ).shared;
                if !shared.iter().any(|(owner, ids)| *owner == player && ids.binary_search(&id).is_ok()) {
                    return Some(false);
                }
            }
            Target::Point(target.pos)
        } else {
            target
        };
        // An active toggled special that needs a target, ordered at a target again, is switched
        // off ([`Sim::a2_toggle_refire`]): in reach the order ends there, counted as fired; out of
        // reach the craft closes in and fires anew on arrival.
        // A beam whose shot timer still runs drops the switch-off ([`Sim::a2_switch_off_dropped`]).
        // In reach the switch-off goes through the weapon's trigger first: weapons switched off or
        // held, or a cloak that does not let the weapon fire, refuse it and the order is kept
        // (read from the executable, static).
        if self.a2_toggle_refire(db, id, slot, target) {
            let in_reach = self.a2_special_in_reach(db, id, slot, target);
            if in_reach && !self.trigger_allows(db, &caster, def, w, self.diplomacy()) {
                return Some(false);
            }
            if !self.a2_switch_off_dropped(db, id, slot, w) {
                self.specials.a2.channels.retain(|c| (c.source, c.slot) != (id, slot));
            }
            let _ = self.cancel_federation(id, slot, Target::None);
            if in_reach {
                return Some(true);
            }
        }
        if let Some(result) = self.cancel_federation(id, slot, target) {
            return Some(result);
        }
        // A repeated order with no target switches an active weapon off when its `toggle` is set (the
        // engine's special-attack handler; the regeneration, speed-boost and area-effect classes force it on;
        // read from the executable, static). A self-destruct's class leaves `toggle` off, yet a second order
        // cancels its countdown (measured on the original).
        let toggle = match rule.effect {
            A2Effect::SelfDestruct(_) => Some(Status::Destruct(slot)),
            A2Effect::Regeneration(_) => Some(Status::Regenerate(slot)),
            _ => None,
        };
        let switches_off = w.toggle || matches!(rule.effect, A2Effect::SelfDestruct(_));
        if switches_off
            && target == Target::None
            && let Some(index) = self.specials.a2.effects.iter().position(|e| e.target == id && e.status.toggled_slot() == Some(slot))
        {
            if !self.a2_switch_off_dropped(db, id, slot, w) {
                self.specials.a2.effects.remove(index);
            }
            return Some(true);
        }
        if let Some(index) = self
            .specials
            .a2
            .channels
            .iter()
            .position(|c| c.source == id && c.slot == slot)
        {
            if target == Target::None {
                if !self.a2_switch_off_dropped(db, id, slot, w) {
                    self.specials.a2.channels.remove(index);
                }
                return Some(true);
            }
            return Some(false);
        }
        let dip = self.diplomacy();
        let cooldown = self
            .specials
            .a2
            .cooling
            .binary_search_by_key(&(id, slot), |r| (r.0, r.1));
        if asks.research && !self.a2_researched(db, &caster, w, dip) || !self.a2_weapon_ready(db, &caster, def, w, cooldown, dip) {
            return Some(false);
        }
        let at = match (rule.target, target) {
            (A2Target::Immediate, Target::None) => caster.pos,
            (A2Target::Entity, Target::Entity(target)) => {
                let Some(t) = self
                    .units
                    .get(target)
                    .filter(|t| target_ok(db, w, rule, &caster, t, dip, None, self.mine_cast.then(|| self.perceived_owner(t.id)).flatten())
                        && (rule.effect.is_ram() || nodes::reaches(db, &caster, def, mount, w, t.pos, || special_in_reach(db, &caster, t, w.range)))
                        && !self.assimilation_refused(rule, t.id))
                else {
                    return Some(false);
                };
                t.pos
            }
            (A2Target::Point, Target::Point(at))
                if nodes::reaches(db, &caster, def, mount, w, at, || a1::in_range(caster.pos, at, w.range))
                    && (super::authored_a1_gate_exit(db, player, w) || self.bounds.is_none_or(|(min, max)| {
                        at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z
                    })) =>
            {
                at
            }
            _ => return Some(false),
        };
        let shots = self.weapons.ammunition.affordable(&caster, def, w.ammunition_cost);
        if shots == 0 || db.rules().custom_fire_arcs()
            && w.custom_arc.is_some_and(|arc| !arc.allows(caster.heading, caster.pos, at))
        {
            return Some(false);
        }
        if matches!(rule.effect, A2Effect::SelfDestruct(_))
            && !matches!(caster.kind, EntityKind::Craft | EntityKind::Station)
        {
            return Some(false);
        }
        let start = match nodes::start(db, &caster, def, mount, w, target, at) {
            // A ram needs no node to fly into its target.
            nodes::Start::Refused if rule.effect.is_ram() => nodes::Start::From(Muzzle::Centre),
            nodes::Start::Refused => return Some(false),
            nodes::Start::Nothing => {
                self.charge_a2_special(db, &caster, def, w, slot, cooldown);
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
                return Some(true);
            }
            from => from,
        };
        // Told after each `Fired` a node fired.
        let node_of = |target: Target, node: Option<u16>| match target {
            Target::Entity(t) => node.map(|_| SimEvent::ShotNodes { shooter: id, weapon: w.key, hardpoint: mount as u8, target: t, firing: node, aim: None }),
            _ => SimEvent::node_of_a_shot_at_a_point(id, w.key, mount as u8, node),
        };
        if let A2Effect::TranswarpDrive { initial } = rule.effect {
            // A launcher with `targetLocation` clear fires the drive at an object ([`DriveAtAnObject`]);
            // shipped data sets it on every launcher.
            let (at, aim) = match (target, DriveAtAnObject::of(db.profile())) {
                (Target::Point(_), _) => (at, EntityId::NONE),
                (Target::Entity(object), DriveAtAnObject::FollowsIt) => (at, object),
                (Target::Entity(_), DriveAtAnObject::JumpsToTheOrigin) => {
                    (crate::boundary::keep_on_map(Vec3::ZERO, self.bounds, Fixed::ZERO), EntityId::NONE)
                }
                (Target::Entity(_), DriveAtAnObject::Refused) | (Target::None, _) => return Some(false),
            };
            if caster.kind != EntityKind::Craft
                || self.specials.a2.shots.iter().any(|s| s.source == id && s.target == id && s.weapon == w.key)
            {
                return Some(false);
            }
            self.charge_a2_special(db, &caster, def, w, slot, cooldown);
            // The drive is placed `initialDistance` ahead of the caster's nose and the caster is ordered there until
            // the jump stops it (Armada II family, read from the executables, static). With none that is a move to its
            // own place, which STA64 gives as a stop; Armada I and Native read none (content). "Ahead" is along the
            // caster's 3-D front, so a pitched craft is sent up or down its nose (executable, static).
            // A move the caster cannot take (engines out, an order it refuses) leaves the stop.
            let moved = initial != Fixed::ZERO && {
                let nose = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: initial };
                let ahead = crate::combat::fire_node::on_unit(&caster, nose);
                self.apply_command(&crate::command::Command {
                    player: caster.owner,
                    seq: 0,
                    kind: crate::command::CommandKind::Order(crate::command::Order::move_to(vec![id], ahead, false)),
                })
            };
            if !moved {
                self.give_stop(caster.owner, id);
            }
            self.specials.a2.shots.push(Shot {
                source: id, owner: caster.owner, target: id, weapon: w.key, at,
                expires: self.clock.saturating_add(rule.flight.max(1)), aim,
            });
            self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            return Some(true);
        }
        // A black hole opens at its shooter, which blows up with it, and moves to its target only when it has one. An
        // ordnance that missed is made without a target (read from the executable, static), so it stays at the shooter.
        // It does not fly, so its shot is still told as one at the target.
        let missed_hole = matches!(rule.effect, A2Effect::Stock(StockSpecial::Singularity { .. }))
            // Refused below: a kept order would draw a number on every try.
            && !caster.flags.contains(UnitFlags::IMMORTAL)
            && self.special_misses(db, &caster, w, target);
        let inside = self.wormhole_transit.stuffed.len();
        if matches!(rule.effect, A2Effect::Stock(_))
            && let Some(accepted) = self.cast_stock(db, &caster, w, rule, slot,
                nodes::Line { from: start.at(&caster), to: if missed_hole { Target::None } else { target } })
        {
            if accepted {
                if self.units.contains(id) {
                    self.charge_a2_special(db, &caster, def, w, slot, cooldown);
                }
                // A quantum singularity launches its ordnance at the gate it has just opened round its ship (read from
                // the executable, static).
                let target = self.wormhole_transit.stuffed.get(inside).map_or(target, |row| Target::Entity(row.gate));
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
                self.events.extend(node_of(target, start.node()));
            }
            return Some(accepted);
        }
        if let A2Effect::FleetOps(ability) = rule.effect {
            if matches!(ability.kind, sta_content::def::FleetSpecialKind::CloakControl(_))
                && !def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|w| w.fleet_cloak.is_some()))
            {
                return Some(false);
            }
            if let Err(shortage) = self.pay_fleet_special(db, caster.owner, ability) {
                if asks.says_lack {
                    self.events.push(SimEvent::StartRefused { by: id, shortage });
                }
                return Some(false);
            }
            if !rule.effect.is_ram() {
                self.charge_a2_special(db, &caster, def, w, slot, cooldown);
            }
            self.cast_fleet_special(db, &caster, w, rule, ability.kind, target);
            if !rule.effect.is_ram() {
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            }
            return Some(true);
        }
        if rule.effect.sustained_beam() && !matches!(target, Target::Entity(t) if t != id) {
            return Some(false);
        }
        if matches!(rule.effect, A2Effect::TractorBeam(_))
            && let Target::Entity(target) = target
            && (!self.tractor_target_disabled(db, w, &caster, target)
                || self.specials.a2.channels.iter().any(|c| c.target == target
                    && db.weapon(c.weapon).and_then(|w| w.a2_special).is_some_and(|s| matches!(s.effect, A2Effect::TractorBeam(_)))))
        {
            return Some(false);
        }
        // The fusion pays for each of its ships.
        if matches!(rule.effect, A2Effect::Fuse { .. }) {
            return Some(target == Target::None && self.fuse_with_nearest(db, id, w));
        }
        if let Some(accepted) = self.activate_federation(db, &caster, w, rule, slot, target) {
            if accepted {
                if self.units.contains(id) {
                    self.charge_a2_special(db, &caster, def, w, slot, cooldown);
                }
                self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
            }
            return Some(accepted);
        }
        let dip = self.diplomacy();
        let area_rule = w.a1_area_cannon.filter(|_| crate::combat::a1_area_cannon::area_cannons_search_the_grid(db.profile()));
        let mut targets = match (target, toggle.is_some(), area_rule) {
            (_, true, _) => Vec::new(),
            (_, _, Some(area)) => {
                let grid = crate::combat::a1_area_cannon::A1AreaGrid::new(&self.units, db, self.bounds, dip, &self.perception);
                let arc = w.custom_arc.filter(|_| db.rules().custom_fire_arcs());
                grid.targets(&caster, area, w.range, self.specials.holographic_team(id, self.clock), shots,
                    |t| db.unit(t.def).is_some_and(|def| valid_def(w, def))
                        && arc.is_none_or(|arc| arc.allows(caster.heading, caster.pos, t.pos)))
                    .into_iter().map(|t| t.id).collect()
            }
            (Target::Entity(t), _, _) if !area_search(db, w, rule) => vec![t],
            (Target::None, _, None) if rule.effect == A2Effect::Remodulate && rule.target == A2Target::Immediate
                && weapon_rules::a_targetless_remodulation_takes_its_carrier(db.profile()) => vec![id],
            _ if area_search(db, w, rule) => self.area_launcher_targets(db, w, rule, &caster),
            _ => {
                let mut targets: Vec<_> = self
                    .units
                    .iter()
                    .filter(|t| t.id != id && target_in_reach(db, w, rule, &caster, t, dip, w.range))
                    .map(|t| (flat(at, t.pos).1, t.id))
                    .collect();
                targets.sort_unstable();
                targets
                    .into_iter()
                    .take(rule.max_targets as usize)
                    .map(|(_, id)| id)
                    .collect()
            }
        };
        // The Armada I area launcher fires and charges before scanning the grid.
        let fires_without_targets = area_rule.is_some() || rule.effect == A2Effect::ContainmentBreach;
        // One of the Armada II family pays and reloads, and nothing leaves it.
        let pays_without_targets = area_search(db, w, rule) && super::rules::area_launcher_searches_itself(db.profile());
        if targets.is_empty() && toggle.is_none() && !fires_without_targets && !pays_without_targets {
            return Some(false);
        }

        // An area launcher's nodes are asked for each target it has found, and one that none reaches is passed over;
        // every other shot leaves from the node chosen above.
        let mut firing = vec![start.node(); targets.len()];
        let asks_each = rules::LaunchNode::of(w) == rules::LaunchNode::PerTarget && fire_node::nodes_ask_the_reach(db, def);
        if asks_each {
            (targets, firing) = targets.into_iter().filter_map(|t| {
                let at = self.units.get(t)?.pos;
                let muzzle = fire_node::choose_for_point(db, def, mount, &caster, at, w.range)?;
                Some((t, muzzle.index()))
            }).unzip();
        }
        if w.kind == sta_content::WeaponKind::Projectile {
            targets.truncate(shots);
        }
        // A miss costs the energy and the reload as a hit does, and is seen and heard to fire: the ordnance flies past.
        let missed = !area_search(db, w, rule) && self.special_misses(db, &caster, w, target);
        let past = match target {
            Target::Entity(target) if missed => self.past(&caster, w, target),
            _ => None,
        };
        self.charge_a2_special(db, &caster, def, w, slot, cooldown);
        if let A2Effect::PlasmaOverload { mount, delay } = rule.effect {
            self.delay_plasma_mount(db, &caster, def, mount as usize, delay);
        }
        if let Some(status) = toggle {
            self.specials.a2.record_effect(Effect {
                target: id,
                source: id,
                weapon: w.key,
                status,
                until: if matches!(status, Status::Regenerate(_)) {
                    Tick::MAX
                } else {
                    self.clock.saturating_add(rule.duration.max(1))
                },
            });
            self.events.push(SimEvent::Fired {
                shooter: id,
                weapon: w.key,
                hardpoint: mount as u8,
                target: Target::None,
            });
        }
        if (fires_without_targets || asks_each) && targets.is_empty() {
            let target = if area_search(db, w, rule) { Target::None } else { target };
            self.events.push(SimEvent::Fired { shooter: id, weapon: w.key, hardpoint: mount as u8, target });
        }
        for (i, target) in targets.into_iter().enumerate() {
            if i > 0 && w.kind == sta_content::WeaponKind::Projectile {
                self.weapons.ammunition.spend(&caster, def, w.ammunition_cost);
            }
            self.events.push(SimEvent::Fired {
                shooter: id,
                weapon: w.key,
                hardpoint: mount as u8,
                target: past.map_or(Target::Entity(target), Target::Point),
            });
            self.events.extend(node_of(past.map_or(Target::Entity(target), Target::Point), firing[i]));
            if missed {
                continue;
            }
            let expires = self.clock.saturating_add(shot_life(db.profile(), rule));
            if rule.effect.sustained_beam() {
                let delay = match rule.effect {
                    A2Effect::HoldingBeam { delay, .. } => delay,
                    A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::TechAssimilation { time }, .. }) => time,
                    _ => 0,
                };
                // A tow has no time limit: the beam counts its ordnance's life down but never tests it
                // (every game; read from the executables, static). What ends it is in
                // [`Sim::step_a2_channel`]: a lost end, a target no longer disabled or the break
                // distance, and here the weapon switched off.
                let until = if matches!(rule.effect, A2Effect::TractorBeam(_)) {
                    Tick::MAX
                } else {
                    expires
                };
                self.specials.a2.channels.push(channel::Channel {
                    source: id,
                    owner: caster.owner,
                    target,
                    weapon: w.key,
                    slot,
                    holding: matches!(rule.effect, A2Effect::HoldingBeam { .. }),
                    until,
                    next_pulse: self.clock.saturating_add(delay),
                    mine: self.mine_cast,
                });
            } else if expires > self.clock {
                self.specials.a2.shots.push(Shot {
                    source: id,
                    owner: caster.owner,
                    target,
                    weapon: w.key,
                    at: caster.pos,
                    expires,
                    aim: EntityId::NONE,
                });
            }
            // A shot with no tick of life ([`shot_life`]) is fired and spent at once: it is never held, so a cast made
            // after this tick's special-shot update leaves nothing behind for the next tick.
        }
        Some(true)
    }

    /// Whether this cast at an object misses it ([`crate::combat::hit_roll::special_rolls`]). A cast at a point or without a
    /// target asks no roll.
    pub(in crate::specials) fn special_misses(&mut self, db: &ContentDb, caster: &Entity, w: &WeaponDef, target: Target) -> bool {
        use crate::combat::hit_roll;
        use sta_content::stock_special::Aura;
        let Target::Entity(target) = target else { return false };
        let Some(target) = self.units.get(target).filter(|_| hit_roll::special_rolls(db, w)) else { return false };
        let teams = Diplomacy::new(&self.players, &self.relations);
        let enhancer = self.specials.auras(db, &self.units, self.clock, caster, teams)
            .find_map(|aura| match aura { Aura::Weapons { range, .. } => Some(range), _ => None }).unwrap_or(Fixed::ONE);
        hit_roll::shot_misses(db, &self.specials, &self.units, teams, &self.subsystems, self.clock, caster, w, target, enhancer, &mut self.rng)
    }

    /// Where a shot that misses `target` flies: past its middle at its class radius, in any direction across the line of fire
    /// (read from the executable, static), as far as the weapon reaches.
    pub(in crate::specials) fn past(&mut self, caster: &Entity, w: &WeaponDef, target: EntityId) -> Option<Vec3> {
        let target = self.units.get(target)?;
        let radius = self.class_radius(target.def);
        let middle = self.content.as_deref().map_or(target.pos, |db| crate::avoid::object_centre(db, target));
        let line = |to: Vec3| {
            let (x, y, z) = (to.x - caster.pos.x, to.y - caster.pos.y, to.z - caster.pos.z);
            let length = (x * x + y * y + z * z).sqrt();
            (length > Fixed::ZERO).then(|| ((x / length, y / length, z / length), length))
        };
        let ((x, y, z), _) = line(middle)?;
        // A random vector of the unit ball, crossed with the line of fire.
        let (across, length) = loop {
            let bits = self.rng.next_u64();
            let part = |shift: u32| Fixed::from_bits(((bits >> shift) & 0x1f_ffff) as i64 - 0x10_0000) * Fixed::from_int(1 << 12);
            let (a, b, c) = (part(0), part(21), part(42));
            if a * a + b * b + c * c > Fixed::ONE {
                continue;
            }
            let cross = (y * c - z * b, z * a - x * c, x * b - y * a);
            let length = (cross.0 * cross.0 + cross.1 * cross.1 + cross.2 * cross.2).sqrt();
            if length > Fixed::from_f64(0.01) {
                break (cross, length);
            }
        };
        let side = radius / length;
        let aim = Vec3 { x: middle.x + across.0 * side, y: middle.y + across.1 * side, z: middle.z + across.2 * side };
        let ((x, y, z), distance) = line(aim)?;
        let reach = distance.max(w.range).min(Fixed::from_int(1_000_000));
        Some(Vec3 { x: caster.pos.x + x * reach, y: caster.pos.y + y * reach, z: caster.pos.z + z * reach })
    }

    fn delay_plasma_mount(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, mount: usize, delay: Tick) {
        let slot = specials_indexed(db, def)
            .position(|(index, kind, _)| index == mount && matches!(kind, SpecialKind::A2(_)))
            .and_then(|slot| u8::try_from(slot).ok());
        if let Some(slot) = slot {
            let cooling = &mut self.specials.a2.cooling;
            match cooling.binary_search_by_key(&(caster.id, slot), |r| (r.0, r.1)) {
                Ok(index) => cooling[index].2 = cooling[index].2.max(self.clock).saturating_add(delay),
                Err(index) => cooling.insert(index, (caster.id, slot, self.clock.saturating_add(delay))),
            }
        } else {
            self.weapons.init_mounts(self.clock, db, caster.id, def, &mut self.rng);
            self.weapons.delay_mount(self.clock, caster.id, def.hardpoints.len(), mount, delay);
        }
    }

    /// Give `id` a stop order of `player`, or a script's, as an effect of a special.
    pub(in crate::specials) fn give_stop(&mut self, player: PlayerId, id: EntityId) {
        self.apply_command(&crate::command::Command {
            player,
            seq: 0,
            kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![id] }),
        });
    }

    pub(crate) fn scavenger_tractor(&self, db: &ContentDb, id: EntityId) -> Option<(u8, Fixed, Option<EntityId>)> {
        let def = db.unit(self.units.get(id)?.def)?;
        specials_indexed(db, def).enumerate().find_map(|(slot, (_, _, weapon))| {
            let slot = u8::try_from(slot).ok()?;
            if !matches!(weapon.a2_special?.effect, A2Effect::TractorBeam(_)) {
                return None;
            }
            let target = self.specials.a2.channels.iter().find(|c| c.source == id && c.slot == slot).map(|c| c.target);
            Some((slot, weapon.range, target))
        })
    }

    pub(crate) fn active_tractor_for(&self, db: &ContentDb, target: EntityId) -> Option<(EntityId, u8)> {
        self.specials.a2.channels.iter().find(|channel| {
            channel.target == target && db.weapon(channel.weapon).and_then(|w| w.a2_special)
                .is_some_and(|rule| matches!(rule.effect, A2Effect::TractorBeam(_)))
        }).map(|channel| (channel.source, channel.slot))
    }

    /// Whether `source` tows something with a tractor beam.
    pub(crate) fn tows(&self, db: &ContentDb, source: EntityId) -> bool {
        self.specials.a2.channels.iter().any(|channel| {
            channel.source == source && db.weapon(channel.weapon).and_then(|w| w.a2_special)
                .is_some_and(|rule| matches!(rule.effect, A2Effect::TractorBeam(_)))
        })
    }

    pub(crate) fn release_tractor(&mut self, source: EntityId, slot: u8) {
        self.specials.a2.channels.retain(|channel| channel.source != source || channel.slot != slot);
    }

    pub(in crate::specials) fn charge_a2_special(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, w: &WeaponDef, slot: u8, cooldown: Result<usize, usize>) {
        let id = caster.id;
        self.weapons.ammunition.spend(caster, def, w.ammunition_cost);
        self.specials.ensure_pool(id, def);
        if !matches!(w.a2_special.expect("A2 special").effect,
            A2Effect::Regeneration(_) | A2Effect::Stock(StockSpecial::SpeedBoost { .. } | StockSpecial::Aura { .. }))
            && !matches!(w.a2_special.expect("A2 special").effect, A2Effect::Stock(StockSpecial::Beam { drain, .. }) if drain > Fixed::ZERO)
            && let Some(energy) = self.specials.energy_mut(id)
        {
            *energy = *energy - w.energy_cost;
        }
        if w.refire > 0 {
            let delay = self.a2_special_reload(db, caster, w);
            let row = (id, slot, self.clock.saturating_add(delay));
            match cooldown {
                Ok(i) => self.specials.a2.cooling[i] = row,
                Err(i) => self.specials.a2.cooling.insert(i, row),
            }
        }
        self.hold_regular_weapons(db, caster, def, w);
    }

    /// Ticks of the cooldown a special's cast (or a toggled weapon's switch-on) starts. Where it is the shot
    /// timer of every weapon ([`weapon_rules::a_special_reloads_as_a_shot`]): `shotDelay` x the team's reload
    /// modifier x (1 + a 0 to 5 % jitter) x the crew factor. Else `shotDelay`.
    /// `ignoreShotDelayEffects` (Evolution and Roots) drops the jitter and the team modifier and
    /// keeps the crew factor (read from the hooks, static).
    fn a2_special_reload(&mut self, db: &ContentDb, caster: &Entity, w: &WeaponDef) -> u64 {
        let features = db.weapon_features(w);
        if !weapon_rules::a_special_reloads_as_a_shot(db.profile()) || !features.weapon_shot_timing {
            return w.refire;
        }
        let upgrade = if w.ignore_shot_delay_effects {
            Fixed::ONE
        } else {
            use crate::ship_upgrades::{Effect, ShipUpgrades};
            ShipUpgrades::collect(db, &self.units).multiplier(caster.owner, Effect::WeaponReload)
        };
        let crew = if features.crew_weapon_delay && w.base.crew_affects_weapon_delay != Some(false) {
            self.specials.crew_delay_of(caster.id)
        } else {
            Fixed::ONE
        };
        shot_reload(true, w, upgrade * crew, &mut self.rng)
    }

    /// `regularWeaponDelay`: when a special fires, the reload of every weapon of the craft that is not
    /// itself `special` grows by the special's value, whether a player or the computer fired it (Armada
    /// II family, read from the executable, static; Armada I the same, measured on the original).
    /// Point defence is among them where it has a reload to grow ([`weapon_rules::a_special_delays_point_defence`]).
    pub(in crate::specials) fn hold_regular_weapons(&mut self, db: &ContentDb, caster: &Entity, def: &UnitDef, w: &WeaponDef) {
        let hold = w.base.regular_weapon_delay.map_or(0, crate::combat::boarding::ticks);
        if hold == 0 {
            return;
        }
        if weapon_rules::a_special_delays_point_defence(db.profile()) {
            for (index, hp) in def.hardpoints.iter().enumerate() {
                if db.weapon(hp.weapon.key).is_some_and(|weapon| weapon.base.special != Some(true)
                    && weapon.kind == sta_content::WeaponKind::PointDefence && weapon.cannon_cycle.is_none())
                {
                    self.weapons.delay_point_defence(caster.id, def.hardpoints.len(), index, hold);
                }
            }
        }
        let regular: Vec<usize> = def.hardpoints.iter().enumerate()
            .filter(|(_, hp)| db.weapon(hp.weapon.key).is_some_and(|weapon| {
                weapon.base.special != Some(true) && weapon.kind != sta_content::WeaponKind::PointDefence
            }))
            .map(|(index, _)| index)
            .collect();
        if regular.is_empty() {
            return;
        }
        self.weapons.init_mounts(self.clock, db, caster.id, def, &mut self.rng);
        for index in regular {
            self.weapons.delay_mount(self.clock, caster.id, def.hardpoints.len(), index, hold);
        }
    }
}
