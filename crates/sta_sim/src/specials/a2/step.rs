//! One tick of the specials: shots and artillery rounds in flight, their impact, and the effects that run.

use super::*;

/// A transwarp drive launched at an object (its launcher's `targetLocation` clear): under the Fleet Operations hooks
/// the caster jumps to that object's place at the jump, re-read then; with the object gone it stops where it is (the
/// hooks fall back to the weapon's target, else the caster's own place; read from the hooks, static). Native follows
/// the hooks (ours).
pub(super) fn drive_follows_object(profile: Profile) -> bool {
    profile.has_fo_hook() || profile == Profile::Native
}

/// Stock Armada II's drive reads only its target point, which an object launch leaves at the zero vector: the caster
/// jumps to the world origin, forced onto the map (read from the executable, static; an engine defect kept
/// bug-compatible). Armada I is not measured and keeps refusing the object launch.
pub(super) fn drive_jumps_to_origin(profile: Profile) -> bool {
    profile == Profile::Sta2Classic
}

/// How many ticks a special's shot lives from its launch: its `flight`, at least one tick. In the Armada II family a
/// micro drain whose `lifeSpan` gives no tick expires at its first update, before it moves or hits (read from the
/// executable, static; the Fleet Operations engines and hooks leave it alone).
pub(super) fn shot_life(profile: Profile, rule: A2SpecialDef) -> Tick {
    if profile.is_armada2() && matches!(rule.effect, A2Effect::MicroDrain { .. }) && rule.flight == 0 {
        return 0;
    }
    rule.flight.max(1)
}

/// Whether a shot of `rule` flies as the Armada II family's micro drain: it turns to its target led by the target's
/// velocity every tick and flies on along its front once the target is lost (read from the executable, static; Roots'
/// engine and the Fleet Operations engines leave the routines alone). Armada I and Native keep the plain chase.
fn micro_drain_seeks(profile: Profile, rule: A2SpecialDef) -> bool {
    profile.is_armada2() && rule.projectile && matches!(rule.effect, A2Effect::MicroDrain { .. })
}

impl Specials {
    /// The view's rows of the followed artillery rounds, whose target is [`EntityId::NONE`].
    pub(crate) fn artillery_rows(&self, db: &ContentDb, now: Tick) -> Vec<crate::view::ShotRow> {
        self.a2.artillery(db, now).map(|round| crate::view::ShotRow {
            id: round.id, shooter: round.source, weapon: round.weapon, target: EntityId::NONE, pos: round.pos,
            heading: (round.dir.x, round.dir.z), heading_y: round.dir.y,
        }).collect()
    }

    /// An artillery round of `caster` starts at `from` and flies to the point `at`.
    pub(crate) fn launch_stock_artillery(&mut self, tick: Tick, caster: &Entity, from: Vec3, weapon: &WeaponDef, at: Vec3, id: Option<u32>) {
        let Some(round) = &weapon.ground_ordnance else { return };
        let step = weapon.shot_speed / Fixed::from_int(TICK_HZ as i32);
        if step <= Fixed::ZERO {
            return;
        }
        let (x, y, z) = (at.x - from.x, at.y - from.y, at.z - from.z);
        let distance = (x * x + y * y + z * z).sqrt().to_bits() as u64;
        let flight = distance / step.to_bits() as u64 + 1;
        if round.life == 0 || flight <= round.life {
            self.a2.shots.push(Shot { source: caster.id, owner: caster.owner, target: EntityId::NONE, weapon: weapon.key, at, expires: tick.saturating_add(flight), aim: EntityId::NONE });
            self.a2.rounds.extend(id.map(|id| Round { id, from, launched: tick }));
        }
    }
}

impl Sim {
    /// The view's flown shots, ascending by number: the torpedoes and the followed artillery rounds.
    pub(crate) fn shot_rows(&self) -> Vec<crate::view::ShotRow> {
        let mut rows = self.weapons.shot_rows();
        if let Some(db) = self.content.as_deref().filter(|_| !self.specials.a2.rounds.is_empty()) {
            rows.extend(self.specials.artillery_rows(db, self.clock));
            rows.sort_unstable_by_key(|row| row.id);
        }
        rows
    }

    /// One tick of the special effects and shots. `hidden`: the units inside a hiding nebula this tick (ascending).
    pub(crate) fn step_a2_specials(&mut self, db: &ContentDb, hidden: &[EntityId]) -> Vec<PlayerId> {
        let mut lost = Vec::new();
        if self.specials.a2.is_empty() {
            return lost;
        }
        self.specials.a2.cooling.retain(|r| r.2 > self.clock);
        let now = self.clock;
        // The effects on a paused craft are part of its own update, the time a weapon was given for among them: they
        // neither run out nor do anything, only the pause's own timer runs (read from the executables and the hooks,
        // static). The wait of a granted weapon is put off with the other weapons' ([`Sim::hold_weapon_waits`]).
        let paused = self.specials.skipped_updates(db.profile(), now);
        let held = |e: &Effect| paused.binary_search(&e.target).is_ok()
            && !e.committed_destruct() && e.status != Status::Fleet(fleet_ops4::Status::ExtraCooldown);
        for effect in self.specials.a2.effects.iter_mut().filter(|e| held(e)) {
            effect.until = effect.until.saturating_add(1);
        }
        self.end_given_weapons(db, |e| e.until <= now);
        self.step_federation(db);
        let effects = self.specials.a2.effects.clone();
        self.specials.a2.effects.retain(|e| e.until > self.clock);
        for effect in effects.into_iter().filter(|e| !held(e)) {
            if effect.until <= self.clock {
                if matches!(effect.status, Status::Destruct(_)) {
                    lost.extend(self.a2_self_destruct(db, effect));
                }
                if let Status::Stock(status) = effect.status {
                    self.expire_stock(effect, status);
                }
                if effect.status == Status::Fleet(fleet_ops4::Status::Repair) {
                    self.fleet_repair_effects(effect.target);
                }
                if effect.status == Status::Remodulate {
                    self.end_remodulation(effect.target);
                }
                if let Status::Boarding { size, team } = effect.status {
                    self.commando_boards(db, effect.target, effect.source, size, team);
                }
                if let Status::Fleet(fleet_ops4::Status::Boarding { team, size }) = effect.status {
                    self.fleet_party_boards(db, effect, team, size);
                }
                continue;
            }
            match effect.status {
                Status::Drain => lost.extend(self.a2_drain(db, effect)),
                Status::Fleet(status) => lost.extend(self.step_fleet_effect(db, effect, status)),
                Status::Regenerate(_) if !self.a2_regenerate(db, effect) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                Status::Stock(status) if !self.step_stock(db, effect, status) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                // The shared view ends early once the station is no longer the capturer's (S).
                Status::GiveView { team, .. } if self.units.get(effect.target).is_none_or(|u| u.owner != team) => {
                    self.specials.a2.effects.retain(|e| *e != effect);
                }
                _ => {}
            }
        }
        self.step_a2_blasts(db);
        for mut channel in std::mem::take(&mut self.specials.a2.channels) {
            if self.step_a2_channel(db, &mut channel) {
                self.specials.a2.channels.push(channel);
            }
        }
        let mut rounds = std::mem::take(&mut self.specials.a2.rounds).into_iter();
        for mut shot in std::mem::take(&mut self.specials.a2.shots) {
            let Some(w) = db.weapon(shot.weapon) else {
                continue;
            };
            if let Some(ground) = &w.ground_ordnance {
                let round = rounds.next();
                if self.clock < shot.expires {
                    self.specials.a2.shots.push(shot);
                    self.specials.a2.rounds.extend(round);
                } else {
                    self.events.push(SimEvent::GroundImpact { weapon: w.key, at: shot.at });
                    if let Some(blast) = &ground.blast {
                        let radius = ground.radius * blast.radius_factor;
                        if radius > Fixed::ZERO {
                            self.specials.a2.blasts.push(Blast {
                                source: shot.source, def: ContentKey::NONE, weapon: w.key,
                                at: shot.at, radius, reached: Fixed::ZERO,
                            });
                        }
                    }
                }
                continue;
            }
            let Some(rule) = w.a2_special else { continue };
            if let A2Effect::Stock(effect) = rule.effect
                && shot.target == EntityId(0)
                && self.step_stock_point(db, w, rule, shot, effect)
            {
                continue;
            }
            if matches!(rule.effect, A2Effect::TranswarpDrive { .. }) {
                if self.clock < shot.expires {
                    self.specials.a2.shots.push(shot);
                } else if self.units.get(shot.source)
                    .is_some_and(|u| u.owner == shot.owner && u.hull[0] > Fixed::ZERO)
                {
                    // A drive at an object jumps to where the object is now; with it gone the caster stays.
                    let to = if shot.aim == EntityId::NONE {
                        Some(shot.at)
                    } else {
                        self.units.get(shot.aim).filter(|t| t.hull[0] > Fixed::ZERO).map(|t| t.pos)
                    };
                    // The native drive sets a movement command at launch and
                    // stops on arrival. Use Stop for charge-up in STA64.
                    if to.is_none_or(|to| self.edit_position(shot.source, to)) {
                        self.give_stop(shot.owner, shot.source);
                    }
                }
                continue;
            }
            if shot.expires <= self.clock {
                continue;
            }
            if let A2Effect::Stock(StockSpecial::GravityMine { radius, .. }) = rule.effect
                && shot.target == EntityId(0)
            {
                shot.target = self.mine_target(db, w, shot, radius).unwrap_or(EntityId(0));
                if shot.target == EntityId(0) {
                    self.specials.a2.shots.push(shot);
                    continue;
                }
            }
            if micro_drain_seeks(db.profile(), rule) {
                self.step_micro_drain(db, w, rule, shot, hidden);
                continue;
            }
            let Some(t) = self
                .units
                .get(shot.target)
                .filter(|u| u.hull[0] > Fixed::ZERO)
            else {
                continue;
            };
            if rule.projectile {
                let (dir, distance) = flat(shot.at, t.pos);
                let speed = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
                if speed > Fixed::ZERO && distance > speed {
                    shot.at.x = shot.at.x + dir.0 * speed;
                    shot.at.z = shot.at.z + dir.1 * speed;
                    self.specials.a2.shots.push(shot);
                    continue;
                }
            }
            let relation = Diplomacy::new(&self.players, &self.relations).view(shot.owner, t.owner);
            // The area launcher checked its directional stance when it created this shot.
            let area_shot = db.profile() == Profile::Sta1Classic && w.a1_area_cannon.is_some();
            // The others ask for the side again, not for the damage or the cloak that chose the target.
            let condition = area_search(db, w, rule).then(|| wanted_side(db.profile(), w, rule.hit_condition, relation));
            // A mine chose its target with the target's own view of the layer and asks nothing more on the way, nor
            // whether it is in stasis (read from the executable, static).
            let mine = matches!(rule.effect, A2Effect::Stock(StockSpecial::GravityMine { .. }))
                && super::rules::mine_picks_enemies(db.profile());
            if mine || (area_shot || db.unit(t.def).is_some_and(|def| allowed(w, rule, def, relation, condition)))
                && !self.specials.stasis(t.id, self.clock)
            {
                self.a2_impact(db, w, rule, shot);
            }
        }
        lost
    }

    /// One tick of an Armada II family micro drain in flight ([`micro_drain_seeks`]). Its target is held while it is
    /// present and neither phase cloaked nor hidden in a hiding nebula from a live shooter outside one; a target lost
    /// is lost for good, and the shot then hits nothing (it flies on only in the drawing). While held, the hit comes
    /// when the shot is within one step of the target, or its step crosses the raised shield of a target whose
    /// ordnance does not ignore shields; otherwise it turns to the target led by its velocity and moves one step (read
    /// from the executable, static). A dying target is still followed and reached, and takes no drain.
    fn step_micro_drain(&mut self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, mut shot: Shot, hidden: &[EntityId]) {
        use crate::combat::ordnance_motion::{shield_entry, shield_hit_shape, travel};
        let inside = |id: EntityId| hidden.binary_search(&id).is_ok();
        let hidden = inside(shot.target) && !inside(shot.source)
            && self.units.get(shot.source).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
        let Some(t) = crate::combat::flight::valid(&self.units, &self.specials, db, shot.target).filter(|_| !hidden) else {
            return;
        };
        let step = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
        // The sim flies the shot at its caster's height: it aims and moves in the plane.
        let goal = Vec3 { y: shot.at.y, ..t.pos };
        let shift = travel(crate::combat::flight::lead_to(shot.at, goal, t, w.shot_speed), step);
        let shielded = t.shields.now[0] > Fixed::ZERO && w.base.ignore_shield != Some(true);
        let crosses_shield = shielded
            && shield_hit_shape(db, t.def).and_then(|shape| shield_entry(shot.at, shift, t, shape)).is_some();
        if crosses_shield || flat(shot.at, t.pos).1 < step {
            // The hit drains whatever craft it reaches: no relation, target or stasis test (read from the executable,
            // static). A dying craft takes no drain; the hit still ends the shot (its drawing ends on it).
            if t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING) {
                self.a2_impact(db, w, rule, shot);
            } else {
                self.events.push(SimEvent::Hit {
                    target: t.id,
                    by: shot.source,
                    weapon: w.key,
                    facing: shield_facing(t, shot.at),
                    shield: Fixed::ZERO,
                    hull: Fixed::ZERO,
                    at: t.pos,
                });
            }
            return;
        }
        shot.at.x = shot.at.x + shift.x;
        shot.at.z = shot.at.z + shift.z;
        self.specials.a2.shots.push(shot);
    }

    /// A commando team boards its target now: a boarding party of the team's race.
    fn commando_boards(&mut self, db: &ContentDb, target: EntityId, source: EntityId, size: Fixed, team: PlayerId) {
        let party = crate::combat::boarding::Party {
            arrive: self.clock,
            seq: 0,
            target,
            size,
            strength: crate::combat::boarding::race_strength(db, "klingon"),
            race: "klingon".into(),
            team,
            source,
        };
        self.resolve_party(db, party);
    }

    fn a2_impact(&mut self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, shot: Shot) {
        let id = shot.target;
        if matches!(rule.effect, A2Effect::Stock(StockSpecial::Repulsion { cone_cos: None, .. }))
            && !crate::specials::rules::repulsion_field_damages_stations(db.profile())
            && self.units.get(id).is_some_and(|u| u.kind == EntityKind::Station)
        {
            return;
        }
        let status = match rule.effect {
            A2Effect::FleetOps(ability) => {
                self.impact_fleet_special(db, w, shot, ability.kind);
                return;
            }
            A2Effect::Myotron => Some(Status::Disable(Subsystem::Weapons)),
            A2Effect::DeathChant { .. } => Some(Status::Chant),
            // The plasma cannon's hit is the plain ordnance hit: damage and no
            // timed status on the target; its one timed effect is on the
            // caster at launch. Read from the executable, static.
            A2Effect::Plasma | A2Effect::PlasmaOverload { .. } | A2Effect::Damage => None,
            A2Effect::Stock(stock) => self.impact_stock(db, w, rule, shot, stock).map(Status::Stock),
            A2Effect::Commando(size) => {
                // The team boards `timeDelay` after the hit (the weapon's duration), in Armada I and
                // II alike (read from the executable, static); with no delay it boards at once.
                if size > Fixed::ZERO {
                    if rule.duration == 0 {
                        self.commando_boards(db, id, shot.source, size, shot.owner);
                    } else {
                        // Pushed, not merged: two teams from one weapon board separately.
                        self.specials.a2.effects.push(Effect {
                            target: id,
                            source: shot.source,
                            weapon: w.key,
                            status: Status::Boarding { size, team: shot.owner },
                            until: self.clock.saturating_add(rule.duration),
                        });
                    }
                }
                None
            }
            A2Effect::SensorJammer => Some(Status::Disable(Subsystem::Sensors)),
            A2Effect::ContainmentBreach => Some(Status::Disable(Subsystem::LifeSupport)),
            A2Effect::Polaron => self.a2_polaron(db, id).map(Status::Disable),
            A2Effect::Remodulate => Some(Status::Remodulate),
            A2Effect::MicroDrain { .. } => Some(Status::Drain),
            A2Effect::RestoreShields(amount) => {
                if let Some(u) = self.units.get_mut(id) {
                    let count = if u.shields.directional { 4 } else { 1 };
                    let caps = u.shields.caps();
                    for (shield, cap) in u.shields.now[..count].iter_mut().zip(caps) {
                        *shield = add_capped(*shield, amount, cap);
                    }
                }
                None
            }
            A2Effect::RestoreEnergy(amount) => {
                if let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) {
                    self.specials.ensure_pool(id, def);
                    let max = self.specials.max_energy(id, def);
                    if let Some(energy) = self.specials.energy_mut(id) {
                        *energy = add_capped(*energy, amount, max);
                    }
                }
                None
            }
            A2Effect::PsychonicBlast(fraction) => {
                if let Some([crew, _]) = self.units.get(id).and_then(|u| u.crew) {
                    self.a2_lose_crew(id, crew * fraction);
                }
                None
            }
            A2Effect::SelfDestruct(_)
            | A2Effect::Regeneration(_)
            | A2Effect::AutoAssimilator { .. }
            | A2Effect::HoldingBeam { .. }
            | A2Effect::ShieldProjector(_)
            | A2Effect::ShieldInversion(_)
            | A2Effect::TranswarpGate
            | A2Effect::TranswarpDrive { .. }
            | A2Effect::GalaxySeparate
            | A2Effect::GalaxyIntegrate { .. }
            | A2Effect::HoloGenerator
            | A2Effect::TractorBeam(_) => return,
        };
        if status.is_none() && matches!(rule.effect, A2Effect::Stock(StockSpecial::HoloEmitter))
            && crate::specials::rules::hologram_hits_only_whom_it_disguises(db.profile())
        {
            return;
        }
        if let Some(status) = status {
            // Drones hurt for the whole of their time: the effects of this tick have run already, and the tick an
            // effect ends on does nothing, so theirs ends one tick later (read from the executable, static).
            let drones = Tick::from(status == Status::Stock(stock::Status::Drones));
            self.specials.a2.record_effect(Effect {
                target: id,
                source: shot.source,
                weapon: w.key,
                status,
                until: self.clock.saturating_add(rule.duration.max(1)).saturating_add(drones),
            });
        }
        if let Some(t) = self.units.get(id) {
            self.events.push(SimEvent::Hit {
                target: id,
                by: shot.source,
                weapon: w.key,
                facing: shield_facing(t, shot.at),
                shield: Fixed::ZERO,
                hull: w.damage.max(Fixed::ZERO),
                at: t.pos,
            });
        }
    }
}
