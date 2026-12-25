//! Explosion rings: self-destruct, latinum loads and mines.

use super::*;

impl Sim {
    pub(super) fn a2_self_destruct(&mut self, db: &ContentDb, effect: Effect) -> Option<PlayerId> {
        let caster = self.units.get(effect.target)?;
        if caster.flags.contains(UnitFlags::IMMORTAL) || caster.flags.contains(UnitFlags::DYING) {
            return None;
        }
        let owner = caster.owner;
        // The countdown ends in the destroy step a lethal hit ends in, so every game with a dying phase runs it here
        // too (read from the executables, static; the Fleet Operations hooks leave the countdown alone).
        if matches!(caster.kind, EntityKind::Craft | EntityKind::Station)
            && db.unit(caster.def).is_some_and(|def| db.unit_features(def).dying_phase)
        {
            self.units.get_mut(effect.target)?.hull[0] = Fixed::ZERO;
            self.start_dying(db, vec![(effect.target, Some(effect.target))]);
            // Keep the weapon identity until actual removal, including through a save.
            self.specials.a2.record_effect(Effect { until: Tick::MAX, ..effect });
            return None;
        }
        self.queue_self_destruct_blast(db, effect);
        self.despawn_self_destructed(effect.target).then_some(owner)
    }

    /// A committed countdown explodes at the craft's final position. `true`: the craft goes with
    /// its self-destruct explosion, not its `fireball`.
    pub(crate) fn release_self_destruct(&mut self, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(effect) = self.specials.a2.effects.iter().copied().find(|effect| {
            effect.target == id && effect.until == Tick::MAX && matches!(effect.status, Status::Destruct(_))
        }) else {
            return false;
        };
        self.queue_self_destruct_blast(&db, effect);
        true
    }

    /// An Armada II family freighter that explodes with latinum aboard: its self-destruct
    /// explosion over `radius` (load times `explosionUnitsPerLatinum`) in place of the usual one
    /// (read from the executable, static). `false`: no blast (no self-destruct explosion rule, or
    /// no radius), and the craft's own explosion rules stay as they are.
    pub(crate) fn queue_latinum_blast(&mut self, db: &ContentDb, id: EntityId, radius: Fixed) -> bool {
        let Some(craft) = self.units.get(id) else { return false };
        if radius <= Fixed::ZERO || db.unit(craft.def).is_none_or(|d| d.self_destruct_blast.is_none()) {
            return false;
        }
        self.specials.a2.blasts.push(Blast {
            source: craft.id,
            def: craft.def,
            weapon: ContentKey::NONE,
            at: craft.pos,
            radius,
            reached: Fixed::ZERO,
        });
        true
    }

    /// An Armada II family mine array that reaches its target: its self-destruct explosion over
    /// `radius` (`destructRadius`) at the target's centre (read from the executable, static).
    /// `false`: no blast (no self-destruct explosion rule, or no radius).
    pub(crate) fn queue_mine_blast(&mut self, db: &ContentDb, mine: EntityId, at: Vec3, radius: Fixed) -> bool {
        let Some(def) = self.units.get(mine).map(|m| m.def) else { return false };
        if radius <= Fixed::ZERO || db.unit(def).is_none_or(|d| d.self_destruct_blast.is_none()) {
            return false;
        }
        self.specials.a2.blasts.push(Blast { source: mine, def, weapon: ContentKey::NONE, at, radius, reached: Fixed::ZERO });
        true
    }

    fn queue_self_destruct_blast(&mut self, db: &ContentDb, effect: Effect) {
        let Some(A2Effect::SelfDestruct(radius)) = db.weapon(effect.weapon).and_then(|w| w.a2_special).map(|s| s.effect) else { return };
        let Some(caster) = self.units.get(effect.target) else { return };
        if let Some(blast) = db.unit(caster.def).and_then(|d| d.self_destruct_blast.as_ref()) {
            let radius = radius * blast.radius_factor;
            if radius > Fixed::ZERO {
                self.specials.a2.blasts.push(Blast {
                    source: caster.id,
                    def: caster.def,
                    weapon: effect.weapon,
                    at: caster.pos,
                    radius,
                    reached: Fixed::ZERO,
                });
            }
        }
    }

    pub(super) fn step_a2_blasts(&mut self, db: &ContentDb) {
        let ticks = Fixed::from_int(TICK_HZ as i32);
        let ring = crate::specials::rules::ring_hits(db.profile());
        for mut blast in std::mem::take(&mut self.specials.a2.blasts) {
            let artillery = if blast.def == ContentKey::NONE { db.weapon(blast.weapon) } else { None };
            let rule = if let Some(weapon) = artillery {
                weapon.ground_ordnance.as_ref().and_then(|ground| ground.blast.as_ref())
            } else {
                db.unit(blast.def).and_then(|d| d.self_destruct_blast.as_ref())
            };
            let Some(rule) = rule else { continue; };
            let step = (rule.rate * Fixed::from_int(2) / ticks).max(Fixed::from_bits(1));
            blast.reached = add_capped(blast.reached, step, blast.radius);
            // The hit never names a weapon, and a shooter only where `RingHits` says so.
            let names_source = if artillery.is_some() { ring.artillery_names_shooter } else { ring.others_name_exploder };
            let by = if names_source { blast.source } else { EntityId::NONE };
            let credit = self.blast_credit(db, &blast);
            for target in self.units.iter().filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && u.hull[0] > Fixed::ZERO
                    && a1::in_range(blast.at, u.pos, blast.reached)
            }) {
                if ring.skips_phased && self.specials.phased(db, target) {
                    continue;
                }
                // The distance is the one in space (read from the executables, static).
                let (dx, dy, dz) = (target.pos.x - blast.at.x, target.pos.y - blast.at.y, target.pos.z - blast.at.z);
                if dy.abs() > blast.reached {
                    continue;
                }
                let d = (dx * dx + dz * dz + dy * dy).sqrt();
                let share = (Fixed::ONE - d / blast.reached).max(Fixed::ZERO);
                if share <= Fixed::ZERO {
                    continue;
                }
                // Each frame the shockwave deals `damageBase + damageVariance x U[-1, 1]` times the
                // falloff, both by the target's class (read from the executables, static).
                let (damage, variance, crew_loss) = rule.against(db.unit(target.def).map_or("", |d| d.odf.as_str()));
                let per_tick = crate::combat::casualty::varied(damage, variance, &mut self.rng) / ticks;
                let hull = per_tick * share;
                if hull <= Fixed::ZERO {
                    continue;
                }
                // The hit goes through shields, a location roll and the crew laws with the
                // shockwave's own crew keys (read from the executables, static).
                self.specials.a2.blast_hits.push((self.events.len(), crew_loss, credit));
                self.events.push(SimEvent::Hit {
                    target: target.id,
                    by,
                    weapon: ContentKey::NONE,
                    facing: shield_facing(target, blast.at),
                    shield: Fixed::ZERO,
                    hull,
                    at: target.pos,
                });
            }
            if blast.reached < blast.radius {
                self.specials.a2.blasts.push(blast);
            }
        }
    }

    /// Who a kill by `blast`'s ring is credited to. In the Armada II family the ring of a
    /// self-destruct or a latinum load carries the exploding craft as its damage source only when its
    /// `selfDestruct` explosion sets `blameTheExploder`; otherwise (no `blameTheShooter` either) it
    /// carries none, and a mine array's ring never carries one (read from the executables, static;
    /// Fleet Operations and Roots unchanged). An artillery ring, Armada I and Native keep the blast's
    /// source.
    fn blast_credit(&self, db: &ContentDb, blast: &Blast) -> Option<EntityId> {
        if !db.profile().is_armada2() || blast.def == ContentKey::NONE {
            return Some(blast.source);
        }
        let def = db.unit(blast.def)?;
        if def.mine_array.is_some() {
            return None;
        }
        def.stats.self_destruct.as_deref().filter(|name| db.explosion_blames_exploder(name)).map(|_| blast.source)
    }
}
