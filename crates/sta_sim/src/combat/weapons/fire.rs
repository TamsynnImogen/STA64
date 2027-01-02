//! One tick of the weapons: shots and beams in flight, then every mount that may fire.

use sta_content::weapon::OrdnanceEffect;

use super::*;
use super::effect_objects::Volley;
use crate::specials::{CloakState, Landed, Landing};

/// Ordnance classes whose damage a weapon-enhancer aura multiplies: every other class keeps
/// its damage, while the range factor applies to every weapon. Read from the executable, static.
const AURA_DAMAGE_CLASSES: &[&str] = &["phaser", "photontorpedo", "shieldremovingtorpedo"];

impl Weapons {
    /// One tick of weapons at tick `tick` (the tick being computed).
    ///
    /// Standalone form: it has no special-energy pools and draws from a
    /// throwaway RNG, so it is only right for content without
    /// `pd_energy` and `weapon_shot_timing`; the sim uses
    /// [`Weapons::step_with_perception`].
    pub fn step(
        &mut self,
        tick: u64,
        units: &Entities,
        db: &ContentDb,
        teams: &[(PlayerId, TeamId)],
        events: &mut Vec<SimEvent>,
    ) {
        let (mut specials, mut rng) = (Specials::default(), Rng::new(1));
        let (subsystems, attrs) = (Subsystems::default(), crate::attrs::Attrs::default());
        let mut alerts = crate::alert::Alerts::default();
        self.step_with_perception(tick, units, db, crate::relations::Diplomacy::plain(teams), &[], &Table::new(), &mut specials, &Default::default(), &subsystems, &mut rng, &Default::default(), &mut alerts, events, &mut Default::default(), super::targeting::Derelicts::of(&subsystems, &attrs, &[], &[]), false, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_with_perception(
        &mut self,
        tick: u64,
        units: &Entities,
        db: &ContentDb,
        teams: crate::relations::Diplomacy<'_>,
        factions: &[(PlayerId, String)],
        perception: &Table<PlayerId>,
        specials: &mut Specials,
        shields: &crate::nebula::NebulaShields,
        subsystems: &Subsystems,
        rng: &mut Rng,
        switches: &crate::switches::SwitchTable,
        alerts: &mut crate::alert::Alerts,
        events: &mut Vec<SimEvent>,
        sight: &mut crate::sensors::Memo,
        derelicts: super::targeting::Derelicts<'_>,
        cease_fire: bool,
        bounds: Option<(Vec3, Vec3)>,
    ) -> Vec<(usize, super::damage::ImpactRule)> {
        use super::damage::ImpactRule;

        self.ammunition.reload(tick, units, db);
        let upgrades = ShipUpgrades::collect(db, units);
        let upgraded_at_hit = ShotDamage::of(db.profile()) == ShotDamage::UpgradedAtHit;
        let normal_weapon_tree = db.tech_tree().filter(|_| db.rules().normal_weapon_tech());
        let mut weapon_availability = BTreeMap::new();
        let mut impact_rules = Vec::new();
        let mut a1_area_grid = None;
        let alive = |id: EntityId| units.get(id).filter(|u| u.hull[1] > Fixed::ZERO);
        // An attack on a unit that has started to die ends (#1100: no new shot at it,
        // measured once); shots and beams already on their way still land on it.
        let gone: Vec<EntityId> = self
            .attack
            .iter()
            .filter(|(id, t)| !units.contains(*id) || alive(**t).is_none_or(|t| t.flags.contains(UnitFlags::DYING)))
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.attack.remove(id);
            if units.contains(id) {
                self.ended.push(id);
            }
        }
        let gone: Vec<EntityId> = self
            .mounts
            .iter()
            .filter(|(id, _)| !units.contains(*id))
            .map(|(id, _)| id)
            .collect();
        for id in gone {
            self.mounts.remove(id);
        }
        self.cannon_cycles.retain(|&(id, _), _| units.contains(id));
        self.shift_nodes.retain(|&(id, _), _| units.contains(id));

        self.fire_pulse_shots(tick, units, db, teams, shields, subsystems, &upgrades, specials, rng, events, &mut impact_rules);

        self.pd
            .step(tick, units, db, teams, &mut self.shots, specials, subsystems, &mut self.ammunition, &mut self.cannon_cycles, bounds, rng, events);

        // Shots in flight home on the target's current position.
        let mut flying = Vec::with_capacity(self.shots.len());
        for mut s in std::mem::take(&mut self.shots) {
            if s.flight.is_some() {
                let mut target = super::flight::valid(units, specials, db, s.target);
                if super::flight::stock(db.profile()) {
                    let hidden_target = self.screened(s.shooter, s.target)
                        && units.get(s.shooter).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
                    if target.is_none() || hidden_target {
                        s.target = EntityId::NONE;
                        target = None;
                    }
                }
                let aim = target.map_or(Vec3::ZERO, |t| s.aim_offset(db, t));
                match super::flight::fly(db, tick, &mut s, target, aim) {
                    super::flight::Fate::Gone => {}
                    super::flight::Fate::Flying => flying.push(s),
                    super::flight::Fate::Hit(impact) => {
                        let Some(t) = target else { continue };
                        let multiplier = if upgraded_at_hit && s.id > self.legacy_damage_through {
                            ordnance_damage_multiplier(units, &upgrades, s.shooter)
                        } else {
                            Fixed::ONE
                        };
                        if let Some(rule) = ImpactRule::for_hit(multiplier, s.location) {
                            impact_rules.push((events.len(), rule));
                        }
                        events.push(SimEvent::Hit {
                            target: s.target,
                            by: s.shooter,
                            weapon: s.weapon,
                            facing: projectile_facing(units, t, &s),
                            shield: Fixed::ZERO,
                            hull: s.damage * multiplier,
                            at: impact,
                        });
                    }
                }
                continue;
            }
            let Some(t) = alive(s.target) else { continue };
            // An Armada II family shot flies to the aim node it chose when it was made.
            let aim = s.aim_offset(db, t);
            let goal = Vec3 { x: t.pos.x + aim.x, y: t.pos.y + aim.y, z: t.pos.z + aim.z };
            let (dir, d) = flat(s.pos, goal);
            if d <= s.step {
                let face = projectile_facing(units, t, &s);
                let multiplier = if upgraded_at_hit && s.id > self.legacy_damage_through {
                    ordnance_damage_multiplier(units, &upgrades, s.shooter)
                } else {
                    Fixed::ONE
                };
                if let Some(rule) = ImpactRule::for_hit(multiplier, s.location) {
                    impact_rules.push((events.len(), rule));
                }
                events.push(SimEvent::Hit {
                    target: s.target,
                    by: s.shooter,
                    weapon: s.weapon,
                    facing: face,
                    shield: Fixed::ZERO,
                    hull: s.damage * multiplier,
                    at: goal,
                });
            } else {
                s.pos.x = s.pos.x + dir.0 * s.step;
                s.pos.z = s.pos.z + dir.1 * s.step;
                flying.push(s);
            }
        }
        self.shots = flying;
        if self.legacy_damage_through != 0 {
            self.restore_legacy_damage(Some(self.legacy_damage_through));
        }

        // Beams in flight, in the order they fired: one that no longer holds is dropped
        // (it never lands, even if its target comes back); one whose life ends lands now.
        // In some games a hiding nebula's screen or a planet across the beam cancels it.
        let needs_a_clear_line = BeamRules::of(db.profile()).needs_a_clear_line;
        // The planets that block a line of fire this tick (`fire_node`), found when first needed.
        let planets = std::cell::OnceCell::new();
        let planets = || planets.get_or_init(|| super::fire_node::Planets::of(db, units));
        let mut lasting = Vec::with_capacity(self.beams.len());
        for b in std::mem::take(&mut self.beams) {
            let Some((s, t)) = beam_holds(db, units, specials, &b) else { continue };
            if needs_a_clear_line && (self.screened(s.id, t.id) || planets().block(s.pos, t.pos, t.id)) {
                continue;
            }
            if b.ends > tick {
                lasting.push(b);
                continue;
            }
            // A bio pulse's beam that only shows ends without a hit.
            if db.weapon(b.weapon).is_some_and(|w| w.bio_pulse_shot && !super::effect_objects::ordnance_acts(w)) {
                continue;
            }
            let (start, end) = b.endpoints(s, t);
            let damage = if let Some(location) = b.a1_aim.and_then(|aim| aim.location) {
                impact_rules.push((events.len(), ImpactRule::A1Beam(location)));
                b.damage * upgrades.multiplier(s.owner, Effect::WeaponDamage)
            } else {
                // Armada II family: the team's upgrade scales the damage with its random part
                // when the beam lands, as for a projectile (read from the executable, static, for
                // projectiles; inferred for beams).
                let multiplier = if upgraded_at_hit { ordnance_damage_multiplier(units, &upgrades, b.shooter) } else { Fixed::ONE };
                if let Some(rule) = ImpactRule::for_hit(multiplier, b.location) {
                    impact_rules.push((events.len(), rule));
                }
                b.damage * multiplier
            };
            events.push(SimEvent::Hit {
                target: b.target,
                by: b.shooter,
                weapon: b.weapon,
                facing: shield_facing(t, if t.shields.facing_template.is_some() { s.pos } else { start }),
                shield: Fixed::ZERO,
                hull: damage,
                at: end,
            });
        }
        self.beams = lasting;

        // Visibility is computed after this tick's movement, using the same shared-vision rule
        // as WorldView (which then also leaves out `hidden = 1` units), and only once a mount
        // picks a target; it is then shared by the mounts that follow.
        // `invalidAsTarget = 1` units are never picked automatically (SIM-28); an explicit order is not refused (unmeasured).
        // Do not use last tick's view or explored fog.
        let mut visibility = None;
        let mut lists = crate::combat::target_lists::TargetLists::new(db, units, teams, perception, switches);
        for u in units.iter() {
            let Some(def) = db.unit(u.def) else { continue };
            let area_hazard = super::a1_area_cannon::is_area_hazard(db, def);
            // #2400: a unit without a behaviour controller, or one whose controller never fights
            // (trader, mine), fires nothing on its own (`controller`).
            let passive = !crate::controller::fights_on_its_own(db, def);
            if probes::probe_launchers_fire(db.profile()) && !passive && def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(probes::fires_by_itself)) {
                self.fire_probes(tick, db, units, u, def, teams, specials, rng, events);
            }
            if super::effect_objects::is_effect_object(db.profile(), def) {
                let seen = (!teams.players.is_empty() && self.object_asks_sight(tick, db, u, def)).then(|| {
                    let visibility = visibility.get_or_insert_with(|| {
                        crate::sensors::compute_memo(sight, units, Some(db), teams, specials, subsystems, tick, bounds).shared
                    });
                    visibility.iter().find(|(player, _)| *player == u.owner).map_or(&[][..], |(_, ids)| ids.as_slice())
                });
                let scene = crate::combat::effect_objects::Scene { derelicts, seen };
                for (i, volley) in self.object_volleys(tick, db, &mut lists, u, def, &scene, &planets, specials, rng) {
                    let Some(w) = db.weapon(def.hardpoints[i].weapon.key) else { continue };
                    let targets = match volley {
                        Volley::At(targets) => targets,
                        Volley::Point(at) => {
                            if w.ordnance_effect.as_ref().is_some_and(OrdnanceEffect::at_once) {
                                self.landings.push(Landed::new(u, w, Landing::At(at)));
                            }
                            events.push(SimEvent::Fired { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: Target::Point(at) });
                            continue;
                        }
                    };
                    let launch = Launch { tick, db, units, teams, shields, subsystems, upgrades: &upgrades, u, def, w, i, turret: None,
                        damage_factor: Fixed::ONE, enhancer: Fixed::ONE, chant: None };
                    for t in targets.into_iter().filter_map(|t| units.get(t)) {
                        // An object whose model names no node fires from its centre.
                        let asks = super::fire_node::Asks { planets: planets(), skip: None, range: w.range };
                        let muzzle = super::fire_node::choose(db, def, i, u, t, asks).unwrap_or(super::fire_node::Muzzle::Centre);
                        self.launch_if_it_acts(&launch, t, muzzle, specials, rng, events, &mut impact_rules);
                    }
                }
                continue;
            }
            if def.hardpoints.is_empty() || (def.class.0 == "u_ball_obj" && !area_hazard) {
                continue;
            }
            // A station under construction fires nothing and has no mounts yet; they are
            // made, with their initial reload, on the first tick it is complete
            // (stated by a player: stock stations shoot only once completed).
            if u.is_unfinished() {
                continue;
            }
            // SIM-35: a weapon is created with an initial reload, also when
            // its unit starts with weapons off. A unit's mounts are made the
            // first tick it is seen, the creation tick for all practical
            // purposes; ascending id keeps the draws stable.
            self.init_mounts(tick, db, u.id, def, rng);
            // LUA-32: green never fires at a target other than the ordered one; yellow only
            // after a recent enemy hit, or only at who is firing at it.
            let returns_fire_only = crate::alert::rules::a_wary_unit_returns_fire_only(db.profile());
            let point_order = self.attack_points.binary_search_by_key(&u.id, |row| row.0)
                .ok().map(|i| self.attack_points[i].1);
            let opportunity = match alerts.opportunity(u.id, tick, returns_fire_only) {
                _ if self.quiet.binary_search(&u.id).is_ok() => Opportunity::No,
                _ if specials.fights_on_orders_only(db, u.id) => Opportunity::No,
                Opportunity::Any if returns_fire_only && u.flags.contains(UnitFlags::CLOAKED) => Opportunity::Attackers,
                other => other,
            };
            // #1100: a dying unit fires nothing (read from the executable, static).
            if passive
                || u.flags.contains(UnitFlags::WEAPONS_OFF)
                || u.flags.contains(UnitFlags::DYING)
                || self.held.binary_search(&u.id).is_ok()
                || specials.stasis(u.id, tick)
                || specials.a2_held(u.id, crate::command::Subsystem::Weapons, tick)
            {
                alerts.clear_aim(u.id);
                continue;
            }
            // Armada I keeps one fire target a unit, and only while it could still pick it.
            if let Some(aim) = alerts.aim_of(u.id) {
                let keeps = units.get(aim).is_some_and(|t| {
                    t.hull[1] > Fixed::ZERO
                        && !t.flags.contains(UnitFlags::DYING)
                        && !self.screened(u.id, t.id)
                        && (!t.flags.contains(UnitFlags::CLOAKED) || teams.confirmed_ally(t.owner, u.owner))
                        && guns_reach(db, u, t)
                        && (self.attack.get(u.id) == Some(&t.id)
                            || self.guard_target(u.id) == Some(t.id)
                            || opportunity == Opportunity::Any
                            || opportunity == Opportunity::Attackers && self.fires_at(db, t, u, alerts))
                });
                if !keeps {
                    alerts.clear_aim(u.id);
                }
            }
            // The unit's best-scoring target, found once for all its mounts (see `pick`).
            let mut scored = None;
            let extra: Vec<_> = specials.fleet_extra_weapons(u.id, tick).collect();
            let weapons = def.hardpoints.iter().map(|hp| (hp.weapon.key, hp.arc))
                .chain(extra.into_iter().take(256usize.saturating_sub(def.hardpoints.len())).map(|weapon| (weapon, db.weapon(weapon).and_then(|w| w.arc))));
            for (i, (key, hardpoint_arc)) in weapons.enumerate() {
                let temporary = i >= def.hardpoints.len();
                let turret = def.turret_mounts.iter().find(|mount| usize::from(mount.slot) == i);
                let cooling = if temporary { !specials.fleet_extra_ready(u.id, key, tick) }
                    else { self.mounts.get(u.id).is_some_and(|m| m[i].ready > tick) };
                let Some(w) = db.weapon(key) else { continue };
                let sole = self.sole.binary_search_by_key(&u.id, |row| row.0).ok().map(|n| self.sole[n].1);
                if sole.is_some_and(|only| only != key) {
                    continue;
                }
                let sole = sole.is_some();
                let hardpoint_arc = hardpoint_arc.filter(|_| db.legacy_fire_arcs(def, w));
                if turret.is_none() && cooling {
                    continue;
                }
                if area_hazard && w.a1_area_cannon.is_none() {
                    continue;
                }
                let resupply = w.resupply_filter.is_some();
                let artillery = regular_artillery(w);
                if point_order.is_some() && !artillery && rules::a_point_order_silences_other_weapons(db.profile()) {
                    continue;
                }
                // Tools and specials do not fire as regular weapons.
                if (!resupply && !attacks_units(w)) || w.resource.is_some() || cease_fire && !w.fleet_policy.override_cease_fire {
                    continue;
                }
                if !resupply && teams.is_seat(u.owner) && let Some(tree) = normal_weapon_tree
                    && !*weapon_availability.entry((u.owner, key)).or_insert_with(|| {
                        if tree.entry(&w.odf).is_none() {
                            return true;
                        }
                        let race = factions.iter().find_map(|(owner, race)| (*owner == u.owner).then_some(race.as_str())).unwrap_or("");
                        let owned = crate::tech::Owned::with_diplomacy(db, units, teams, u.owner, race);
                        tree.availability(&w.odf, &owned).is_available()
                    })
                {
                    continue;
                }
                if resupply && db.tech_tree().is_some_and(|tree| tree.entry(&w.odf).is_some())
                    && !crate::specials::a1::researched_in_world(db, units, teams, u, w)
                { continue; }
                if tick < START_HOLD_TICKS && db.weapon_features(w).start_fire_hold {
                    continue;
                }
                // SIM-73 `weapon_cloak_fire` (off in every profile): from a cloak only `cloakEnable` weapons fire.
                if db.weapon_features(w).weapon_cloak_fire && u.flags.contains(UnitFlags::CLOAKED) && !super::hit_roll::fires_from_cloak(w) {
                    continue;
                }
                let affordable = self.ammunition.affordable(u, def, w.ammunition_cost);
                if affordable == 0 { continue; }
                // Its place in its numbered delay cycle; a granted weapon keeps its own with its grant.
                let progress = if temporary { specials.granted_cycle(u.id, key) } else { self.cannon_cycles.get(&(u.id, i as u8)).copied() };
                let cycle_reset = progress.and_then(|p| p.reset_at).is_some_and(|reset| tick >= reset);
                use sta_content::stock_special::Aura;
                let (damage_factor, range_factor) = specials.auras(db, units, tick, u, teams)
                    .find_map(|aura| match aura {
                        Aura::Weapons { damage, range } => Some((
                            if AURA_DAMAGE_CLASSES.contains(&w.class.0.as_str()) { damage } else { Fixed::ONE },
                            range,
                        )),
                        _ => None,
                    }).unwrap_or((Fixed::ONE, Fixed::ONE));
                // The aura keeps a negative `rangeFactor` for Roots' hit roll (`hit_roll::misses`); the
                // reach never shrinks below nothing. How the original uses a negative factor for reach is
                // not traced: STA64's choice.
                let (range_factor, enhancer) = (range_factor.max(Fixed::ZERO), range_factor);
                if temporary && let Some(area) = w.area_volley {
                    // The carrier triggers a granted weapon on every tick, in a fight or not (measured in Roots with a
                    // regeneration; for the area launchers inferred). They ask for no target and search around it.
                    if super::effect_objects::worth_firing(w) {
                        // Its search asks the weapon's own range, the aura's factor included (read from the executable, static).
                        self.fire_granted_area(area, w.range * range_factor, &Launch { tick, db, units, teams, shields, subsystems, upgrades: &upgrades, u, def, w, i, turret: None,
                            damage_factor, enhancer, chant: specials.a2_chant(db, u.id, tick) },
                            affordable, progress, &planets, specials, rng, events, &mut impact_rules);
                    }
                    continue;
                }
                let mut arc = ArcGate::for_unit_mount(db, def, w, hardpoint_arc);
                if let Some(mount) = turret {
                    arc = arc.with_traverse(mount.yaw_limits, mount.pitch_limits);
                }
                // `HardpointShift`: the node fired from last, forgotten once the cannon cycle resets.
                let shift = w.fleet_policy.shift_hardpoint;
                if self.shift_nodes.get(&(u.id, i as u8)).is_some_and(|&(weapon, _)| weapon != w.key) {
                    self.shift_nodes.remove(&(u.id, i as u8));
                }
                let skip = self.shift_nodes.get(&(u.id, i as u8)).map(|&(_, node)| node).filter(|_| shift && !cycle_reset);
                // The node a shot at `t` leaves from; `None`: no usable node, no shot (`fire_node`).
                // `validTargets` is part of the same test.
                let fires_from = |t: &Entity| super::hit_roll::valid_target(db, w, t)
                    .then(|| super::fire_node::choose(db, def, i, u, t, super::fire_node::Asks { planets: planets(), skip, range: w.range * range_factor })).flatten();
                let a1_area = w.a1_area_cannon.filter(|_| super::a1_area_cannon::area_cannons_search_the_grid(db.profile()));
                // Armada I asks the nodes for the reach, except of an area cannon: it goes off at a target its unit
                // reaches and asks them for each target it finds.
                let nodes_reach = super::fire_node::nodes_ask_the_reach(db, def);
                let reaches = |t: &Entity, range| nodes_reach && a1_area.is_none() || in_fire_reach(db, u, t, range);
                let hits = |t: &Entity| reaches(t, w.range * range_factor)
                    && if a1_area.is_some() { super::hit_roll::valid_target(db, w, t) } else { fires_from(t).is_some() };
                let masked = db.weapon_features(w).weapon_target_masks.then_some(w);
                let trigger = opportunity != Opportunity::No || self.ordered_target(u.id, opportunity).is_some() || self.guard_target(u.id).is_some();
                let rogue = specials.rogue(u.id, tick);
                let cannon_search = !resupply && trigger && w.cannon_targets.is_some();
                let point_aim = point_order.filter(|_| artillery);
                let needs_sight = point_aim.is_some() || !resupply && trigger && (!rogue || cannon_search);
                // No fog for a craft of no team that fights: it sees what anybody sees (read from the executable,
                // static; Armada II family).
                let fogged = teams.is_seat(u.owner) || !teams.fights_for_itself(u);
                let seen = (needs_sight && fogged && !teams.players.is_empty()).then(|| {
                    let visibility = visibility.get_or_insert_with(|| {
                        crate::sensors::compute_memo(sight, units, Some(db), teams, specials, subsystems, tick, bounds).shared
                    });
                    visibility.iter().find(|(player, _)| *player == u.owner).map_or(&[][..], |(_, ids)| ids.as_slice())
                });
                let target = if point_aim.is_some() {
                    None
                } else if sole {
                    // The missile controller fires its regular detonator at the order's target
                    // alone, once the bounding-sphere gap is below the range (`orders::missile_detonator`).
                    self.attack_of(u.id).and_then(|id| units.get(id)).filter(|target|
                        target.hull[0] > Fixed::ZERO && !target.flags.contains(UnitFlags::DYING)
                            && sphere_gap(db, u, target) < w.range
                            && arc.allows(u, target.pos))
                } else if resupply {
                    self.ammunition.marker_target(u.id, i as u8).and_then(|target| units.get(target))
                        .filter(|target| flat(u.pos, target.pos).1 <= w.range && arc.allows(u, target.pos))
                } else if rogue {
                    self.attack_of(u.id).and_then(|id| units.get(id)).filter(|target|
                        target.hull[0] > Fixed::ZERO && !self.screened(u.id, target.id)
                            && reaches(target, w.range)
                            && arc.allows(u, target.pos))
                } else if trigger {
                    let primary_only = arc.custom.is_some() && w.cannon_targets.is_some_and(|rule| rule.primary);
                    self.pick(db, u, w.range * range_factor, arc, &hits, &mut lists, seen, derelicts, (opportunity, alerts), masked, primary_only, &mut scored)
                } else {
                    None
                };
                // The target the unit sets its weapons on, in reach of this one or not (the trigger of the originals is
                // the craft's; read from the executable, static).
                let set_on = (w.shot_bank.is_some() || w.force_audio_visual).then(|| target.map(|t| t.id).or_else(|| {
                    self.ordered_target(u.id, opportunity).filter(|&id| trigger && units.get(id).is_some_and(|t| guns_reach(db, u, t)))
                        .or_else(|| scored.and_then(|(_, best)| best)).or_else(|| alerts.aim_of(u.id))
                })).flatten();
                // Asked before anything silences the weapon. Not for a granted weapon, which has no mount.
                let spaced = match w.shot_bank.filter(|_| !temporary) {
                    Some(bank) => {
                        let whole_seconds = rules::a_bank_counts_whole_seconds(db.profile());
                        // The team's upgrade counts where the cut is made, never the crew (read from the executables, static).
                        let delay = if whole_seconds && !w.ignore_shot_delay_effects { scaled(w.refire, upgrades.multiplier(u.owner, Effect::WeaponReload)) } else { w.refire };
                        self.keep_bank(tick, u.id, def.hardpoints.len(), i, set_on, &|id| units.contains(id), bank.cap(delay, whole_seconds))
                    }
                    None => true,
                };
                if let Some(mount) = turret && !self.aim_turret(u, mount, target) {
                    continue;
                }
                if cooling || !spaced {
                    continue;
                }
                // Short of the shot's special energy the mount stays silent and its order stands, before any search
                // or random draw (measured in Fleet Operations 4 and Roots; the order of the tests read from the hook, static).
                let shot_energy = if crate::combat::rules::shots_cost_energy(db.profile()) { w.shot_energy } else { Fixed::ZERO };
                if shot_energy > Fixed::ZERO && specials.energy_left(u.id, def) < shot_energy {
                    continue;
                }
                let spread = if let Some(rule) = a1_area {
                    if target.is_none() && !area_hazard {
                        continue;
                    }
                    let grid = a1_area_grid.get_or_insert_with(|| super::a1_area_cannon::A1AreaGrid::new(units, db, bounds, teams, perception));
                    grid.targets(u, rule, w.range * range_factor, specials.holographic_team(u.id, tick), affordable,
                        |target| arc.allows(u, target.pos))
                } else if cannon_search {
                    // As if on search and destroy: a cannon still hits a derelict beside its target (TODO `docs/todo/combat-auto-targets.md`).
                    self.cannon_targets(tick, db, &mut lists, u, w, (!temporary).then_some(i as u8), arc, target, &|t| fires_from(t).is_some(), derelicts.searching(), seen,
                        &|id| matches!(specials.cloak_state(id), Some(CloakState::Engaging(_) | CloakState::Disengaging(_))), w.range * range_factor, affordable, rng)
                } else {
                    Vec::new()
                };
                // A target no node can fire at gets no shot (artillery fires at a point).
                let mut targets = spread.into_iter().chain(target.filter(|_| !cannon_search && a1_area.is_none()))
                    .filter_map(|t| Some((t, if artillery {
                        // The target is an object, so its class is asked; an ordered point has none.
                        super::hit_roll::valid_target(db, w, t).then_some(super::fire_node::Muzzle::Centre)?
                    } else {
                        // It fires at a point, the target's middle (its position here, the sphere's centre in the original),
                        // and only into ground in sight. A resupply weapon asks no sight, nor does a pass run for it.
                        let blind = trigger && !resupply && w.base.targets.location == Some(true) && rules::large_objects_are_seen_by_their_edge(db.profile())
                            && !teams.players.is_empty() && !sight.covers(u.owner, t.pos);
                        fires_from(t).filter(|_| !blind)?
                    })));
                let first = targets.next();
                let impact = if artillery {
                    point_aim.or_else(|| first.map(|(target, _)| target.pos)).filter(|&at| {
                        (teams.players.is_empty() || sight.covers(u.owner, at))
                            && (nodes_reach || flat(u.pos, at).1 <= w.range * range_factor)
                            && if point_aim.is_some() { arc.allows_point(u, at) } else { arc.allows(u, at) }
                    }).and_then(|at| Some((at, super::fire_node::choose_for_point(db, def, i, u, at, w.range * range_factor)?)))
                } else {
                    None
                };
                // `alwaysDeductValues`: a volley that finds nobody still pays its energy and reloads. The weapon goes
                // off only with a target in hand, as an idle ship does not trigger it (the key read from the hooks, static).
                let empty_volley = cannon_search && w.always_deduct_values && target.is_some();
                // `forceAudioVisual`: a fire cycle that makes no shot is heard and seen all the same, on every update, for
                // nothing makes it reload. One whose own target no node can fire at is broken off in silence (read from the
                // hooks, static).
                if w.force_audio_visual && cannon_search && first.is_none()
                    && if w.cannon_targets.is_some_and(|rule| rule.primary) { target.is_some() } else { set_on.is_some() }
                {
                    events.push(SimEvent::EmptyFireCycle { shooter: u.id, weapon: w.key });
                }
                if impact.is_none() && (artillery || first.is_none() && a1_area.is_none() && !empty_volley) {
                    continue;
                }
                // Once per volley, whatever the number of targets.
                if shot_energy != Fixed::ZERO {
                    specials.pay_energy(u.id, def, shot_energy);
                }
                // A second mount does not move it, except onto the ordered target.
                if let Some((t, _)) = first
                    && !resupply && rules::a_unit_remembers_its_fire_target(db.profile()) && !area_hazard && (alerts.aim_of(u.id).is_none() || self.attack.get(u.id) == Some(&t.id) || self.guard_target(u.id) == Some(t.id))
                {
                    alerts.set_aim(u.id, t.id);
                }
                let chant = specials.a2_chant(db, u.id, tick);
                let launch = Launch { tick, db, units, teams, shields, subsystems, upgrades: &upgrades, u, def, w, i, turret, damage_factor, enhancer, chant };
                self.start_reload(&launch, temporary, progress, specials, rng, events);
                if a1_area.is_some() && first.is_none() && !area_hazard {
                    // It has gone off with nobody in reach of its nodes: it is heard all the same.
                    events.push(SimEvent::WeaponFireSound { shooter: u.id, weapon: w.key });
                }
                if let Some((at, muzzle)) = impact {
                    if self.ammunition.spend(u, def, w.ammunition_cost) {
                        let id = crate::specials::follows_artillery(db.profile()).then(|| {
                            self.next_shot += 1;
                            self.next_shot
                        });
                        specials.launch_stock_artillery(tick, u, muzzle.at(u), w, at, id);
                        events.push(SimEvent::Fired { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: Target::Point(at) });
                        events.extend(SimEvent::node_of_a_shot_at_a_point(u.id, w.key, i as u8, muzzle.index()));
                    }
                    continue;
                }
                for (t, muzzle) in first.into_iter().chain(targets) {
                    if !self.ammunition.spend(u, def, w.ammunition_cost) { break; }
                    if shift && let Some(node) = muzzle.index() {
                        self.shift_nodes.insert((u.id, i as u8), (w.key, node));
                    }
                    self.launch(&launch, t, muzzle, specials, rng, events, &mut impact_rules);
                }
            }
        }
        impact_rules
    }
}

/// Whether the crew's and the upgrade's factor on a reload are multiplied before the ticks are rounded; else each
/// rounds by itself.
fn crew_and_upgrade_round_once(profile: Profile) -> bool {
    match profile {
        // Kept from before; no evidence written down for any original.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

/// What the shots of one volley share.
pub(super) struct Launch<'a> {
    pub tick: u64,
    pub db: &'a ContentDb,
    pub units: &'a Entities,
    pub teams: crate::relations::Diplomacy<'a>,
    pub shields: &'a crate::nebula::NebulaShields,
    pub subsystems: &'a Subsystems,
    pub upgrades: &'a ShipUpgrades,
    pub u: &'a Entity,
    pub def: &'a sta_content::UnitDef,
    pub w: &'a WeaponDef,
    /// The hardpoint.
    pub i: usize,
    pub turret: Option<&'a sta_content::def::TurretMount>,
    /// The aura's factor on the damage, and its factor on the hit roll.
    pub damage_factor: Fixed,
    pub enhancer: Fixed,
    pub chant: Option<sta_content::A2Effect>,
}

/// One of the two shots of a bio pulse ([`sta_content::bio_pulse`]), to fire in this tick's weapon step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PulseShot {
    pub shooter: EntityId,
    pub target: EntityId,
    pub weapon: ContentKey,
    /// The mount of the shooter it leaves from.
    pub mount: usize,
}

impl Weapons {
    /// Fires `shot` in this tick's [`Weapons::step`]: nothing waits for the next tick.
    pub(crate) fn queue_pulse_shot(&mut self, shot: PulseShot) {
        self.pulse_shots.push(shot);
    }

    /// The beams `shooter` fired for a bio pulse end, without their hit.
    pub(crate) fn end_pulse_beams(&mut self, db: &ContentDb, shooter: EntityId) {
        self.beams.retain(|b| b.shooter != shooter || !db.weapon(b.weapon).is_some_and(|w| w.bio_pulse_shot));
    }

    #[allow(clippy::too_many_arguments)]
    fn fire_pulse_shots(&mut self, tick: u64, units: &Entities, db: &ContentDb, teams: crate::relations::Diplomacy<'_>, shields: &crate::nebula::NebulaShields,
        subsystems: &Subsystems, upgrades: &ShipUpgrades, specials: &Specials, rng: &mut Rng, events: &mut Vec<SimEvent>,
        impact_rules: &mut Vec<(usize, super::damage::ImpactRule)>)
    {
        for shot in std::mem::take(&mut self.pulse_shots) {
            let (Some(u), Some(t), Some(w)) = (units.get(shot.shooter), units.get(shot.target), db.weapon(shot.weapon)) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            let planets = super::fire_node::Planets::of(db, units);
            let asks = super::fire_node::Asks { planets: &planets, skip: None, range: w.range };
            let muzzle = super::fire_node::choose(db, def, shot.mount, u, t, asks).unwrap_or(super::fire_node::Muzzle::Centre);
            let launch = Launch { tick, db, units, teams, shields, subsystems, upgrades, u, def, w, i: shot.mount, turret: None,
                damage_factor: Fixed::ONE, enhancer: Fixed::ONE, chant: None };
            // Also one that does nothing flies, and a beam stands for its time.
            self.launch(&launch, t, muzzle, specials, rng, events, impact_rules);
        }
    }

    /// The weapon of `volley` has gone off: it waits its `shotDelay`, or the next delay of its numbered cycle, by the
    /// crew's and the upgrades' factors. `progress`: its place in that cycle before.
    #[allow(clippy::too_many_arguments)]
    fn start_reload(&mut self, volley: &Launch<'_>, granted: bool, progress: Option<CannonProgress>, specials: &mut Specials,
        rng: &mut Rng, events: &mut Vec<SimEvent>)
    {
        let &Launch { tick, db, upgrades, u, def, w, i, chant, .. } = volley;
        let crew = self.crew_factor(db, w, u.id);
        // `ignoreShotDelayEffects` (Evolution and Roots) drops the team modifier and
        // the hyper factor on every weapon class and keeps the crew factor (read from
        // the hooks, static).
        let upgrade = if w.ignore_shot_delay_effects { Fixed::ONE } else { upgrades.multiplier(u.owner, Effect::WeaponReload) };
        let timing = db.weapon_features(w).weapon_shot_timing;
        let cannon = fleet_ops_cycle(db, w);
        let mut progress = progress.unwrap_or_default();
        let mut reload = if let Some(cycle) = cannon {
            let jitter = !w.ignore_shot_delay_effects;
            let factor = crew * upgrade;
            if w.fleet_policy.shift_hardpoint && progress.reset_at.is_some_and(|reset| tick >= reset) {
                self.shift_nodes.remove(&(u.id, i as u8));
                events.push(SimEvent::CannonMuzzleReset {
                    shooter: u.id, weapon: w.key, hardpoint: i as u8,
                });
            }
            progress.shot(tick, cycle, jitter, factor, rng)
        } else if upgrade != Fixed::ONE && crew_and_upgrade_round_once(db.profile()) {
            shot_reload(timing, w, crew * upgrade, rng)
        } else {
            let base = shot_reload(timing, w, Fixed::ONE, rng);
            let crew_adjusted = if crew == Fixed::ONE { base } else { scaled(base, crew).max(1) };
            if upgrade == Fixed::ONE { crew_adjusted } else { scaled(crew_adjusted, upgrade).max(1) }
        };
        if let Some(sta_content::A2Effect::DeathChant { fire, .. }) = chant
            && !w.ignore_shot_delay_effects
            && fire > Fixed::ZERO && fire != Fixed::ONE
        {
            reload = scaled(reload, Fixed::ONE / fire).max(1);
        }
        let from = match w.shot_bank.filter(|_| !granted) {
            Some(bank) => {
                // The interval runs on the owner's timed effect, as the reload does.
                let gap = match chant {
                    Some(sta_content::A2Effect::DeathChant { fire, .. }) if !w.ignore_shot_delay_effects && fire > Fixed::ZERO => {
                        scaled(bank.interval, Fixed::ONE / fire)
                    }
                    _ => bank.interval,
                };
                self.spend_banked_shot(tick, u.id, i, gap)
            }
            None => tick,
        };
        let ready = from.saturating_add(reload);
        if let Some(cycle) = cannon {
            progress.reset_at = (cycle.ready_idle_reset > 0).then(|| ready.saturating_add(cycle.ready_idle_reset - 1));
        }
        if granted {
            specials.fleet_cool_extra(u.id, w.key, ready);
            if cannon.is_some() {
                specials.set_granted_cycle(u.id, w.key, progress);
            }
        } else {
            self.set_mount_ready(u.id, def.hardpoints.len(), i, ready);
            if cannon.is_some() {
                self.cannon_cycles.insert((u.id, i as u8), progress);
            }
        }
    }

    /// A granted area launcher goes off: it pays first, then searches around its carrier as one of an effect object
    /// does (`effect_objects`).
    #[allow(clippy::too_many_arguments)]
    fn fire_granted_area<'p>(&mut self, area: sta_content::def::AreaVolley, range: Fixed, volley: &Launch<'_>, affordable: usize, progress: Option<CannonProgress>,
        planets: &dyn Fn() -> &'p super::fire_node::Planets, specials: &mut Specials, rng: &mut Rng, events: &mut Vec<SimEvent>,
        impact_rules: &mut Vec<(usize, super::damage::ImpactRule)>)
    {
        let &Launch { db, units, teams, u, def, w, i, .. } = volley;
        if w.shot_energy > Fixed::ZERO && specials.energy_left(u.id, def) < w.shot_energy {
            return;
        }
        if w.shot_energy != Fixed::ZERO {
            specials.pay_energy(u.id, def, w.shot_energy);
        }
        self.start_reload(volley, true, progress, specials, rng, events);
        let targets = match self.area_volley(db, units, u, w, area, range, teams, planets, specials, rng) {
            None => return,
            Some(Volley::At(targets)) => targets,
            Some(Volley::Point(at)) => {
                if self.ammunition.spend(u, def, w.ammunition_cost) {
                    if w.ordnance_effect.as_ref().is_some_and(OrdnanceEffect::at_once) {
                        self.landings.push(Landed::new(u, w, Landing::At(at)));
                    }
                    events.push(SimEvent::Fired { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: Target::Point(at) });
                }
                return;
            }
        };
        for t in targets.into_iter().take(affordable).filter_map(|t| units.get(t)) {
            let asks = super::fire_node::Asks { planets: planets(), skip: None, range };
            let Some(muzzle) = super::fire_node::choose(db, def, i, u, t, asks) else { continue };
            if !self.ammunition.spend(u, def, w.ammunition_cost) { break; }
            self.launch_if_it_acts(volley, t, muzzle, specials, rng, events, impact_rules);
        }
    }

    /// [`Self::launch`], but a shot that only gains its energy is just shown: a hit would count as an attack.
    #[allow(clippy::too_many_arguments)]
    fn launch_if_it_acts(&mut self, volley: &Launch<'_>, t: &Entity, muzzle: super::fire_node::Muzzle, specials: &mut Specials, rng: &mut Rng,
        events: &mut Vec<SimEvent>, impact_rules: &mut Vec<(usize, super::damage::ImpactRule)>)
    {
        if super::effect_objects::ordnance_acts(volley.w) {
            self.launch(volley, t, muzzle, specials, rng, events, impact_rules);
        } else {
            events.push(SimEvent::Fired { shooter: volley.u.id, weapon: volley.w.key, hardpoint: volley.i as u8, target: Target::Entity(t.id) });
        }
    }

    /// One shot of a volley at `t`, leaving from `muzzle`: the hit roll, the hit location, and the projectile, beam or
    /// hit it becomes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn launch(&mut self, volley: &Launch<'_>, t: &Entity, muzzle: super::fire_node::Muzzle, specials: &Specials,
        rng: &mut Rng, events: &mut Vec<SimEvent>, impact_rules: &mut Vec<(usize, super::damage::ImpactRule)>)
    {
        use super::damage::ImpactRule;

        let &Launch { tick, db, units, teams, shields, subsystems, upgrades, u, def, w, i, turret, damage_factor, enhancer, chant } = volley;
        let upgraded_at_hit = ShotDamage::of(db.profile()) == ShotDamage::UpgradedAtHit;
        events.push(SimEvent::Fired {
            shooter: u.id,
            weapon: w.key,
            hardpoint: i as u8,
            target: Target::Entity(t.id),
        });
        let misses = |rng: &mut Rng| super::hit_roll::shot_misses(db, specials, units, teams, subsystems, tick, u, w, t, enhancer, rng);
        // Most ordnance with an effect of its own acts at its target in its first update: it does not fly, hits nothing
        // and does no damage of its own; the others fly on to their hit ([`crate::Sim::land_hit_effects`]) (read from the
        // executables, static). A `cannonimp` asks the hit roll for it except at a stored point (read from the hooks,
        // static). A moon or a wreck a cannon finds for its energy is a target like any other.
        if w.ordnance_effect.as_ref().is_some_and(OrdnanceEffect::at_once) {
            if !super::hit_roll::special_rolls(db, w) || !misses(rng) {
                self.landings.push(Landed::new(u, w, Landing::On(t.id)));
            } else {
                // The special's shot missed: nothing lands, and the drawing is told as for any other shot.
                events.push(SimEvent::ShotMissed { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id });
            }
            return;
        }
        if crate::combat::cannon_targets::spares(db, w, t) {
            return;
        }
        // SIM-73, both off by default: the hit roll (one draw, only for a
        // target that can be missed) and the target's own damage row.
        // A chant does not change the hit roll (`HitModifier` has no effect in any game,
        // read from the executable, static).
        let features = db.weapon_features(w);
        let shot_nodes = |aim: Option<u16>| (muzzle.index().is_some() || aim.is_some()).then_some(SimEvent::ShotNodes {
            shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id, firing: muzzle.index(), aim,
        });
        // An area launcher's update asks no hit roll, whatever ordnance it fires, nor does a bio pulse for its two shots
        // (read from the executables, static).
        if !w.area_launcher && !w.bio_pulse_shot && misses(rng) {
            // A miss fires and does no damage: no shot is flown and no `Hit` is sent. The drawing is told, so the shot
            // flies past its target and not into it.
            events.extend(shot_nodes(None));
            events.push(SimEvent::ShotMissed { shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id });
            return;
        }
        // `ShotDamage::UpgradedAtHit`: a craft's shot at a craft or station rolls its hit location
        // now and carries it to the hit (static executable; `casualty::roll_at_fire`).
        // The firing node is the one the shot leaves from (`fire_node`), and the shot
        // aims at the rolled location's node nearest that (with no shooting craft,
        // nearest the target's centre).
        let rolled = (upgraded_at_hit && features.crew_loss_on_hit
            && matches!(t.kind, EntityKind::Craft | EntityKind::Station))
            .then(|| db.unit(t.def)).flatten()
            .map(|victim| {
                let firing = matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    .then(|| muzzle.at(u));
                let row = subsystems.get(t.id).unwrap_or_default();
                let at = super::casualty::roll_at_fire(db, Some(crate::system_holds::SystemHolds { specials, shields, now: tick }), firing, t, victim, &row, rng);
                (at, super::casualty::aim_node(victim, at, t, firing.unwrap_or(t.pos)))
            });
        let aim = rolled.map(|(at, _)| at);
        if let Some(at) = aim {
            events.push(SimEvent::HitLocationRolled {
                shooter: u.id, weapon: w.key, hardpoint: i as u8, target: t.id, location: at.index(),
            });
        }
        events.extend(shot_nodes(rolled.and_then(|(_, node)| node)));
        let base_damage = if features.weapon_target_damage { super::hit_roll::damage_for(db, w, t) } else { w.damage };
        let team_damage = if upgraded_at_hit && (w.kind == WeaponKind::Projectile || lands_at_end(db.profile(), features, w)) {
            Fixed::ONE
        } else {
            upgrades.multiplier(u.owner, Effect::WeaponDamage)
        };
        let damage = base_damage * team_damage * damage_factor;
        let damage = match chant {
            Some(sta_content::A2Effect::DeathChant { damage: factor, .. }) => damage * factor,
            _ => damage,
        };
        if w.kind == WeaponKind::Projectile {
            self.next_shot += 1;
            let step = w.shot_speed / Fixed::from_int(TICK_HZ as i32);
            let pose = turret.and_then(|mount| self.turret_angles.get(&(u.id, mount.slot)).copied());
            let native = super::muzzle::native(def, i, u.pos, u.heading, pose)
                .map(|at| (at, turret.is_some()));
            let (pos, flight) = super::flight::launch(db, w, u, i, t, tick, native, muzzle);
            self.shots.push(Shot {
                id: self.next_shot,
                shooter: u.id,
                weapon: w.key,
                target: t.id,
                pos,
                step,
                damage,
                flight,
                location: aim,
                aim_node: rolled.and_then(|(_, node)| node),
            });
        } else if lands_at_end(db.profile(), features, w) {
            let (damage, a1_aim) = if BeamRules::of(db.profile()).rolled_at_its_start {
                let victim_def = db.unit(t.def);
                let rolled = victim_def.filter(|def| features.crew_loss_on_hit && super::damage::a1_health(t, def, db));
                let (damage, location) = if let Some(victim_def) = rolled {
                    let damage = super::casualty::varied(base_damage, w.damage_variance, rng) * damage_factor;
                    let location = super::casualty::a1_locate(t, victim_def, &subsystems.get(t.id).unwrap_or_default(), rng);
                    (damage, Some(location))
                } else {
                    (damage, None)
                };
                let source = muzzle.index().and_then(|n| def.hit_hardpoints.firing_nodes(i, def.hardpoints.len()).get(usize::from(n)).copied());
                (damage, super::a1_beam::BeamAim::new(u, i, source.unwrap_or(Vec3::ZERO), t, victim_def, location))
            } else {
                (damage, None)
            };
            self.beams.push(Beam {
                shooter: u.id,
                weapon: w.key,
                target: t.id,
                ends: tick.saturating_add(w.duration),
                damage,
                range: w.range,
                a1_aim,
                location: aim,
            });
        } else {
            let face = shield_facing(t, u.pos);
            let multiplier = if upgraded_at_hit { team_damage } else { Fixed::ONE };
            if let Some(rule) = ImpactRule::for_hit(multiplier, aim) {
                impact_rules.push((events.len(), rule));
            }
            events.push(SimEvent::Hit {
                target: t.id,
                by: u.id,
                weapon: w.key,
                facing: face,
                shield: Fixed::ZERO,
                hull: damage,
                at: t.pos,
            });
        }
    }
}
