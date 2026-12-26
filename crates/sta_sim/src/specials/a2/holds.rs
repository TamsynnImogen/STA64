//! The timed effects on a unit, for the rest of the simulation and the view.

use super::*;

impl Specials {
    pub(crate) fn holographic_team(&self, id: EntityId, now: Tick) -> Option<PlayerId> {
        self.a2.effects.iter().find_map(|effect| match effect.status {
            Status::Stock(stock::Status::Disguise { as_owner, .. }) if effect.target == id && effect.until > now => Some(as_owner),
            _ => None,
        })
    }

    #[cfg(test)]
    pub(crate) fn disguise_for_test(&mut self, id: EntityId, shown: PlayerId) {
        self.a2.record_effect(Effect {
            target: id, source: id, weapon: ContentKey(0), until: Tick::MAX,
            status: Status::Stock(stock::Status::Disguise { previous: shown, as_owner: shown }),
        });
    }

    pub(crate) fn hold_nebula_sensors(&mut self, target: EntityId, field: ContentKey, now: Tick) {
        // Both engines dispatch nebula system 6 to the one-second sensor disable.
        self.a2.record_effect(Effect {
            target,
            source: EntityId::NONE,
            weapon: field,
            status: Status::Disable(Subsystem::Sensors),
            until: now.saturating_add(u64::from(TICK_HZ)),
        });
    }

    /// `transferStats` under the Fleet Operations hooks: the timed disables running on `old`'s
    /// systems run on `new` for the time they have left (one `old` put on itself, such as a field
    /// weapon's hold on its own caster, is `new`'s own), for each system in `present` (bit `n` in
    /// [`crate::combat::damage::system`] order; the hooks copy a system's disable timer only onto
    /// a system the new craft has; read from the hooks, static).
    pub(crate) fn copy_timed_disables(&mut self, old: EntityId, new: EntityId, present: u8, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && matches!(e.status,
                Status::Disable(sub) if present & (1 << crate::combat::damage::system(sub)) != 0))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        for effect in copies {
            self.a2.record_effect(effect);
        }
        self.a1.copy_system_holds(old, new, present, now);
    }

    /// `transferStats` under the Fleet Operations hooks: a slowing effect on `old` is copied onto
    /// `new` with the time it has left, and the new craft's speed limit is the old one's in
    /// proportion to the two classes' speeds (read from the hooks, static). STA64's slow is a share
    /// of the class's own speed, so the same share gives that proportion.
    pub(crate) fn copy_slow(&mut self, old: EntityId, new: EntityId, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && matches!(e.status, Status::Stock(stock::Status::Slow(_))))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        if copies.is_empty() {
            return;
        }
        self.a2.effects.retain(|e| e.target != new || !matches!(e.status, Status::Stock(stock::Status::Slow(_))));
        self.a2.effects.extend(copies);
    }

    /// `transferStats` under the Fleet Operations hooks: the other timed effects running on `old`
    /// run on `new` unscaled, for the time they have left (read from the hooks, static): a shared
    /// sight, a drain, a chant buff, an invulnerability or remodulation, a stasis hold, a
    /// sleeper's spy and a cloak-detection reveal. The hooks recreate only these kinds: a speed
    /// boost, a boarding party on its way aboard `old` and the hooks' repair effect end with it.
    /// Effects `old` cast on itself name `new` as their source. Cloak state, a ram and an extra
    /// weapon are no part of it (the cloak and the extra weapons have their own transfer, a ram
    /// names its target). Effects `old` cast on other units stay on them and run their time.
    /// Walked in the effect list's order and recorded one by one, so the result is deterministic.
    pub(crate) fn copy_timed_effects(&mut self, old: EntityId, new: EntityId, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == old && e.until > now && Self::carried_timed_effect(e.status))
            .map(|e| Effect { target: new, source: if e.source == old { new } else { e.source }, ..*e })
            .collect();
        for effect in copies {
            self.a2.record_effect(effect);
        }
        self.a1.copy_stasis(old, new, now);
    }

    /// The statuses [`Self::copy_timed_effects`] carries.
    fn carried_timed_effect(status: Status) -> bool {
        match status {
            Status::Drain | Status::Remodulate | Status::Chant => true,
            Status::Stock(status) => matches!(status, stock::Status::Intel { .. }),
            Status::Fleet(status) => matches!(status,
                fleet_ops4::Status::Drain { .. } | fleet_ops4::Status::Spy(_) | fleet_ops4::Status::Reveal),
            _ => false,
        }
    }

    /// A timed effect of the kind named `status` on `id` until `until` (tests).
    #[cfg(test)]
    pub(crate) fn hold_effect_for_test(&mut self, id: EntityId, status: &str, until: Tick) {
        let status = match status {
            "weapons" => Status::Disable(Subsystem::Weapons),
            "drain" => Status::Drain,
            "remodulate" => Status::Remodulate,
            "chant" => Status::Chant,
            "intel" => Status::Stock(stock::Status::Intel { observer: PlayerId(1), fleet: false }),
            "boost" => Status::Stock(stock::Status::Boost(0)),
            "fleet_drain" => Status::Fleet(fleet_ops4::Status::Drain { index: 0, per_second: Fixed::ONE }),
            "spy" => Status::Fleet(fleet_ops4::Status::Spy(PlayerId(1))),
            "reveal" => Status::Fleet(fleet_ops4::Status::Reveal),
            "boarding" => Status::Boarding { size: Fixed::ONE, team: PlayerId(1) },
            "fleet_boarding" => Status::Fleet(fleet_ops4::Status::Boarding { team: PlayerId(1), size: Fixed::ONE }),
            "repair" => Status::Fleet(fleet_ops4::Status::Repair),
            "view" => Status::GiveView { team: PlayerId(1), from: PlayerId(2) },
            other => panic!("unknown test effect {other}"),
        };
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status, until });
    }

    /// Name `source` as the caster of every effect on `target` (tests).
    #[cfg(test)]
    pub(crate) fn retag_effect_source_for_test(&mut self, target: EntityId, source: EntityId) {
        for e in self.a2.effects.iter_mut().filter(|e| e.target == target) {
            e.source = source;
        }
    }

    /// The remaining time of the effect `status` (as named by [`Self::hold_effect_for_test`]) on
    /// `id`, if any.
    #[cfg(test)]
    pub(crate) fn effect_left_for_test(&self, id: EntityId, status: &str, now: Tick) -> Option<Tick> {
        let mut probe = Self::default();
        probe.hold_effect_for_test(id, status, 0);
        let wanted = probe.a2.effects[0].status;
        self.a2.effects.iter().find(|e| e.target == id && e.status == wanted && e.until > now).map(|e| e.until - now)
    }

    /// A gravity slow of `id` to `fraction` of its speed (tests).
    #[cfg(test)]
    pub(crate) fn slow_for_test(&mut self, id: EntityId, fraction: Fixed) {
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status: Status::Stock(stock::Status::Slow(fraction)), until: Tick::MAX });
    }

    /// A timed disable of `sub` on `id` until `until` (tests).
    #[cfg(test)]
    pub(crate) fn hold_a2_for_test(&mut self, id: EntityId, sub: Subsystem, until: Tick) {
        self.a2.effects.push(Effect { target: id, source: id, weapon: ContentKey(0), status: Status::Disable(sub), until });
    }

    /// Hold the shields of `id` as Armada I's shield disruptor does.
    #[cfg(test)]
    pub(crate) fn hold_a1_shields_for_test(&mut self, id: EntityId, until: Tick) {
        self.a1.hold_shields_for_test(id, until);
    }

    /// End the timed switch-off of the engines of every craft `safe` names. A repulsion wave goes on
    /// pushing such a craft.
    pub(crate) fn free_engines(&mut self, safe: impl Fn(EntityId) -> bool) {
        for e in &mut self.a2.effects {
            if let Status::Stock(stock::Status::Drift { holds, .. }) = &mut e.status
                && *holds && safe(e.target)
            {
                *holds = false;
            }
        }
        self.a2.effects.retain(|e| e.status != Status::Disable(Subsystem::Engines) || !safe(e.target));
    }

    /// Whether a timed effect has `sub` of `id` disabled.
    pub(crate) fn timed_disable(&self, id: EntityId, sub: Subsystem, now: Tick) -> bool {
        self.a2.effects.iter().any(|e| e.target == id && e.until > now && e.status == Status::Disable(sub))
    }

    /// Whether a Fleet Operations cloak holds the shields of `id` down.
    pub(crate) fn cloak_shield_held(&self, id: EntityId, now: Tick) -> bool {
        self.a2.effects.iter().any(|e| e.target == id && e.until > now && e.status == Status::Fleet(fleet_ops4::Status::CloakShield))
    }

    pub(crate) fn a2_held(&self, id: EntityId, sub: Subsystem, now: Tick) -> bool {
        self.a2
            .effects
            .iter()
            .any(|e| e.target == id && e.until > now
                && (e.status == Status::Disable(sub)
                    || sub == Subsystem::Weapons && e.status == Status::Fleet(fleet_ops4::Status::Repair)
                    || sub == Subsystem::Weapons && matches!(e.status, Status::Fleet(fleet_ops4::Status::Ramming(_)))
                    || sub == Subsystem::Shields && e.status == Status::Fleet(fleet_ops4::Status::CloakShield)
                    || sub == Subsystem::Engines && matches!(e.status, Status::Stock(stock::Status::Drift { holds: true, .. }))))
            || sub == Subsystem::Engines
                && self
                    .a2
                    .channels
                    .iter()
                    .any(|c| c.holding && c.target == id && c.until > now)
    }

    /// A starbase taken by fighting boarders: seat `team` sees what seat `from` sees until
    /// `until`, while the station stays `team`'s ([`Self::capture_views`]).
    pub(crate) fn give_capture_view(&mut self, station: EntityId, source: EntityId, team: PlayerId, from: PlayerId, until: Tick) {
        self.a2.effects.push(Effect { target: station, source, weapon: ContentKey::NONE, status: Status::GiveView { team, from }, until });
    }

    /// The running capture views as `(seat that sees, seat whose sight it shares)`: one way only,
    /// and only while the station is still the capturing seat's (read from the executable,
    /// static: the effect ends on its first update after the station changed hands).
    pub(crate) fn capture_views<'a>(&'a self, units: &'a Entities, now: Tick) -> impl Iterator<Item = (PlayerId, PlayerId)> + 'a {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            Status::GiveView { team, from } if e.until > now && units.get(e.target).is_some_and(|u| u.owner == team) => Some((team, from)),
            _ => None,
        })
    }

    /// The Fleet Operations hooks' capture invulnerability on `target` for `ticks`, shown with the
    /// remodulation bubble: none when a remodulation-type invulnerability already runs on it,
    /// which keeps its own time (read from the executable and the hooks, static). Returns
    /// whether it was given.
    pub(crate) fn capture_invulnerability(&mut self, target: EntityId, source: EntityId, weapon: ContentKey, now: Tick, ticks: Tick) -> bool {
        if self.a2_invulnerable(target, now) {
            return false;
        }
        self.a2.effects.push(Effect { target, source, weapon, status: Status::Remodulate, until: now.saturating_add(ticks) });
        true
    }

    pub(crate) fn a2_invulnerable(&self, id: EntityId, now: Tick) -> bool {
        self.a2
            .effects
            .iter()
            .any(|e| e.target == id && e.status == Status::Remodulate && e.until > now)
    }

    pub(crate) fn a2_disabled_units(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.a2
            .effects
            .iter()
            .filter_map(|e| matches!(e.status, Status::Disable(_) | Status::Stock(stock::Status::Drift { holds: true, .. })).then_some(e.target))
            .chain(
                self.a2
                    .channels
                    .iter()
                    .filter(|c| c.holding)
                    .map(|c| c.target),
            )
    }

    /// A chant ordnance landed on `target`: its factors hold until `until`.
    pub(in crate::specials) fn begin_chant(&mut self, target: EntityId, source: EntityId, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { target, source, weapon, status: Status::Chant, until });
    }

    /// A disabling ordnance hit `target`: its weapons are off until `until`.
    pub(in crate::specials) fn disable_weapons_by(&mut self, target: EntityId, source: EntityId, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { target, source, weapon, status: Status::Disable(crate::command::Subsystem::Weapons), until });
    }

    /// The chant that counts on `id`: with several, the oldest gives every factor until its time is up (read from the
    /// executables, static).
    pub(crate) fn a2_chant(&self, db: &ContentDb, id: EntityId, tick: Tick) -> Option<A2Effect> {
        let e = self
            .a2
            .effects
            .iter()
            .find(|e| e.target == id && e.status == Status::Chant && e.until > tick)?;
        let w = db.weapon(e.weapon)?;
        w.ordnance_effect.as_ref().and_then(|effect| effect.chant()).or_else(|| Some(w.a2_special?.effect))
    }

    pub(crate) fn effect_view(
        &self,
        tick: Tick,
        units: &Entities,
        db: Option<&ContentDb>,
        subsystems: &crate::combat::damage::Subsystems,
    ) -> a1::SpecialView {
        let mut view = self.a1.view(tick, units, db);
        self.a2.merge_view(&mut view, tick, db);
        if let Some(db) = db {
            if db.profile() == Profile::Sta1Classic && !db.rules().legacy_a1_cloaked_specials() || db.profile().is_armada2() {
                view.cloak_weapon_holds = self.muted.iter().filter_map(|(id, _)| {
                    let def = db.unit(units.get(id)?.def)?;
                    (self.cloak_only_weapon_hold(db, id, def, subsystems) && !self.a2_held(id, Subsystem::Weapons, tick))
                        .then_some(id)
                }).collect();
            }
            view.ready_at.extend(self.recloak_ready(db, units, tick));
            view.ready_at.sort_unstable();
            view.cloak_fire_open = self.cloak.iter().map(|(id, _)| id)
                .filter(|&id| units.get(id).is_some_and(|unit| self.cloak_fire_open(db, unit)))
                .collect();
            let mut exits = std::collections::BTreeMap::new();
            let mut entries = std::collections::BTreeMap::new();
            for (source, slot, [entry, exit]) in self.a2.federation.gate_sources(tick) {
                let effect = units.get(source).and_then(|unit| db.unit(unit.def)).and_then(|def| {
                    weapon_at_with(db, def, slot, self.a2.assimilated(source)).map(|(_, _, rule)| rule.effect)
                });
                if effect == Some(A2Effect::TranswarpGate) && units.contains(exit) {
                    exits.insert(source, exit);
                }
                if effect == Some(A2Effect::TranswarpGate) && units.contains(entry) {
                    entries.insert(source, entry);
                }
            }
            view.transwarp_exits.extend(exits);
            view.transwarp_entries.extend(entries);
        }
        view
    }
}
