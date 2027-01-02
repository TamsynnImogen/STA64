//! Whether a special may be used now: research, recharge, energy, cloak and weapons, for the player, the computer and the view.

use super::*;

/// The tech-assimilation beam is offered only while the craft's extra weapons number fewer than
/// its class's `maxExtraWeapons` (absent: zero, never; read from the executable, static).
pub(super) fn tech_beam_full(weapon: &WeaponDef, def: &UnitDef, extras: usize) -> bool {
    matches!(weapon.a2_special, Some(A2SpecialDef { effect: A2Effect::Stock(StockSpecial::Beam {
        effect: sta_content::stock_special::Beam::TechAssimilation { .. }, .. }), .. }))
        && extras >= stock::extra_weapon_cap(def)
}

/// Whether the mounted Armada II special meets its current tech requirement.
pub fn a2_special_researched(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    view.unit(unit).and_then(|u| db.unit(u.def))
        .and_then(|def| weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)))
        .is_some_and(|(_, weapon, _)| view.a1_specials.assimilated_for(unit).any(|key| key == weapon.key)
            || a1::researched_in_view(view, db, unit, weapon))
}

/// Ticks until the unit's Armada II family special at `slot` is ready again after its last use (zero when it is
/// not waiting): what the Fleet Operations hooks' recharge fill measures against the weapon's `shotDelay`.
pub fn a2_special_wait_left(view: &WorldView, unit: EntityId, slot: u8) -> Tick {
    view.a1_specials.ready_at.binary_search_by_key(&(unit, slot), |r| (r.0, r.1))
        .map_or(0, |i| view.a1_specials.ready_at[i].2.saturating_sub(view.clock))
}

/// Whether a palette press orders this craft's special: the original's test for the craft a special button orders
/// asks only the technology (and whether the craft is a copy that may not use the weapon). Recharge, special
/// energy, switched-off weapons, a cloak and a cease-fire are not asked: the order is given all the same (Armada II family; read
/// from the executables, static; what the order then does: [`Sim::take_unready_a2_special`]). A weapon that is on
/// always passes. STA64 also leaves out a craft held in stasis: the original refuses to select one (read from
/// the executable, static).
pub fn a2_special_takes_order(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, _)) = weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    u.hull[0] > Fixed::ZERO
        && u.progress.is_none_or(|p| p >= Fixed::ONE)
        && (a1::a1_special_active(view, unit, slot)
            || view.a1_specials.stasis.binary_search(&unit).is_err()
                && view.a1_specials.copies.binary_search(&unit).is_err()
                && a2_special_researched(view, db, unit, slot)
                && !tech_beam_full(w, def, view.a1_specials.assimilated_for(unit).count()))
}

/// Whether a press of the button of any special reaches this craft: its technology is there (or the weapon was gained at
/// run time) and the craft is no copy that may not use it. As for [`a2_special_takes_order`], nothing else is asked, and
/// a weapon that is on always passes (Armada II family; read from the executables, static). The sim's own test of such a
/// press is `orders::special_press`.
pub fn special_takes_press(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    let Some(u) = view.unit(unit) else { return false };
    let Some((kind, w)) = db.unit(u.def).and_then(|def| crate::specials::specials_in_view(db, def, view, unit).nth(usize::from(slot))) else { return false };
    if matches!(kind, SpecialKind::A2(_)) {
        return a2_special_takes_order(view, db, unit, slot);
    }
    u.hull[0] > Fixed::ZERO
        && u.progress.is_none_or(|p| p >= Fixed::ONE)
        && (crate::specials::special_on(view, db, unit, slot)
            || view.a1_specials.stasis.binary_search(&unit).is_err()
                && view.a1_specials.copies.binary_search(&unit).is_err()
                && (view.a1_specials.assimilated_for(unit).any(|key| key == w.key) || a1::researched_in_view(view, db, unit, w)))
}

/// [`Sim::trigger_allows`] as far as the view shows it.
pub(in crate::specials) fn trigger_allows_in_view(view: &WorldView, db: &ContentDb, u: &crate::view::UnitView, w: &WeaponDef) -> bool {
    let listed = |ids: &[EntityId]| ids.binary_search(&u.id).is_ok();
    let a1 = &view.a1_specials;
    (!u.flags.contains(UnitFlags::WEAPONS_OFF) || super::weapon_hold::overrides(w)
            || super::passes_cloak_hold(db, w) && listed(&a1.cloak_weapon_holds))
        && super::cloak_lets_special(u.flags, w, || listed(&a1.cloak_enhanced) || listed(&a1.cloak_fire_open))
}

/// Whether the selected ship can arm or activate this special now.
pub fn a2_special_ready(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8) -> bool {
    if !a2_special_takes_order(view, db, unit, slot) {
        return false;
    }
    let Some(u) = view.unit(unit) else {
        return false;
    };
    let Some(def) = db.unit(u.def) else {
        return false;
    };
    let Some((_, w, _)) = weapon_at_with(db, def, slot, view.a1_specials.assimilated_for(unit)) else {
        return false;
    };
    (view.clock >= view.cease_fire_until || w.fleet_policy.override_cease_fire)
        && (a1::a1_special_active(view, unit, slot)
        || trigger_allows_in_view(view, db, u, w)
            && view.a1_specials.cooling.binary_search(&(unit, slot)).is_err()
            && u.energy.map_or(def.special_energy_max, |e| e[0]) >= w.energy_cost)
}

impl Specials {
    #[cfg(test)]
    pub(crate) fn a2_cooling_rows(&mut self) -> &mut Vec<(EntityId, u8, Tick)> {
        &mut self.a2.cooling
    }

    /// [`Self::copy_preserved_a2`] for the specials Armada II shares with Armada I.
    pub(crate) fn copy_preserved_a1(&mut self, old: EntityId, new: EntityId, from: u8, to: u8) {
        self.a1.copy_wait(old, new, from, to);
    }

    /// Carries a special's recharge; an old special that is ready makes the new one ready.
    pub(crate) fn copy_preserved_a2(&mut self, old: EntityId, new: EntityId, from: u8, to: u8) {
        let until = self.a2.cooling.binary_search_by_key(&(old, from), |row| (row.0, row.1)).ok().map(|index| self.a2.cooling[index].2);
        match (self.a2.cooling.binary_search_by_key(&(new, to), |r| (r.0, r.1)), until) {
            (Ok(index), Some(until)) => self.a2.cooling[index].2 = until,
            (Err(index), Some(until)) => self.a2.cooling.insert(index, (new, to, until)),
            (Ok(index), None) => { self.a2.cooling.remove(index); }
            (Err(_), None) => {}
        }
    }
}

impl Sim {
    /// The waits of the mounted specials and replacement weapons ([`Sim::weapon_waits`]).
    pub(crate) fn special_waits(&self, db: &ContentDb) -> Vec<crate::combat::weapons::WeaponWait> {
        let def = |id: EntityId| self.units.get(id).and_then(|u| db.unit(u.def));
        let row = |id: EntityId, mount: usize, until: Tick| {
            let weapon = db.weapon(def(id)?.hardpoints.get(mount)?.weapon.key)?;
            // The last wait: `shotDelay` and the crew's part of it; the team's part and the jitter are not kept.
            crate::combat::weapons::WeaponWait::of(id, mount, weapon, until.saturating_sub(self.clock), weapon.refire, self.weapons.crew_factor(db, weapon, id))
        };
        let specials = self.specials.a2.cooling.iter().filter_map(|&(id, slot, until)| {
            let (mount, ..) = specials_indexed(db, def(id)?).nth(usize::from(slot))?;
            row(id, mount, until)
        });
        specials.chain(self.replacements.waits(self.clock).filter_map(|(id, mount, until)| row(id, mount, until))).collect()
    }

    /// Armada II family: a special weapon starts on the initial reload every weapon is made with, so a new
    /// craft's special does not fire before it has run out: a random share of `shotDelay`, or what
    /// `initialShotDelayModifier` says in Fleet Operations 4 and Roots (read from the executables and the hooks,
    /// static; a special launcher and Roots' modifier measured). Copies the initial reloads drawn since the last
    /// call to where a special and a replacement weapon keep their wait.
    pub(crate) fn seed_first_waits(&mut self, db: &ContentDb) {
        let waits = self.weapons.take_first_waits();
        if !super::rules::weapon_start(db.profile()).specials_wait {
            return;
        }
        for (id, mount, until) in waits {
            let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { continue };
            let Some((slot, kind)) = specials_indexed(db, def).enumerate()
                .find_map(|(slot, (index, kind, _))| (index == mount).then_some((slot, kind))) else { continue };
            match kind {
                SpecialKind::A2(_) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    if let Err(i) = self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
                        self.specials.a2.cooling.insert(i, (id, slot, until));
                    }
                }
                // A passive detector is never fired.
                SpecialKind::A1(sta_content::A1SpecialKind::DetectCloak) => {}
                SpecialKind::A1(_) => {
                    let Ok(slot) = u8::try_from(slot) else { continue };
                    self.specials.a1.seed_wait(id, slot, until);
                }
                SpecialKind::Replace => self.replacements.seed_wait(id, mount, until),
                // These read the mount itself, or have no shot timer: a resource weapon works by its own clock.
                SpecialKind::Cloak | SpecialKind::PointDefence | SpecialKind::Resource => {}
            }
        }
    }

    /// Make the weapons of `id` now when an order or a carried weapon state meets it before its first weapon
    /// update, so that its specials' first waits count at once.
    pub(crate) fn make_first_waits(&mut self, db: &ContentDb, id: EntityId) {
        if !super::rules::weapon_start(db.profile()).specials_wait {
            return;
        }
        let Some(def) = self.units.get(id).filter(|u| !u.is_unfinished()).and_then(|u| db.unit(u.def)) else { return };
        self.weapons.init_mounts(self.clock, db, id, def, &mut self.rng);
        self.seed_first_waits(db);
    }

    /// Whether the weapon trigger itself lets `caster` fire `weapon`: its weapons are not switched off or
    /// held (unless the weapon bypasses that), and a cloak lets it fire.
    pub(in crate::specials) fn trigger_allows(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, dip: Diplomacy<'_>) -> bool {
        let id = caster.id;
        let bypass = super::weapon_hold::overrides(weapon);
        let enabled = !caster.flags.contains(UnitFlags::WEAPONS_OFF)
            || super::passes_cloak_hold(db, weapon) && self.specials.cloak_only_weapon_hold(db, id, def, &self.subsystems);
        (bypass || enabled && !self.specials.a2_held(id, Subsystem::Weapons, self.clock))
            && super::cloak_lets_special(caster.flags, weapon, || self.specials.cloak_fire_open(db, caster)
                || self.specials.enhanced_by_cloak_aura(db, &self.units, self.clock, dip, caster))
    }

    fn ready_a2_cast(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, cooldown: Result<usize, usize>, dip: Diplomacy<'_>) -> bool {
        self.a2_researched(db, caster, weapon, dip) && self.a2_weapon_ready(db, caster, def, weapon, cooldown, dip)
    }

    /// Whether `caster`'s owner has researched `weapon`; an assimilated weapon needs no research.
    pub(in crate::specials) fn a2_researched(&self, db: &ContentDb, caster: &Entity, weapon: &WeaponDef, dip: Diplomacy<'_>) -> bool {
        self.specials.assimilated(caster.id).any(|key| key == weapon.key)
            || a1::researched_in_world(db, &self.units, dip, caster, weapon)
    }

    /// Whether a special ordered by `player` asks for the research: a player's or a computer player's does, a mission
    /// script's is a commanded special ([`rules::a_commanded_special_asks_research`](super::rules)).
    pub(in crate::specials) fn a2_order_asks_research(&self, db: &ContentDb, player: PlayerId) -> bool {
        player.is_player() || super::rules::a_commanded_special_asks_research(db.profile())
    }

    /// Whether `weapon` may fire now, its research aside.
    pub(in crate::specials) fn a2_weapon_ready(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, cooldown: Result<usize, usize>, dip: Diplomacy<'_>) -> bool {
        let id = caster.id;
        self.trigger_allows(db, caster, def, weapon, dip)
            && !self.specials.stasis(id, self.clock)
            && !self.specials.is_gemini(id)
            && !cooldown.is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock)
            && !tech_beam_full(weapon, def, self.specials.assimilated(id).count())
            && self.specials.energy_of(id).unwrap_or(def.special_energy_max) >= weapon.energy_cost
    }

    pub(in crate::specials) fn ready_automatic_a2(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, weapon: &WeaponDef, slot: u8) -> bool {
        let cooldown = self.specials.a2.cooling.binary_search_by_key(&(caster.id, slot), |entry| (entry.0, entry.1));
        !self.specials.a2.channels.iter().any(|channel| channel.source == caster.id && channel.slot == slot)
            && !self.specials.a2.pulses.iter().any(|pulse| pulse.active_slots().any(|at| at == (caster.id, slot)))
            && !self.specials.a2.effects.iter().any(|effect| {
                effect.target == caster.id && effect.status == Status::Regenerate(slot) && effect.until > self.clock
            })
            && self.ready_a2_cast(db, caster, def, weapon, cooldown, self.diplomacy())
            && self.weapons.ammunition.affordable(caster, def, weapon.ammunition_cost) > 0
            && self.computer_cloak_allows(db, caster.id, weapon)
    }

    /// Whether the computer's own choice of a special may take `weapon` as far as the cloak goes: in the Armada II
    /// family only a `cloakEnable` one in every cloak state, an enhancer or not (read from the executable, static).
    pub(in crate::specials) fn computer_cloak_allows(&self, db: &ContentDb, id: EntityId, weapon: &WeaponDef) -> bool {
        !super::rules::special_gate(db.profile()).one_trigger || self.specials.cloak_state(id).is_none() || weapon.base.cloak_enable == Some(true)
    }

    /// Whether the special `w` an order names may fire now, its research aside.
    fn ordered_ready(&self, db: &ContentDb, caster: &Entity, def: &UnitDef, w: &WeaponDef, rule: Ordered, slot: u8) -> bool {
        match rule {
            Ordered::Own(_) => {
                let cooldown = self.specials.a2.cooling.binary_search_by_key(&(caster.id, slot), |r| (r.0, r.1));
                self.a2_weapon_ready(db, caster, def, w, cooldown, self.diplomacy())
            }
            Ordered::Shared(data, _) => self.a1_weapon_ready(db, caster, def, w, data, slot),
        }
    }

    /// `special_order_approach` (#1769; measured on stock Armada II through the order path): a
    /// player's or a mission script's special ordered at a unit or a point beyond its reach is kept, and the craft
    /// closes in to fire it. True when the order may be held ([`Sim::a2_special_hold_valid`]),
    /// the cast is ready now and only the distance stands in the way.
    pub(crate) fn a2_special_wants_approach(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> bool {
        if !self.a2_special_hold_valid(db, player, id, slot, target) {
            return false;
        }
        let (Some(caster), dip) = (self.units.get(id), self.diplomacy()) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = ordered_at(db, def, slot, self.specials.assimilated(id)) else { return false };
        (!self.a2_order_asks_research(db, player) || self.a2_researched(db, caster, w, dip))
            && self.ordered_ready(db, caster, def, w, rule, slot)
            && self.weapons.ammunition.affordable(caster, def, w.ammunition_cost) > 0
            && !self.a2_special_in_reach(db, id, slot, target)
    }

    /// Where the game has it ([`weapon_rules::ToggleOrders::taken_while_on`]), whether an order of `id`'s
    /// special in `slot` at `target` meets the special switched on: a `toggle` special that needs a target,
    /// running a sustained beam or a hologram projection, ordered at a target (the same one or another). The
    /// engine then switches it off; its switch-off and the new shot land in the same weapon update and cancel
    /// out (the special-attack handler and the weapon's trigger; read from the executable, static). Out of
    /// reach the order is held whether or not the switch-off took or the special is ready, and triggers the
    /// special once on arrival ([`Sim::a2_special_hold_valid`], `orders::a1_special_attack`). An open gate
    /// (`wormholegen`) whose weapon sets `needTarget = 1` takes the same path: the switch-off closes the gate
    /// (its closing is not timed, and in reach the new point is not used); out of reach the craft closes in and
    /// triggers the gate once on arrival, which opens it at the new point only when it is ready and paid for
    /// (read from the executable, static). With `needTarget = 0` the engine ignores the repeat, as STA64's
    /// refusal does; a gate weapon that leaves the key out takes the class's own default, which is not read, so
    /// STA64 keeps refusing (INTERIM). A running fusion ordered at a target again keeps being refused (INTERIM:
    /// the engine flips it off).
    pub(crate) fn a2_toggle_refire(&self, db: &ContentDb, id: EntityId, slot: u8, target: Target) -> bool {
        if !weapon_rules::ToggleOrders::of(db.profile()).taken_while_on || target == Target::None {
            return false;
        }
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return false };
        let Some((_, w, rule)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        let federation = &self.specials.a2.federation;
        w.toggle && rule.target != A2Target::Immediate
            && (self.specials.a2.channel_running(id, slot) || federation.projects(id, slot)
                || w.base.need_target == Some(true) && rule.effect == A2Effect::TranswarpGate
                    && federation.holds_gate(id, slot))
    }

    /// Where the game has it ([`weapon_rules::ToggleOrders::switch_off_waits_for_the_reload`]), whether the
    /// weapon's own update drops a switch-off order for `id`'s running special `w` in `slot`. A sustained-beam
    /// or area-effect weapon class (`toggleweapon`, `areacannon`, `areamissile`) ignores it while the shot
    /// timer its switch-on reloaded still runs; the order is spent all the same. Switching off does not reload
    /// the timer, so once it has run out a switch-off acts at once. Cloaks, reflection, regeneration, speed
    /// boost, point defence, holograms, fusion and self-destruct act on the order at once (read from the
    /// executable, static; `areamissile` is STA64's reading of the class label). STA64's shot timer is the
    /// special's cooldown row.
    pub(crate) fn a2_switch_off_dropped(&self, db: &ContentDb, id: EntityId, slot: u8, w: &WeaponDef) -> bool {
        weapon_rules::ToggleOrders::of(db.profile()).switch_off_waits_for_the_reload
            && w.launcher_in(&["toggleweapon", "areacannon", "areamissile"])
            && self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1))
                .is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock)
    }

    /// Armada II family: whether `id`'s special in `slot` would be triggered but lacks what its
    /// own update asks: the trigger lets it fire (weapons on and not held, no cloak in the way),
    /// and its cooldown still runs, or it lacks special energy or ammunition.
    /// The order path asks none of these, so a held order that comes in reach is spent whether
    /// or not they allow the shot (read from the executable, static; see
    /// `orders::a1_special_attack`).
    pub(crate) fn a2_special_unready(&self, db: &ContentDb, id: EntityId, slot: u8) -> bool {
        let Some(caster) = self.units.get(id) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = ordered_at(db, def, slot, self.specials.assimilated(id)) else { return false };
        let recharging = match rule {
            Ordered::Own(_) => self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1))
                .is_ok_and(|i| self.specials.a2.cooling[i].2 > self.clock),
            Ordered::Shared(..) => self.specials.a1.cooling(id, slot, self.clock),
        };
        // The trigger's own refusals (weapons off or held, a cloak that does not let it fire) keep the order.
        self.trigger_allows(db, caster, def, w, self.diplomacy())
            && (recharging
            || self.specials.energy_of(id).unwrap_or(def.special_energy_max) < w.energy_cost
            || self.weapons.ammunition.affordable(caster, def, w.ammunition_cost) == 0)
    }

    /// Whether a held special order of `id` stands: a mobile craft of `player` (or, for an order
    /// that is no computer player's, any craft or station already in reach; a mission script orders
    /// every owner's, as the engine's command does not ask who gave it: static) whose special in
    /// `slot` may close in (not a self-destruct, a regeneration or a running channel), and a target
    /// it may take. A ram, a transwarp drive and a terrain artillery weapon follow the same rule; the
    /// artillery's pick of a unit is the place that unit is at (read from the executables and the
    /// hooks, static). Energy, ammunition and cooldown are not asked here: a held order that comes in reach without them is spent
    /// ([`Sim::a2_special_unready`]). A running toggled channel ordered at a target again
    /// ([`Sim::a2_toggle_refire`]) may close in: its switch-off was dropped by the shot timer, and
    /// the order path keeps the order until it is in reach (read from the executable, static).
    pub(crate) fn a2_special_hold_valid(&self, db: &ContentDb, player: PlayerId, id: EntityId, slot: u8, target: Target) -> bool {
        if !db.features().special_order_approach {
            return false;
        }
        // A craft that cannot close in (a station, engines off) keeps a player's order and waits for the target to
        // come into reach (read from the executable, static).
        let Some(caster) = self.units.get(id).filter(|u| (!player.is_player() || u.owner == player) && u.hull[0] > Fixed::ZERO && !u.is_unfinished()
            && (u.kind == EntityKind::Craft && u.mobile()
                || matches!(u.kind, EntityKind::Craft | EntityKind::Station) && !self.ai_seats.contains(&player))) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = ordered_at(db, def, slot, self.specials.assimilated(id)) else { return false };
        if db.infestation(w.key).is_some() && !self.can_infest(caster.owner, target) { return false; }
        if w.range <= Fixed::ZERO
            || rule.own().is_some_and(|rule| matches!(rule.effect, A2Effect::SelfDestruct(_) | A2Effect::Regeneration(_)))
            || self.specials.a2.channels.iter().any(|c| c.source == id && c.slot == slot)
                && !self.a2_toggle_refire(db, id, slot, target)
        {
            return false;
        }
        let dip = self.diplomacy();
        let target = match target {
            Target::Entity(t) if rule.own().is_some_and(|rule| terrain_artillery(w, rule)) => {
                let Some(t) = self.units.get(t).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)
                    && (t.owner == caster.owner || !t.flags.contains(UnitFlags::CLOAKED))) else { return false };
                Target::Point(t.pos)
            }
            target => target,
        };
        match (rule.target(), target) {
            (A2Target::Entity, Target::Entity(t)) => self.units.get(t).is_some_and(|t| match rule {
                Ordered::Own(rule) => target_ok(db, w, rule, caster, t, dip, None, None) && !self.assimilation_refused(rule, t.id),
                Ordered::Shared(data, _) => self.a1_target_ok(db, w, data, caster, t),
            }),
            (A2Target::Point, Target::Point(at)) => self.bounds.is_none_or(|(min, max)| at.x >= min.x && at.x <= max.x && at.z >= min.z && at.z <= max.z),
            _ => false,
        }
    }
}
