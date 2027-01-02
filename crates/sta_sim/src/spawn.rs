//! Entities into and out of the world (SIM-01): the map at tick 0, and the
//! spawn and kill edits of the bench and missions.
//!
//! - [`Sim::from_setup`] spawns the map's `objects` in map order, resolving
//!   ODF names through the setup's [`ContentDb`]. Names that are not a unit
//!   definition are skipped with a [`Warning`], the same way on every peer.
//! - Start positions spawn nothing yet: what a seat starts with (a starbase,
//!   construction ships) depends on race and game options no package defines
//!   yet. They and the regions are kept for the systems that use them.
//! - `scenery` is never read.
//! - Every spawn emits [`SimEvent::Spawned`] and every removal
//!   [`SimEvent::Destroyed`], with the next step's output.

use std::sync::Arc;

use sta_content::{ContentDb, Region, StartPos, Warning};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use crate::command::{Edit, Subsystem};
use crate::production::rules::LostJobs;
use crate::setup::GameSetup;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, NEUTRAL};
use crate::{Removal, Sim, SimEvent};

impl Sim {
    /// [`Sim::from_setup`], with the map objects it skipped.
    pub fn from_setup_with_warnings(s: &GameSetup) -> (Sim, Vec<Warning>) {
        Self::spawn_setup(s, &[])
    }

    /// The entity [`Sim::from_setup`] made of each entry of the map's `objects`, `None` where it made
    /// none. Empty in a sim restored from a snapshot; an entity may be gone by the time it is read.
    pub fn map_objects(&self) -> &[Option<EntityId>] {
        &self.map_objects
    }

    pub(crate) fn spawn_setup(s: &GameSetup, replaced_seats: &[PlayerId]) -> (Sim, Vec<Warning>) {
        let mut sim = Sim::new(s.seed);
        let mut players: Vec<_> = s.players.iter().map(|p| (p.id, p.team)).collect();
        players.sort();
        players.dedup_by_key(|p| p.0);
        sim.players = players;
        if let Some(extra) = s.content.extra_resources() {
            let mode = s.options.starting_resources.counted(s.content.profile());
            for seat in &s.players {
                sim.economy.extra.insert(seat.id, extra.start(&seat.race, mode));
            }
            sim.economy.extra_free = mode == sta_content::StartingResources::Unlimited;
        }
        sim.appearance_factions = s.players.iter().filter_map(|p| {
            let name = p.race.trim().to_ascii_lowercase();
            (!name.is_empty()).then_some((p.id, name))
        }).collect();
        sim.appearance_factions.sort_by_key(|p| p.0);
        sim.appearance_factions.dedup_by_key(|p| p.0);
        sim.ai_seats = s
            .players
            .iter()
            .filter(|p| matches!(p.control, crate::setup::Control::Ai(_) | crate::setup::Control::RemoteAi(_)))
            .map(|p| p.id)
            .collect();
        sim.ai_seats.sort();
        sim.ai_seats.dedup();
        sim.idle_seats = s.players.iter().filter(|p| p.control == crate::setup::Control::Idle).map(|p| p.id).collect();
        sim.idle_seats.sort();
        sim.idle_seats.dedup();
        sim.directors_cut = s.options.directors_cut && s.content.profile() == sta_content::Profile::Sta1Classic;
        sim.match_warp_off = !s.options.allow_warp && crate::setup::GameOptions::warp_option_counts(&s.content);
        sim.match_switches = crate::match_switches::MatchSwitches::of(&s.options, &s.content);
        sim.map_depth = s.options.map_depth_counted(&s.content);
        let (ai_build_time, ai_cost) = crate::ai_handicap::rows(s);
        sim.production.set_ai_build_time(ai_build_time);
        sim.economy.set_ai_cost(ai_cost);
        sim.economy.set_unit_cost(crate::ai_handicap::unit_cost(&s.content, &s.options));
        sim.production.set_build_time(Some(&s.content), s.options.build_time_counted(&s.content));
        sim.economy.set_mining_difficulty(crate::economy::mining_difficulty(s));
        sim.subsystems.set_difficulty(crate::combat::difficulty::rows(s));
        sim.content = Some(Arc::clone(&s.content));
        sim.objectives = crate::victory::Objectives::of(s);
        sim.automatic_specials = crate::specials::automatic::Teams::from_setup(s);
        sim.starts = s.map.starts.clone();
        sim.regions = s.map.regions.clone();
        sim.belts = crate::belts::Belts::of_map(&s.map.belt_paths, &s.map.belts, &sim.regions);
        sim.bounds = Some(s.map.bounds);
        let ambient_ferengi = !sim.players.is_empty()
            && (s.map.mission.is_none() || s.content.profile() == sta_content::Profile::Sta2Classic);
        sim.ferengi.enable_spawning(&s.content, ambient_ferengi);
        sim.scripted_mission = s.map.mission.is_some();
        sim.ai_levels = crate::ai_handicap::levels(s);

        let (confinement, mut warnings) = crate::boundary::state::Confinement::prepare(Some(&s.content), sim.bounds);
        sim.confinement = confinement;
        let mut placed = Vec::with_capacity(s.map.objects.len());
        for (index, o) in s.map.objects.iter().enumerate() {
            let Some(key) = s
                .content
                .key(&o.odf)
                .filter(|&k| s.content.unit(k).is_some_and(|d| d.a1_officer_upgrade_gain.is_none() && d.squadron.is_none()))
            else {
                warnings.push(Warning::new(
                    &o.odf,
                    format!("{}: not a unit definition; not spawned", s.map.name),
                ));
                placed.push(None);
                continue;
            };
            let owner = o.owner.map_or(NEUTRAL, PlayerId);
            if replaced_seats.contains(&owner) && s.content.unit(key).is_some_and(crate::start::fleet_def) {
                // Keep the map index stable for links between later objects.
                placed.push(None);
                continue;
            }
            let key = sim.owner_class(&s.content, key, owner);
            let id = sim
                .spawn_unqueued_def(key, owner, o.pos, o.heading)
                .expect("key resolved to a unit");
            sim.confinement.map_loaded(sim.units.get_mut(id).expect("spawned"));
            if let Some(state) = o.initial {
                sim.apply_initial_state(id, state);
            }
            if let Some(&pools) = s.map.quad_shields.get(&(index as u32))
                && let Some(actor) = sim.units.get_mut(id)
                && actor.kind == EntityKind::Craft && actor.shields.has_quad_template()
                && let Some(def) = s.content.unit(key)
            {
                if let Some(shields) = actor.shields.edited_pools(actor.kind, def.shield_facings, pools) {
                    actor.shields = shields;
                } else {
                    warnings.push(Warning::new(&o.odf, "invalid quad shield pools in map placement"));
                }
            }
            // A map object's own label, else its class `label` (every object of the class the
            // same; read from the executables, static, Armada I and II).
            if let Some(label) = o.label.as_ref().or(s.content.unit(key).and_then(|def| def.stats.label.as_ref())) {
                sim.labels.insert(id, label.clone());
            }
            // The engine reads a craft's or station's name from the map after its class's draw and
            // sets it as a script would (read from the executable, static).
            if let Some(named) = s.map.object_names.iter().find(|named| named.object as usize == index)
                && sim.units.get(id).is_some_and(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
            {
                sim.set_craft_name(id, &named.name);
            }
            placed.push(Some(id));
        }
        sim.link_map_wormholes(&s.map.wormhole_links, &placed);
        sim.name_map_wormholes(&s.map.wormhole_names, &placed);
        sim.map_objects = placed;
        sim.spawn_match_flags(s);
        sim.init_planet_majority(s);
        sim.init_defended_planets(s);
        sim.refresh_seat_rules();
        sim.refresh_ship_upgrades();
        sim.assign_craft_names();
        // The map's own derelicts: nothing attacks them yet, and the first order on one stands.
        sim.end_attacks_on_lost_crews();
        (sim, warnings)
    }

    /// A map object's stored crew and hull ([`sta_content::InitialState`]) in place of its
    /// definition's, then the derelict check the original runs on every loaded craft (read
    /// from the executable, static; measured on Armada I: the stored derelicts load derelict).
    /// A stored hull of 0 is a unit at health 0, alive until its next hit.
    fn apply_initial_state(&mut self, id: EntityId, s: sta_content::InitialState) {
        let Some(u) = self.units.get_mut(id) else { return };
        if s.max_hull > Fixed::ZERO {
            u.hull = [s.hull.max(crate::combat::casualty::A1_HEALTH_ZERO).min(s.max_hull), s.max_hull];
        }
        if let Some([_, max]) = u.crew {
            u.crew = Some([s.crew.max(Fixed::ZERO).min(max), max]);
            self.crew_written(id);
        }
    }

    /// The derelict check after a unit's crew was written (a script's `SetCrew`, a map's
    /// stored crew), where a derelict latch exists: the casualty model's profiles
    /// (`crew_loss_on_hit`, whose `casualty::step` clears the latch) and Armada I
    /// (`a1_compat`). Armada I's `SetCrew` runs its `CheckDerelict`, which latches under 1
    /// crew (emptying the health pool) and clears the latch at 1 or more (read from the
    /// executable, static; measured on the original: `SetCrew` 0 and 0.5 latch, 5 clears).
    /// True when this write cleared an Armada I latch.
    fn crew_written(&mut self, id: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(u) = self.units.get_mut(id) else { return false };
        let Some(def) = db.unit(u.def) else { return false };
        let features = db.unit_features(def);
        if !features.crew_loss_on_hit && !features.a1_compat {
            return false;
        }
        let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
        let latched = crate::combat::casualty::check_derelict(u, &mut ctx);
        if !features.a1_compat {
            return false;
        }
        if latched {
            crate::combat::casualty::a1_empty_health(u);
            self.a1_drop_attacks_on(id);
        } else if u.crew.is_some_and(|c| c[0] >= Fixed::ONE) && ctx.subsystems.get(id).is_some_and(|r| r.derelict) {
            crate::combat::casualty::clear_derelict(u, def, &mut ctx);
            return true;
        }
        false
    }

    /// Spawn an entity at the definition's starting hull and shield strengths.
    /// `None` without content, or when `key` is not a unit.
    pub fn spawn_def(
        &mut self,
        key: ContentKey,
        owner: PlayerId,
        pos: Vec3,
        heading: (Fixed, Fixed),
    ) -> Option<EntityId> {
        let id = self.spawn_unqueued_def(key, owner, pos, heading)?;
        self.push_build_items(id);
        self.refresh_ship_upgrades();
        self.assign_craft_names();
        Some(id)
    }

    /// Materialize a definition. Replacements finalize only after the cost
    /// debit; preplaced map objects have no final-construction callback.
    pub(crate) fn spawn_unqueued_def(
        &mut self,
        key: ContentKey,
        owner: PlayerId,
        pos: Vec3,
        heading: (Fixed, Fixed),
    ) -> Option<EntityId> {
        let content = self.content.as_ref()?;
        let def = content.unit(key).filter(|d| d.a1_officer_upgrade_gain.is_none() && d.squadron.is_none())?;
        // The Armada II family places a flagged class at `y = -distanceBelowGrid`, whatever height it is given
        // (read from the executable, static). Only the flag sinks: Roots' positive `distanceBelowGrid` on craft
        // and stations is an AI tag.
        let pos = if content.profile().is_armada2() && def.moves_below_combat_area() {
            Vec3 { y: -def.stats.distance_below_grid.unwrap_or(Fixed::ZERO), ..pos }
        } else {
            pos
        };
        let id = self.units.spawn(Entity::from_def(
            def,
            content.features(),
            owner,
            pos,
            heading,
        ));
        self.confinement.initialize(self.units.get_mut(id).expect("spawned"));
        self.ferengi.register(content, self.units.get(id).expect("spawned"));
        self.absent_systems_off(id);
        self.events.push(SimEvent::Spawned { id });
        self.wormhole_made(id);
        self.register_lifecycle(id);
        self.default_autonomy(id);
        self.default_alert(id);
        self.register_fleet_cloak(id);
        self.register_fleet_perception(id);
        self.cloak_spawned_unit(id);
        self.take_class_label(id);
        Some(id)
    }

    /// Give a new object its class `label` when the class sets one and nothing gave the object a
    /// label of its own: every object the engine constructs takes it, whatever made it (a map, a
    /// script, a yard, a constructor, a replacement); a map's or a script's own label then replaces
    /// it (read from the executables, static, Armada I and the Armada II family; Roots' label code
    /// is unchanged). An object whose class sets none gets no label: STA64 keeps out the engine's
    /// generated name.
    pub(crate) fn take_class_label(&mut self, id: EntityId) {
        if self.labels.get(id).is_some() {
            return;
        }
        let Some(db) = self.content.as_deref() else { return };
        let Some(label) = self.units.get(id).and_then(|unit| db.unit(unit.def)).and_then(|def| def.stats.label.clone()) else { return };
        self.labels.insert(id, label);
    }

    /// Give a new craft the content's default autonomy (SIM-36, D9).
    pub(crate) fn default_autonomy(&mut self, id: EntityId) {
        let Some(db) = self.content.as_deref() else { return };
        let a = db.rules().autonomy();
        // The Armada II family (the Fleet Operations engines keep the stock creation step) sets a computer
        // player's craft to high movement autonomy, and to high special autonomy unless the match
        // has automatic special weapons off (`match_switches`), after every class default (read from the executable and hooks, static).
        // The special level is stored for craft with a special. A computer player is a seat an AI runs; an idle
        // seat (nobody) keeps the class defaults.
        // #2400: a hidden pod that names a controller is a craft here too (`controller`).
        let pod = self.units.get(id).and_then(|unit| db.unit(unit.def))
            .is_some_and(|def| crate::controller::pod_runs_controller(db, def));
        let computer_craft = db.profile().is_armada2()
            && self.units.get(id).is_some_and(|unit| (unit.kind == EntityKind::Craft || pod) && self.ai_seats.contains(&unit.owner));
        let computer_special = computer_craft && self.units.get(id).and_then(|unit| db.unit(unit.def))
            .is_some_and(|def| crate::specials::specials_of(db, def).next().is_some());
        let stats = self.units.get(id).and_then(|unit| db.unit(unit.def)).map(|def| &def.stats);
        // The Armada II family's creation step: `defaultGreenAlert` sets both autonomies low (and the
        // alert green, `Sim::default_alert`); then Fleet Operations 4 and Roots apply the class's
        // `defaultMovementAutonomy` and `defaultSpecialWeaponAutonomy` on top (read from the
        // executable and hooks, static; the content layer sets those two only there).
        let green = db.profile() != sta_content::Profile::Sta1Classic
            && stats.is_some_and(|s| s.default_green_alert == Some(true));
        let mut levels = if green { [0, 0] } else { [a.movement, a.special_weapon] };
        if let Some(level) = stats.and_then(|s| s.default_movement_autonomy) {
            levels[0] = level;
        }
        if let Some(level) = stats.and_then(|s| s.default_special_weapon_autonomy) {
            levels[1] = level;
        }
        // The computer players' units are overwritten last.
        if computer_craft {
            levels[0] = 2;
        }
        if computer_special && self.autonomy_may_change(crate::command::AutonomyKind::SpecialWeapon) {
            levels[1] = 2;
        }
        self.autonomy.spawned(&self.units, id, levels, pod);
    }

    /// Take an entity out of the world, with everything kept about it.
    /// `by`: who destroyed it, if anyone. False when there is no such entity.
    ///
    /// Packages that keep a `Table` of their own drop its row here.
    /// The removal is an explosion ([`Removal::Exploded`]), or [`Removal::Decommissioned`] for a
    /// unit with a decommission order under way.
    pub fn despawn(&mut self, id: EntityId, by: Option<EntityId>) -> bool {
        let cause = self.destruction_cause(id);
        self.despawn_as(id, by, cause)
    }

    /// [`Sim::despawn`] for a removal that is not a destruction of its own
    /// ([`Removal::Removed`]): a script's removal call, or what goes with its holder.
    pub fn despawn_removed(&mut self, id: EntityId) -> bool {
        self.despawn_as(id, None, Removal::Removed)
    }

    /// A mine array that went off at `at` with its explosion of radius `radius`, its blast already queued.
    pub(crate) fn despawn_detonated(&mut self, id: EntityId, at: Vec3, radius: Fixed) -> bool {
        self.despawn_as(id, None, Removal::Detonated { at, radius })
    }

    /// A craft a black hole swallows. The hooks' destroy routine runs for it as for any other
    /// destruction, so its owner pays its `destroyed*Cost` and loses its officer-cap share, once:
    /// a unit already in its dying phase paid when the phase started (Fleet Operations hooks,
    /// read from the hooks and the executable, static; the key is read only there).
    pub(crate) fn despawn_into_black_hole(&mut self, id: EntityId, centre: Vec3) -> bool {
        if self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)) {
            self.charge_destroyed_cost(id);
            self.revoke_officer_cap_bonus(id);
        }
        self.despawn_as(id, None, Removal::BlackHole { centre })
    }

    fn remove_all_objects(&mut self) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        if db.profile() == sta_content::Profile::Native { return false; }
        let removals: Vec<_> = self.units.iter().filter(|u| {
            !u.flags.contains(UnitFlags::DYING) && db.name(u.def) != Some("dlight")
        }).map(|u| u.id).collect();
        for id in removals {
            self.despawn_removed(id);
        }
        true
    }

    fn remove_all_craft(&mut self, include_starbases: bool, owner: Option<PlayerId>) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        if db.profile() == sta_content::Profile::Native { return false; }
        let craft: Vec<_> = self.units.iter().filter_map(|u| {
            let def = db.unit(u.def)?;
            let planet = db.profile().is_armada2() && def.planet_role == Some(sta_content::PlanetRole::Producer);
            (!u.flags.contains(UnitFlags::DYING) && owner.is_none_or(|owner| owner == u.owner)
                && (include_starbases || !def.is_starbase)
                && (planet || matches!(u.kind, EntityKind::Craft | EntityKind::Station))).then_some((u.id, planet))
        }).collect();
        for (id, planet) in craft {
            if planet {
                self.neutralize_scripted_planet(id);
            } else {
                self.despawn_removed(id);
            }
        }
        true
    }

    pub(crate) fn finish_replaced_builder(&mut self, id: EntityId) {
        let vanish = self.units.get(id).and_then(|unit| self.content.as_deref().and_then(|db| {
            db.unit(unit.def).filter(|def| db.is_single_use_yard(def)).map(|def| def.yard_vanish)
        }));
        match vanish {
            Some(0) => { self.despawn_as(id, None, Removal::YardFragmented); }
            Some(1) => { self.despawn_as(id, None, Removal::YardDisassembled); }
            _ => { self.retire(id); }
        }
    }

    /// How a unit destroyed now leaves: decommissioned while its order runs (the original
    /// skips the hull pieces then; read from the executable, static), else exploded.
    fn destruction_cause(&self, id: EntityId) -> Removal {
        if self.recycles.job_of(id).is_some() { Removal::Decommissioned } else { Removal::Exploded }
    }

    /// A script's explode call or hull write to zero: the unit explodes as if destroyed, but its
    /// owner pays no `destroyed*Cost`. The original's script explode never reaches the destroy
    /// routine that charges it, and its script hull write only sets the value (read from the
    /// executables, static).
    fn despawn_by_script(&mut self, id: EntityId) -> bool {
        let cause = self.destruction_cause(id);
        self.despawn_charged(id, None, cause, false)
    }

    /// A computer player blows up its craft `id` ([`crate::command::CommandKind::Scuttle`]): the explosion a script's
    /// explode call makes, the same routine in the engine (read from the executable, static).
    pub(crate) fn scuttle_craft(&mut self, seat: PlayerId, id: EntityId) -> bool {
        self.ai_seats.contains(&seat)
            && self.units.get(id).is_some_and(|u| u.owner == seat && u.kind == EntityKind::Craft && !u.flags.contains(UnitFlags::DYING))
            && self.despawn_by_script(id)
    }

    /// A unit a team elimination removes (objective-mode elimination): it explodes, but its
    /// owner pays no `destroyed*Cost`; elimination never reaches the hooks' destroy routine
    /// (read from the hooks and the executable, static).
    pub(crate) fn despawn_eliminated(&mut self, id: EntityId) -> bool {
        let cause = self.destruction_cause(id);
        self.despawn_charged(id, None, cause, false)
    }

    fn despawn_as(&mut self, id: EntityId, by: Option<EntityId>, cause: Removal) -> bool {
        self.despawn_charged(id, by, cause, true)
    }

    /// A craft whose self-destruct countdown ran out, its blast already queued: it is its own
    /// killer and goes with its self-destruct explosion instead of its `fireball`.
    pub(crate) fn despawn_self_destructed(&mut self, id: EntityId) -> bool {
        let cause = self.destruction_cause(id);
        self.despawn_exploding(id, Some(id), cause, true, true)
    }

    /// [`Sim::despawn_as`]; `charge`: an exploding unit's owner pays its destroyed cost.
    fn despawn_charged(&mut self, id: EntityId, by: Option<EntityId>, cause: Removal, charge: bool) -> bool {
        self.despawn_exploding(id, by, cause, charge, false)
    }

    /// [`Sim::despawn_charged`]; `self_destructed`: the self-destruct explosion went off already.
    fn despawn_exploding(&mut self, id: EntityId, by: Option<EntityId>, cause: Removal, charge: bool, self_destructed: bool) -> bool {
        if cause == Removal::Exploded {
            // A freighter with latinum aboard explodes over its load's radius instead (Armada II
            // family, read from the executable, static).
            let (latinum, blast) = self.queue_latinum_explosion(id);
            let self_destructed = self_destructed || !blast && self.release_self_destruct(id);
            self.build_explosion_object(id, latinum || self_destructed);
            if !latinum && !self_destructed {
                self.queue_death_ring(id);
            }
            // A unit that went through its dying phase paid when the phase started.
            if charge && !self.units.get(id).is_some_and(|u| u.flags.contains(UnitFlags::DYING)) {
                self.charge_destroyed_cost(id);
                self.revoke_officer_cap_bonus(id);
            }
            if let Some(killer) = by {
                self.credit_rank_kill(id, killer);
            }
        }
        if cause == Removal::Decommissioned {
            self.queue_death_ring(id);
        }
        let researched = self.units.get(id).and_then(|u| self.content.as_deref()?.unit(u.def))
            .is_some_and(|def| def.system_upgrade.is_some())
            || self.production.has_upgrade_pods(id, &self.units, self.content.as_deref());
        let wreck = (cause == Removal::Exploded).then(|| self.wreckage_for(id)).flatten();
        let removed = self.remove_entity(id, Some((by, cause)));
        if removed && let Some((key, pos, heading)) = wreck {
            // Skip start orders and production callbacks for neutral debris.
            self.spawn_unqueued_def(key, NEUTRAL, pos, heading);
        }
        if removed && researched {
            self.refresh_ship_upgrades();
        }
        removed
    }

    /// Derive a draw from the synchronized state and the individual loss.
    /// Simultaneous explosions get separate rolls without consuming any
    /// movement, targeting or combat random numbers.
    fn wreckage_for(&self, id: EntityId) -> Option<(ContentKey, Vec3, (Fixed, Fixed))> {
        let db = self.content.as_deref()?;
        let unit = self.units.get(id)?;
        let def = db.unit(unit.def)?;
        let rule = def.wreckage.as_ref()?;
        if !matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
            || unit.progress.is_some() || def.planet_role.is_some() || def.resource.is_some()
        {
            return None;
        }
        let seed = self.rng.0 ^ self.clock.rotate_left(32) ^ u64::from(id.0);
        let draw = crate::Rng::new(seed).next_u64() >> 32;
        (draw < rule.threshold).then_some((rule.target.key, unit.pos, unit.heading))
    }

    /// Whether the unit explodes over its latinum load, and whether that queued a blast.
    fn queue_latinum_explosion(&mut self, id: EntityId) -> (bool, bool) {
        let Some(db) = self.content.clone() else { return (false, false) };
        let Some(radius) = self.economy.latinum_blast_radius(&db, &self.units, id) else { return (false, false) };
        (true, self.queue_latinum_blast(&db, id, radius))
    }

    /// Fleet Operations `destroyed*Cost`: the owner pays when its craft or station is destroyed
    /// (the hooks' destroy routine, static): at lethal damage, so a unit with a dying phase pays
    /// in the step its phase starts, at once (`combat::dying`; a script that removes it later in
    /// the same tick does not take the charge back), and one without when it explodes. A
    /// script's explode call or hull write and a team elimination pay nothing
    /// ([`Sim::despawn_by_script`], [`Sim::despawn_eliminated`]); a black-hole loss pays
    /// ([`Sim::despawn_into_black_hole`]). A capture or a decommission never reaches that
    /// routine and pays nothing (read from the hooks and the executable, static).
    pub(crate) fn charge_destroyed_cost(&mut self, id: EntityId) {
        let Some(db) = self.content.clone() else { return };
        let Some(u) = self.units.get(id).filter(|u| {
            matches!(u.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station) && u.owner.is_player()
        }) else { return };
        if let Some(cost) = db.unit(u.def).and_then(|d| d.destroyed_cost) {
            let owner = u.owner;
            self.economy.charge_destroyed(Some(&db), owner, &cost);
        }
    }

    /// [`Sim::despawn`] without the [`SimEvent::Destroyed`]: a start helper
    /// that ends its lifecycle (expiry, replacement) did not die, so notices,
    /// music and effects must not react (SIM-28).
    pub(crate) fn retire(&mut self, id: EntityId) -> bool {
        self.remove_entity(id, None)
    }

    fn remove_entity(&mut self, id: EntityId, destroyed: Option<(Option<EntityId>, Removal)>) -> bool {
        if let (Some(unit), Some(db)) = (self.units.get(id), self.content.as_deref())
            && unit.kind == crate::world::EntityKind::Station && !unit.is_unfinished()
            && db.unit(unit.def).is_some_and(|def| def.fleet_policy.keep_footprint)
            && let Some(bounds) = crate::production::site::oriented_obstacle_bounds(db, unit.def, unit.pos, unit.heading)
            && !self.fleet_ops4.rules.retained_footprints.contains(&bounds)
        {
            self.fleet_ops4.rules.retained_footprints.push(bounds);
        }
        let gives_jobs_back = self.gives_jobs_back(id, LostJobs::of_destroyed);
        let Some(removed) = self.units.remove(id) else {
            return false;
        };
        // Jobs left in the queue are refunded by the next production step.
        if !gives_jobs_back {
            self.production.take_queue(id);
        }
        let removed_def = removed.def;
        self.remember_effect_object(&removed);
        self.weapons.forget_unit(id);
        self.a1_maneuvers.forget(id);
        self.automatic_specials.forget(id);
        self.ranks.remove(id);
        self.retreat_spots.remove(id);
        self.over_stations.remove(id);
        // Its self-destruct ring may still kill in its last attacker's name.
        if !self.specials.a2.has_ring_of(id) {
            self.death_rings.forget(id);
        }
        self.fleet_ops4.remove(id);
        self.forget_carrier(id);
        self.labels.remove(id);
        self.craft_names.forget(id, removed_def);
        self.confinement.remove(id);
        self.perception.remove(id);
        self.autonomy.remove(id);
        self.attack_modes.remove(id);
        // The removed craft's own run, and every run flown against it.
        let runs: Vec<EntityId> = self.flyby_runs.iter().filter(|(actor, run)| *actor == id || run.target == id).map(|(actor, _)| actor).collect();
        for actor in runs {
            self.flyby_runs.remove(actor);
        }
        self.ferengi.remove(id);
        self.approach_warp.remove(id);
        self.watchdog.remove(id);
        self.engagement.remove(id);
        self.invalid_targets.remove(id);
        self.enemy_of_all.remove(id);
        self.last_special_beneficial.remove(id);
        self.economy.remove_docks(id);
        self.economy.forget_infinite(id);
        self.economy.forget_removed(id);
        self.script_objects.forget(id);
        self.script_fields.forget(id);
        self.craft_systems.forget(id);
        self.script_draw.forget(id);
        self.last_races.forget(id);
        self.economy.remove_trade_entity(&mut self.units, id);
        self.production.remove_rally_entity(id);
        // A construction site goes with its builder, whatever took that: the originals delete the placeholder
        // when the rig is cleaned up, without an explosion or a refund (read from the executables, static).
        for (site, _) in self.production.cancel_welds(&[id]) {
            if site != id {
                self.despawn_removed(site);
            }
        }
        self.production.clear_officer_upgrades(id);
        // After its welds: a stopped one is remembered by its rig.
        self.production.forget_memory(id);
        self.production.remove_squad_entity(id);
        // A pod that loses its station explodes (read from the executable, static), whatever
        // took the station.
        for pod in self.production.remove_research_entity(id) {
            if self.units.get(pod).and_then(|u| self.content.as_deref()?.unit(u.def))
                .is_some_and(|def| def.fleet_policy.keep_research)
            {
                continue;
            }
            let cause = self.destruction_cause(pod);
            self.remove_entity(pod, destroyed.map(|(by, _)| (by, cause)));
        }
        self.start_effects.remove(id);
        self.replacements.remove(id);
        self.warp_ins.remove(id);
        self.specials.a1.remove_entity(id);
        self.specials.a2.remove_entity(id);
        self.remove_federation_entity(id);
        self.subsystems.remove(id);
        self.black_hole_drift.remove(id);
        self.zero_shield_holds.remove(id);
        self.attrs.remove(id);
        self.objectives.detach_a1_hero_flags(id);
        self.colonies.remove_entity(id);
        self.transports.remove_entity(id);
        self.recrew.remove(id);
        self.repairs.remove_entity(id);
        self.recycles.remove_entity(id);
        self.nebula_shields.remove_entity(id);
        self.scripted.remove(id);
        self.end_guards_of(id);
        self.end_follows_of(id);
        self.switches.remove(id);
        self.alerts.remove(id);
        self.dying.remove(id);
        self.leave_group(id);
        let a1 = self.content.as_deref().is_some_and(|db| db.features().a1_compat);
        self.wormhole_links.removed(id, a1);
        let gate = self.is_gate_class(removed.def).then_some(removed.pos);
        self.remove_wormhole_actor(id, gate);
        if let Some((by, cause)) = destroyed {
            self.events.push(SimEvent::Destroyed { id, by, cause });
            // A building site is no craft yet and counts for no seat: the computer players log no loss for it.
            if matches!(removed.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station) && !removed.is_unfinished() {
                self.events.push(SimEvent::Lost { id, owner: removed.owner, at: removed.pos, max_shields: removed.shields.max });
            }
        }
        true
    }

    /// Apply an edit from `from`; false (rejected) when `from` may not edit
    /// or the edit does not apply. Only scripts and the bench may edit.
    pub(crate) fn apply_edit(&mut self, from: PlayerId, e: &Edit) -> bool {
        if from != PlayerId::SCRIPT && from != PlayerId::BENCH {
            return false;
        }
        if let Some(ok) = self.apply_switch_edit(e) {
            if ok && let Edit::CanRecrew(id, false) = e {
                self.recrew.cancel(*id, self.clock);
            }
            return ok;
        }
        match *e {
            Edit::Spawn {
                odf,
                player,
                pos,
                heading,
            } => self.spawn_def(odf, player, pos, heading).is_some(),
            Edit::SpawnRequest { request, odf, player, pos, heading } => {
                if from != PlayerId::SCRIPT {
                    return false;
                }
                let Some(id) = self.spawn_def(odf, player, pos, heading) else { return false };
                self.events.push(SimEvent::ScriptSpawned { request, id });
                true
            }
            Edit::A1ReplaceRequest { request, old, odf } => {
                if from != PlayerId::SCRIPT {
                    return false;
                }
                let Some(unit) = self.units.get(old).filter(|u| !u.flags.contains(UnitFlags::DYING)) else { return false };
                let Some(id) = self.spawn_def(odf, unit.owner, unit.pos, unit.heading) else { return false };
                self.despawn_removed(old);
                self.events.push(SimEvent::ScriptSpawned { request, id });
                true
            }
            Edit::Kill(id) => self.despawn_by_script(id),
            Edit::A1Destroy { id, system } => self.a1_script_destroy(id, system),
            Edit::ShowTradesTo(to) => {
                if self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic) {
                    self.economy.show_trades_to(to);
                }
                true
            }
            Edit::SpecialWeaponPolicy(team, policy) => self.edit_special_weapon_policy(team, policy),
            Edit::A1HeroFlag(ref edit) => self.edit_a1_hero_flag(edit),
            Edit::ImmediateCloak(id) => self.immediate_cloak(id),
            Edit::BuildQueue(id, edit) => self.edit_build_queue(id, edit),
            Edit::BuildFreighter { request, station } => from == PlayerId::SCRIPT && self.script_build_freighter(request, station),
            Edit::RepairTarget(ship, target) => self.script_repair_pulse(ship, target),
            Edit::ScriptFleet { ref units } => self.groups.mark_script_fleet(units),
            Edit::MaxSpecialEnergy(id, max) => {
                let Some(db) = self.content.clone() else { return false };
                let live = self.units.get(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING));
                live && self.specials.set_max_energy(&self.units, &db, id, max)
            }
            Edit::NodeAmount(id, slot, amount) => self.edit_node_amount(id, slot, amount),
            Edit::ColonyShip(id, counter, value) => self.edit_colony_counter(id, counter, value),
            Edit::FreighterHold(id, hold) => self.edit_freighter_hold(id, hold),
            Edit::NodeInfinite(id, on) => self.edit_node_infinite(id, on),
            Edit::FieldTimeLeft(id, seconds) => self.edit_field_time_left(id, seconds),
            Edit::OrbitBearing(id, bearing) => self.edit_orbit_bearing(id, bearing),
            Edit::ScriptObject(id, ref write) => self.edit_script_object(id, write) || self.edit_script_field(id, write),
            Edit::ScriptReplace { request, old, odf } => from == PlayerId::SCRIPT && self.script_replace(request, old, odf),
            Edit::CraftSystem(id, sub, field) => self.edit_craft_system(id, sub, field),
            Edit::EntityScale(id, scale) => self.edit_entity_scale(id, scale),
            Edit::SeatColour(seat, rgb) => self.edit_seat_colour(seat, rgb),
            Edit::Invincible(id, on) => self.specials.set_invincible(&self.units, id, on),
            Edit::AiTeam { seat, ai, lobby } => self.edit_ai_team(seat, ai, lobby),
            Edit::AddWeapon(id, weapon) => self.edit_add_weapon(id, weapon),
            Edit::A1MapLight { ref label, enabled } => {
                if !self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
                    || !crate::valid_map_light_label(label)
                {
                    return false;
                }
                if enabled {
                    self.disabled_map_lights.remove(label);
                } else {
                    self.disabled_map_lights.insert(label.clone());
                }
                true
            }
            Edit::Remove(id) => self.despawn_removed(id),
            Edit::RemoveAllObjects => self.remove_all_objects(),
            Edit::RemoveAllCraft { include_starbases, owner } => self.remove_all_craft(include_starbases, owner),
            Edit::LoadTradeCargo(id, resource) => self.load_script_trade_cargo(id, resource),
            Edit::ScriptPause(on) => {
                self.script_paused = on;
                true
            }
            Edit::Team(id, to) => self.transfer_owner(from, id, to),
            Edit::PerceivedTeam(id, to) => self.set_perceived_owner(id, to),
            Edit::FleetCeaseFire(until) => {
                // Every FO hook build patches the same cease-fire checks (read from the hooks, static).
                if !self.content.as_deref().is_some_and(|db| db.profile().has_fo_hook()) { return false; }
                self.fleet_ops4.rules.cease_fire_until = until;
                true
            }
            Edit::SetRelation { from, to, relation } => self.set_relation(from, to, relation),
            Edit::ForceOntoMap { id, enabled } => self.units.get(id).is_some_and(|u| self.confinement.set(u, enabled)),
            Edit::Damage(id, amount) => {
                let rules = self.cannot_die_rules(from);
                // Straight to the hull, past the shields; lethal unless immortal.
                let invincible = self.units.get(id).is_some_and(|u| self.specials.invincible(self.content.as_deref(), u, self.clock));
                let Some(u) = self.units.get_mut(id).filter(|u| u.hull[0] > Fixed::ZERO) else {
                    return false;
                };
                if invincible {
                    return true;
                }
                let floor = crate::combat::damage::hull_floor(u, rules);
                let before = u.hull[0];
                u.hull[0] = (before - amount).max(floor).min(before);
                let taken = before - u.hull[0];
                if u.hull[0] <= Fixed::ZERO {
                    // Under `dying_phase` a script's lethal damage starts the dying phase
                    // (measured, repeated); without it the unit is removed at once.
                    return self.kill_by_damage(id);
                }
                if taken > Fixed::ZERO && let Some(db) = self.content.as_deref() {
                    self.recrew.note_damage(&self.units, db, id, Fixed::ZERO, taken, self.clock);
                }
                true
            }
            Edit::Hull(id, to) => {
                let unlimited = from == PlayerId::SCRIPT && self.content.as_deref().is_some_and(|db| match db.profile() {
                    // The engine's health write has no upper limit (read from the executable, static).
                    sta_content::Profile::Sta2Classic | sta_content::Profile::Fo3 | sta_content::Profile::FleetOps4 | sta_content::Profile::Fo4 => true,
                    // Not established.
                    sta_content::Profile::Sta1Classic => false,
                    // Ours.
                    sta_content::Profile::Native => false,
                });
                let rules = self.cannot_die_rules(from);
                let invincible = self.units.get(id).is_some_and(|u| self.specials.invincible(self.content.as_deref(), u, self.clock));
                let Some(u) = self.units.get_mut(id).filter(|u| u.hull[0] > Fixed::ZERO) else {
                    return false;
                };
                let mut floor = crate::combat::damage::hull_floor(u, rules);
                if invincible {
                    floor = floor.max(u.hull[0]);
                }
                u.hull[0] = if unlimited && matches!(u.kind, EntityKind::Craft | EntityKind::Station) { to.max(floor) } else { to.max(floor).min(u.hull[1]) };
                if u.hull[0] <= Fixed::ZERO {
                    return self.despawn_by_script(id);
                }
                true
            }
            Edit::Heal(id) => {
                let Some(u) = self.units.get_mut(id) else {
                    return false;
                };
                u.hull[0] = u.hull[1];
                if u.shields.facing_template.is_some() {
                    u.shields.set_fraction(Fixed::ONE);
                } else {
                    u.shields = crate::world::Shields::full(u.shields.max, u.shields.directional);
                }
                self.subsystems.repair(id);
                true
            }
            Edit::Immortal(id, on) => self.set_flag(id, UnitFlags::IMMORTAL, on),
            Edit::SetEnergy(id, to) => {
                let Some(db) = self.content.as_deref() else {
                    return false;
                };
                self.specials.write_energy(&self.units, db, id, to)
            }
            Edit::Engines(id, on) => {
                if on && self.a2_enable_clears_flag(id, crate::command::Subsystem::Engines) {
                    return true;
                }
                let Some(u) = self.units.get_mut(id) else {
                    return false;
                };
                // Both stock engines keep momentum and the current order after shutdown.
                // The Armada II feature applies its own measured drag in the movement step.
                let drift = u.kind == crate::world::EntityKind::Craft
                    && self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic
                        || db.unit(u.def).map_or(db.features(), |d| db.unit_features(d)).engines_off_drift);
                if !on {
                    u.omega = Fixed::ZERO;
                    if !drift {
                        u.speed = Fixed::ZERO;
                        u.target = None;
                    }
                }
                u.flags = u.flags.with(UnitFlags::ENGINES_OFF, !on);
                self.note_a2_disable(id, crate::command::Subsystem::Engines, on);
                true
            }
            Edit::Weapons(id, on) => {
                // Where the switch and a cloak's hold are apart, a craft whose cloak holds its weapons keeps
                // the hold's own rule (`edit_weapons_under_cloak`). A cloak that leaves the weapons on
                // changes nothing: a destroyed or absent weapons system stays off.
                let apart = self.content.clone().filter(|db| crate::specials::rules::script_switch_is_not_the_cloaks(db));
                let cloak_holds = apart.as_deref().zip(self.units.get(id)).is_some_and(|(db, unit)| self.specials.cloak_holds_weapons(db, unit));
                if on && !cloak_holds && self.a2_enable_clears_flag(id, crate::command::Subsystem::Weapons) {
                    return true;
                }
                let held = match (apart, self.units.get(id)) {
                    (Some(db), Some(unit)) => self.specials.edit_weapons_under_cloak(&db, unit, on),
                    _ => !on,
                };
                let done = self.set_flag(id, UnitFlags::WEAPONS_OFF, held);
                if done {
                    self.note_a2_disable(id, crate::command::Subsystem::Weapons, on);
                }
                done
            }
            Edit::MaxSpeed(id, to) => self.edit_max_speed(id, to),
            Edit::WarpSpeed(id, to) => self.edit_warp_speed(id, to),
            Edit::Alert(id, to) => self.edit_alert(id, to),
            Edit::MissionSwitch(which, on) => self.edit_mission_switch(which, on),
            Edit::Wormhole(w) => self.edit_wormhole(w),
            Edit::Region(crate::command::RegionEdit::Remove(i)) => self.region_states.remove(&self.regions, i),
            Edit::Region(crate::command::RegionEdit::Move(i, to)) => self.region_states.move_to(&self.regions, i, to),
            Edit::Present(ref p) => {
                if matches!(p, crate::present::Presentation::Cineractive { on: false, .. }) {
                    self.reset_all_impulse();
                    self.reset_all_warp();
                }
                // Changes nothing but the impulse reset above; every client and replay sees the event.
                self.events.push(SimEvent::Present(p.clone()));
                true
            }
            Edit::Subsystem(id, Subsystem::Engines, on) => {
                self.apply_edit(from, &Edit::Engines(id, on))
            }
            Edit::Subsystem(id, Subsystem::Weapons, on) => {
                self.apply_edit(from, &Edit::Weapons(id, on))
            }
            Edit::Subsystem(id, sub, on) => self.edit_subsystem_switch(id, sub, on),
            Edit::SubsystemDamage(id, sub, points) => self.edit_subsystem_damage(id, sub, points),
            Edit::ShieldPercent(id, fraction) => self.edit_shield_percent(id, fraction),
            Edit::MaxShields(id, max) => self.edit_max_shields(id, max),
            Edit::MaxOfficers(player, value) => self.players.iter().any(|(id, _)| *id == player) && self.economy.edit_officer_limit(player, value),
            Edit::TeamCrew(player, value) => self.players.iter().any(|(id, _)| *id == player) && self.economy.edit_team_crew(player, value),
            Edit::UnitCrew(id, value) => {
                let Some(u) = self.units.get_mut(id).filter(|u| u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)) else {
                    return false;
                };
                let planet = self.content.as_deref().filter(|db| crate::colony::scripts_crew_planets(db.profile()))
                    .and_then(|db| db.unit(u.def)).filter(|def| def.planet_role == Some(sta_content::PlanetRole::Producer));
                let max = if let Some([_, max]) = u.crew {
                    max
                } else if let Some(def) = planet {
                    def.maximum_crew.unwrap_or(def.crew).max(Fixed::ZERO)
                } else {
                    return false;
                };
                u.crew = Some([value.max(Fixed::ZERO).min(max), max]);
                // Armada I: a `SetCrew` that re-crews a derelict leaves its order Stop; the
                // derelict keeps its order while latched, and a transport that re-crews it
                // keeps it too (measured on the original, three runs each).
                if self.crew_written(id) {
                    self.stop_order(id);
                }
                true
            }
            Edit::MaxHull(id, v) => self.edit_max_hull(id, v),
            Edit::MaxCrew(id, v) => self.edit_max_crew(id, v),
            Edit::HullValue(id, v) => self.edit_hull_value(id, v),
            Edit::MaxShieldsKeep(id, v) => self.edit_max_shields_keep(id, v),
            Edit::UnitRace(id, ref race) => self.edit_unit_race(id, race),
            Edit::PlayerRace(p, ref race) => self.edit_player_race(p, race),
            Edit::TeamPool(p, op, x) => self.edit_team_pool(p, op, x),
            Edit::Position(id, to) => self.edit_position(id, to),
            Edit::Heading(id, dir) => self.edit_heading(id, dir),
            Edit::AngularVelocity(id, omega) => self.edit_angular_velocity(id, omega),
            Edit::Spin(id, rates) => self.edit_spin(id, rates),
            Edit::PlanetPopulation(id, people) => self.edit_planet_population(id, people),
            // The rest land with the package that owns what they change.
            _ => false,
        }
    }

    /// How a unit that cannot die takes a hull edit from `from`: a mission's by the game's rules, the
    /// editor's and the bench's down to one point.
    fn cannot_die_rules(&self, from: PlayerId) -> crate::combat::rules::CannotDieRules {
        let script = self.content.as_deref().filter(|_| from == PlayerId::SCRIPT).map(|db| db.profile());
        crate::combat::rules::CannotDieRules::of(script.unwrap_or(sta_content::Profile::Native))
    }

    pub(crate) fn set_flag(&mut self, id: EntityId, flag: UnitFlags, on: bool) -> bool {
        let Some(u) = self.units.get_mut(id) else {
            return false;
        };
        u.flags = u.flags.with(flag, on);
        true
    }

    /// The content this sim resolves spawns against.
    pub fn content(&self) -> Option<&Arc<ContentDb>> {
        self.content.as_ref()
    }

    /// The map's start positions, as the setup gave them.
    pub fn starts(&self) -> &[StartPos] {
        &self.starts
    }

    /// The map's regions, as the setup gave them.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}

#[cfg(test)]
#[path = "spawn/request_tests.rs"]
mod request_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Order};
    use crate::setup::{Control, GameOptions, PlayerSetup};
    use crate::view::UnitFlags;
    use crate::world::EntityKind;
    use sta_content::{MapDef, MapObject};
    use sta_core::TeamId;

    fn v(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 {
            x: Fixed::from_int(x),
            y: Fixed::from_int(y),
            z: Fixed::from_int(z),
        }
    }

    fn setup(map: MapDef) -> GameSetup {
        let seat = |id, control| PlayerSetup {
            id: PlayerId(id),
            team: TeamId(id),
            race: "fx".into(),
            control,
        };
        GameSetup {
            seed: 11,
            map: Arc::new(map),
            content: Arc::new(sta_content::fake::db()),
            players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
            options: GameOptions::default(),
        }
    }

    fn object(odf: &str, owner: Option<u8>, pos: Vec3) -> MapObject {
        MapObject {
            odf: odf.into(),
            owner,
            pos,
            heading: (Fixed::ONE, Fixed::ZERO),
            label: None,
            initial: None,
        }
    }

    fn cmd(player: PlayerId, seq: u32, kind: CommandKind) -> Command {
        Command { player, seq, kind }
    }

    /// A map object without a label takes its class `label`; one with a label keeps its own
    /// (read from the executables, static; invented names).
    #[test]
    fn a_map_object_without_a_label_takes_its_class_label() {
        let mut hero = sta_content::UnitDef::new("fixture_hero", "craft");
        hero.hull = Fixed::from_int(100);
        hero.stats.label = Some("FixtureHero".into());
        let content = Arc::new(ContentDb::builder().unit(hero).build().unwrap());
        let mut map = MapDef::empty();
        map.objects.push(object("fixture_hero", Some(0), v(0, 0, 0)));
        map.objects.push(MapObject { label: Some("Own".into()), ..object("fixture_hero", Some(0), v(500, 0, 0)) });
        let sim = Sim::from_setup(&GameSetup { content, ..setup(map) });
        let mut labels: Vec<_> = sim.labels.iter().map(|(_, l)| l.as_str()).collect();
        labels.sort_unstable();
        assert_eq!(labels, ["FixtureHero", "Own"]);
    }

    /// An object a yard builds takes its class `label`, as a map object or a script spawn does; a
    /// class without one gives the built object no label (read from the executables, static, every
    /// game; invented names).
    #[test]
    fn a_built_object_takes_its_class_label() {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for mut u in fake.units().cloned() {
            if u.odf == "fx_frigate" {
                u.stats.label = Some("FixtureBuilt".into());
            }
            b = b.unit(u);
        }
        let content = Arc::new(b.build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup { content: content.clone(), ..setup(MapDef::empty()) });
        let key = |odf: &str| content.key(odf).unwrap();
        let bench = |seq, e| cmd(PlayerId::BENCH, seq, CommandKind::Edit(e));
        let spawned = sim.units.next_id();
        sim.step(&[spawn(0, &content, "fx_frigate", 0, v(900, 0, 0))]);
        assert_eq!(sim.labels.get(spawned).map(String::as_str), Some("FixtureBuilt"), "a spawned object takes it too");
        let yard = sim.units.next_id();
        sim.step(&[
            spawn(1, &content, "fx_yard", 0, v(0, 0, 0)),
            bench(2, Edit::Cargo(PlayerId(0), 0, Fixed::from_int(50_000))),
            bench(3, Edit::Cargo(PlayerId(0), 1, Fixed::from_int(50_000))),
        ]);
        assert!(sim.unit(yard).is_some());
        assert!(sim.labels.get(yard).is_none(), "a class without a label gives none");
        let mut built = Vec::new();
        for (seq, what) in [(4, "fx_frigate"), (5, "fx_cruiser")] {
            let order = Order::Build { builder: yard, what: key(what), at: None };
            sim.step(&[cmd(PlayerId(0), seq, CommandKind::Order(order))]);
            for _ in 0..3000 {
                if let Some(id) = sim.step(&[]).events.iter().find_map(|e| match e { SimEvent::Built { id, .. } => Some(*id), _ => None }) {
                    built.push(id);
                    break;
                }
            }
        }
        assert_eq!(built.len(), 2, "both built");
        assert_eq!(sim.labels.get(built[0]).map(String::as_str), Some("FixtureBuilt"));
        assert_eq!(sim.labels.get(built[1]), None);
    }

    fn spawn(seq: u32, db: &ContentDb, odf: &str, player: u8, pos: Vec3) -> Command {
        let e = Edit::Spawn {
            odf: db.key(odf).unwrap(),
            player: PlayerId(player),
            pos,
            heading: (Fixed::ZERO, Fixed::ONE),
        };
        cmd(PlayerId::BENCH, seq, CommandKind::Edit(e))
    }

    fn mv(player: u8, seq: u32, units: &[u32], to: Vec3) -> Command {
        let units = units.iter().map(|&i| EntityId(i)).collect();
        cmd(
            PlayerId(player),
            seq,
            CommandKind::Order(Order::Move {
                units,
                to,
                queue: false,
                mode: None,
            }),
        )
    }

    /// SIM-18: a resource placed with a team (or spawned for a seat) is neutral.
    #[test]
    fn resources_spawn_neutral() {
        let mut map = sta_content::fake::two_bases();
        for o in &mut map.objects {
            o.owner = Some(0);
        }
        let s = setup(map);
        let mut sim = Sim::from_setup(&s);
        let moon = s.content.key("fx_moon").unwrap();
        sim.spawn_def(moon, PlayerId(1), v(5, 0, 5), (Fixed::ONE, Fixed::ZERO))
            .unwrap();
        let view = sim.view();
        let moons: Vec<_> = view.units.iter().filter(|u| u.def == moon).collect();
        assert_eq!(moons.len(), 2);
        assert!(moons.iter().all(|u| u.owner == NEUTRAL));
    }

    /// `two_bases` places one object, the moon; the starts spawn nothing.
    #[test]
    fn two_bases_spawns_its_objects() {
        let s = setup(sta_content::fake::two_bases());
        let (sim, warnings) = Sim::from_setup_with_warnings(&s);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(sim.units.len(), 1);
        let moon = sim.unit(EntityId(1)).unwrap();
        assert_eq!(moon.kind, EntityKind::Resource);
        assert_eq!(moon.def, s.content.key("fx_moon").unwrap());
        assert_eq!(moon.owner, NEUTRAL);
        assert_eq!(moon.pos, Vec3::ZERO);
        assert!(!moon.mobile() && !moon.orderable());
        assert_eq!(sim.labels.get(moon.id).map(String::as_str), Some("moon"));
        assert_eq!(sim.starts().len(), 2);
        assert_eq!(sim.regions().len(), 2);
        assert_eq!(sim.content().unwrap().hash(), s.content.hash());
        assert_eq!(Sim::from_setup(&s).digest(), sim.digest());
    }

    /// Owned objects of every kind, in map order; unknown names and
    /// non-units skipped with a warning each.
    #[test]
    fn map_objects_get_kinds_owners_and_defs() {
        let mut map = sta_content::fake::two_bases();
        map.objects.extend([
            object("fx_station", Some(0), v(-4000, 0, 0)),
            object("FX_Yard", Some(1), v(4000, 0, 0)),
            object("fx_nothing", Some(0), v(0, 0, 0)),
            object("fx_cruiser", Some(0), v(-3800, 0, 200)),
            object("fx_beam", None, v(0, 0, 0)),
            object("fx_miner", Some(1), v(3800, 0, -200)),
        ]);
        let s = setup(map);
        let db = &s.content;
        let (sim, warnings) = Sim::from_setup_with_warnings(&s);
        let skipped: Vec<_> = warnings.iter().map(|w| w.file.as_str()).collect();
        assert_eq!(skipped, ["fx_nothing", "fx_beam"]);
        let got: Vec<_> = sim
            .units
            .iter()
            .map(|e| (e.id.0, e.kind, e.def, e.owner))
            .collect();
        let want = [
            (1, EntityKind::Resource, "fx_moon", NEUTRAL),
            (2, EntityKind::Station, "fx_station", PlayerId(0)),
            (3, EntityKind::Station, "fx_yard", PlayerId(1)),
            (4, EntityKind::Craft, "fx_cruiser", PlayerId(0)),
            (5, EntityKind::Craft, "fx_miner", PlayerId(1)),
        ]
        .map(|(id, kind, odf, owner)| (id, kind, db.key(odf).unwrap(), owner));
        assert_eq!(got, want);
        let yard = sim.unit(EntityId(3)).unwrap();
        assert_eq!(yard.hull, [Fixed::from_int(2000); 2]);
        assert_eq!(yard.shields.view(), [[Fixed::from_int(800); 2]; 4]);
    }

    /// Scenery is render-only: changing it changes nothing in the sim.
    #[test]
    fn scenery_never_enters_the_sim() {
        let plain = setup(sta_content::fake::two_bases());
        let mut map = sta_content::fake::two_bases();
        map.scenery = Default::default();
        let bare = setup(map);
        let (mut a, mut b) = (Sim::from_setup(&plain), Sim::from_setup(&bare));
        assert_eq!(a.view(), b.view());
        for _ in 0..10 {
            assert_eq!(
                WorldSource::step(&mut a, &[]),
                WorldSource::step(&mut b, &[])
            );
        }
    }

    /// Peers with different content differ from tick 0.
    #[test]
    fn content_hash_is_in_the_first_digest() {
        let a = setup(MapDef::empty());
        let mut b = a.clone();
        b.content = Arc::new(ContentDb::builder().build().unwrap());
        assert_ne!(a.content.hash(), b.content.hash());
        assert_ne!(Sim::from_setup(&a).digest(), Sim::from_setup(&b).digest());
    }

    /// A scripted game on `two_bases`: the bench sets up both bases, the
    /// players fly, a ship is added mid-game and one is killed. Returns the
    /// digest at tick 300 and every event with its tick.
    fn scripted_game() -> (u64, Vec<(u64, SimEvent)>) {
        let s = setup(sta_content::fake::two_bases());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        let mut log = Vec::new();
        for t in 0..300 {
            // Ids: 1 the moon, then in spawn order.
            let cmds = match t {
                0 => vec![
                    spawn(0, &db, "fx_station", 0, v(-4000, 0, 0)),    // 2
                    spawn(1, &db, "fx_cruiser", 0, v(-3800, 0, 200)),  // 3
                    spawn(2, &db, "fx_frigate", 0, v(-3800, 0, -200)), // 4
                    spawn(3, &db, "fx_yard", 1, v(4000, 0, 0)),        // 5
                    spawn(4, &db, "fx_cruiser", 1, v(3800, 0, 0)),     // 6
                ],
                1 => vec![
                    mv(0, 0, &[3, 4], v(-1000, 20, 500)),
                    mv(1, 0, &[6], v(1000, -20, -500)),
                ],
                90 => vec![
                    spawn(5, &db, "fx_miner", 1, v(3900, 0, 300)),
                    mv(0, 1, &[4], v(0, 0, 1500)),
                ], // 7
                120 => vec![mv(1, 1, &[7], v(500, 0, 0))],
                150 => vec![cmd(
                    PlayerId::BENCH,
                    6,
                    CommandKind::Edit(Edit::Kill(EntityId(3))),
                )],
                200 => vec![cmd(
                    PlayerId(0),
                    2,
                    CommandKind::Order(Order::Stop {
                        units: vec![EntityId(4)],
                    }),
                )],
                _ => vec![],
            };
            let out = WorldSource::step(&mut sim, &cmds);
            assert_eq!(out.view.digest, sim.digest());
            log.extend(out.events.into_iter().map(|e| (out.view.tick, e)));
        }
        assert_eq!(sim.tick, 300);
        assert_eq!(sim.units.len(), 6);
        assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), 0x386c_1715_06df_f9f3);
        (sim.digest(), log)
    }

    /// SIM-01's done-when: the same game twice gives the same digest at tick
    /// 300, pinned so any change to the arithmetic or the model shows here.
    #[test]
    fn golden_digest_at_tick_300() {
        let (digest, log) = scripted_game();
        let (again, log2) = scripted_game();
        assert_eq!(digest, again);
        assert_eq!(log, log2);
        let spawned: Vec<_> = log
            .iter()
            .filter_map(|(t, e)| matches!(e, SimEvent::Spawned { .. }).then_some(*t))
            .collect();
        // The moon comes out with the first step, with the five bench spawns;
        // the miner at tick 91.
        assert_eq!(spawned, [1, 1, 1, 1, 1, 1, 91]);
        assert!(log.contains(&(
            151,
            SimEvent::Destroyed {
                id: EntityId(3),
                by: None, cause: crate::Removal::Exploded
            }
        )));
        assert!(
            !log.iter()
                .any(|(_, e)| matches!(e, SimEvent::Rejected { .. })),
            "{log:?}"
        );
        assert_eq!(digest, 0x9cbd_b9f5_0bdd_f3ba);
    }

    #[test]
    fn ids_are_not_reused_after_a_kill() {
        let s = setup(MapDef::empty());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        WorldSource::step(
            &mut sim,
            &[
                spawn(0, &db, "fx_cruiser", 0, v(0, 0, 0)),
                spawn(1, &db, "fx_frigate", 1, v(100, 0, 0)),
            ],
        );
        let kill = |seq, id| {
            cmd(
                PlayerId::SCRIPT,
                seq,
                CommandKind::Edit(Edit::Kill(EntityId(id))),
            )
        };
        let out = WorldSource::step(
            &mut sim,
            &[kill(0, 2), spawn(1, &db, "fx_miner", 0, v(0, 0, 100))],
        );
        // The `Lost` after each `Destroyed` is checked in `request_tests`.
        let unlost = |events: &[SimEvent]| events.iter().filter(|e| !matches!(e, SimEvent::Lost { .. })).cloned().collect::<Vec<_>>();
        assert_eq!(
            unlost(&out.events),
            [
                SimEvent::Destroyed {
                    id: EntityId(2),
                    by: None, cause: crate::Removal::Exploded
                },
                SimEvent::Spawned { id: EntityId(3) }
            ]
        );
        let out = WorldSource::step(
            &mut sim,
            &[kill(0, 1), spawn(1, &db, "fx_miner", 0, v(0, 0, 200))],
        );
        assert_eq!(
            unlost(&out.events),
            [
                SimEvent::Destroyed {
                    id: EntityId(1),
                    by: None, cause: crate::Removal::Exploded
                },
                SimEvent::Spawned { id: EntityId(4) }
            ]
        );
        let ids: Vec<_> = out.view.units.iter().map(|u| u.id.0).collect();
        assert_eq!(ids, [3, 4]);
    }

    #[test]
    fn bench_edits_damage_heal_immortal_switches() {
        let s = setup(MapDef::empty());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        WorldSource::step(&mut sim, &[spawn(0, &db, "fx_frigate", 1, v(0, 0, 0))]);
        let id = EntityId(1);
        let e = |seq, e| cmd(PlayerId::BENCH, seq, CommandKind::Edit(e));
        let hull = |sim: &Sim| sim.unit(id).map(|u| u.hull[0].to_f32());
        let out = WorldSource::step(&mut sim, &[e(0, Edit::Damage(id, Fixed::from_int(100)))]);
        assert!(
            !out.events
                .iter()
                .any(|x| matches!(x, SimEvent::Rejected { .. }))
        );
        assert_eq!(hull(&sim), Some(200.0));
        WorldSource::step(&mut sim, &[e(0, Edit::Heal(id))]);
        assert_eq!(hull(&sim), Some(300.0));
        // Immortal: lethal damage leaves one hull; off again, it kills.
        WorldSource::step(
            &mut sim,
            &[
                e(0, Edit::Immortal(id, true)),
                e(1, Edit::Damage(id, Fixed::from_int(999))),
            ],
        );
        assert_eq!(hull(&sim), Some(1.0));
        WorldSource::step(
            &mut sim,
            &[
                e(0, Edit::Weapons(id, false)),
                e(1, Edit::Weapons(id, true)),
            ],
        );
        assert!(!sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF));
        WorldSource::step(
            &mut sim,
            &[
                e(0, Edit::Immortal(id, false)),
                e(1, Edit::Damage(id, Fixed::from_int(5))),
            ],
        );
        assert!(sim.unit(id).is_none());
        let out = WorldSource::step(&mut sim, &[e(0, Edit::Heal(id))]);
        assert!(
            out.events
                .iter()
                .any(|x| matches!(x, SimEvent::Rejected { .. })),
            "no such unit"
        );
    }

    #[test]
    fn absolute_hull_preserves_shield_pools_and_legacy_heal() {
        for directional in [false, true] {
            let s = setup(MapDef::empty());
            let mut sim = Sim::from_setup(&s);
            let id = sim.spawn_def(
                s.content.key("fx_frigate").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE),
            ).unwrap();
            let u = sim.units.get_mut(id).unwrap();
            u.hull[0] = Fixed::from_int(100);
            u.shields = crate::world::Shields {
                now: [37, 23, 11, 7].map(Fixed::from_int),
                max: Fixed::from_int(80),
                directional,
                ..Default::default()
            };
            let shields = u.shields;
            // Direct application isolates the edit from normal regeneration.
            for (to, expected) in [(150, 150), (75, 75), (999, 300)] {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, Fixed::from_int(to))));
                let u = sim.units.get(id).unwrap();
                assert_eq!(u.hull[0], Fixed::from_int(expected));
                assert_eq!(u.shields, shields);
            }
            assert!(sim.apply_edit(PlayerId::BENCH, &Edit::Heal(id)));
            let u = sim.units.get(id).unwrap();
            assert_eq!(u.hull[0], u.hull[1]);
            assert_eq!(u.shields, crate::world::Shields::full(shields.max, directional));
        }
    }

    #[test]
    fn absolute_hull_caps_immortal_floor_and_rejects_nonlive_targets() {
        let s = setup(MapDef::empty());
        let mut sim = Sim::from_setup(&s);
        let id = sim.spawn_def(
            s.content.key("fx_frigate").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE),
        ).unwrap();
        let half = Fixed::ONE / Fixed::from_int(2);
        let u = sim.units.get_mut(id).unwrap();
        u.hull = [half, half];
        u.flags = u.flags.with(UnitFlags::IMMORTAL, true);
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, Fixed::from_bits(i64::MIN))));
        assert_eq!(sim.units.get(id).unwrap().hull, [half, half]);
        // Even a retained zero-hull row cannot be resurrected by the edit.
        sim.units.get_mut(id).unwrap().hull[0] = Fixed::ZERO;
        assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, Fixed::ONE)));
        assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::ZERO);
    }

    #[test]
    fn present_passes_through_and_mission_edits() {
        use crate::command::AlertState;
        use crate::present::{Presentation, Spot};
        let s = setup(MapDef::empty());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        WorldSource::step(&mut sim, &[spawn(0, &db, "fx_frigate", 1, v(0, 0, 0))]);
        let id = EntityId(1);
        let script = |seq, e| cmd(PlayerId::SCRIPT, seq, CommandKind::Edit(e));
        let shot = Presentation::Shot {
            from: Spot::Entity(id),
            at: Spot::Path("intro".into()),
            seconds: Fixed::from_int(3),
        };
        let out = WorldSource::step(
            &mut sim,
            &[
                script(0, Edit::Present(shot.clone())),
                script(1, Edit::Subsystem(id, Subsystem::Engines, false)),
                script(2, Edit::Alert(id, AlertState::Red)),
            ],
        );
        assert!(
            out.events.contains(&SimEvent::Present(shot)),
            "{:?}",
            out.events
        );
        assert!(
            sim.unit(id).unwrap().flags.contains(UnitFlags::ENGINES_OFF),
            "Subsystem(Engines) acts as Engines"
        );
        assert!(
            !out.events.contains(&SimEvent::Rejected {
                player: PlayerId::SCRIPT,
                seq: 2
            }),
            "Alert is accepted (LUA-32)"
        );
        WorldSource::step(
            &mut sim,
            &[script(0, Edit::Subsystem(id, Subsystem::Weapons, false))],
        );
        assert!(sim.unit(id).unwrap().flags.contains(UnitFlags::WEAPONS_OFF));
        // Edits are for scripts and the bench: a player cannot present.
        let out = WorldSource::step(
            &mut sim,
            &[cmd(
                PlayerId(0),
                0,
                CommandKind::Edit(Edit::Present(Presentation::StopMusic)),
            )],
        );
        assert!(!out.events.iter().any(|x| matches!(x, SimEvent::Present(_))));
        assert!(out.events.contains(&SimEvent::Rejected {
            player: PlayerId(0),
            seq: 0
        }));
    }

    #[test]
    fn bad_commands_are_rejected() {
        let s = setup(sta_content::fake::two_bases());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        // 2: player 0's cruiser, 3: player 1's frigate, killed at once.
        WorldSource::step(
            &mut sim,
            &[
                spawn(0, &db, "fx_cruiser", 0, v(0, 0, 0)),
                spawn(1, &db, "fx_frigate", 1, v(100, 0, 0)),
            ],
        );
        WorldSource::step(
            &mut sim,
            &[cmd(
                PlayerId::BENCH,
                2,
                CommandKind::Edit(Edit::Kill(EntityId(3))),
            )],
        );
        let to = v(500, 0, 500);
        let nothing = Edit::Spawn {
            odf: ContentKey::NONE,
            player: PlayerId(0),
            pos: to,
            heading: (Fixed::ZERO, Fixed::ONE),
        };
        let cmds = [
            mv(0, 0, &[3], to),                                              // dead
            mv(0, 1, &[1], to), // the moon: neutral, cannot move
            mv(1, 0, &[2], to), // foreign
            cmd(PlayerId(0), 2, CommandKind::Edit(Edit::Kill(EntityId(2)))), // players may not edit
            cmd(
                PlayerId::BENCH,
                0,
                CommandKind::Edit(Edit::Kill(EntityId(3))),
            ), // already dead
            cmd(
                PlayerId::BENCH,
                1,
                CommandKind::Edit(Edit::Kill(EntityId(99))),
            ), // never was
            spawn(2, &db, "fx_beam", 0, to), // a weapon, not a unit
            cmd(PlayerId::BENCH, 3, CommandKind::Edit(nothing)), // no definition
            mv(0, 3, &[3, 2], to), // one dead, one fine: applies
        ];
        let out = WorldSource::step(&mut sim, &cmds);
        let rejected: Vec<_> = out
            .events
            .iter()
            .filter_map(|e| match e {
                SimEvent::Rejected { player, seq } => Some((player.0, *seq)),
                _ => None,
            })
            .collect();
        assert_eq!(
            rejected,
            [
                (0, 0),
                (0, 1),
                (0, 2),
                (1, 0),
                (255, 0),
                (255, 1),
                (255, 2),
                (255, 3)
            ]
        );
        assert_eq!(out.events.len(), rejected.len());
        assert_eq!(sim.unit(EntityId(2)).unwrap().target, Some(to));
        // A sim without content cannot spawn from it.
        let mut bare = Sim::new(1);
        let out = WorldSource::step(&mut bare, &[spawn(0, &db, "fx_cruiser", 0, to)]);
        assert_eq!(
            out.events,
            [SimEvent::Rejected {
                player: PlayerId::BENCH,
                seq: 0
            }]
        );
    }

    /// Views show the entities as they are, and spawned craft fly on their
    /// definition's movement.
    #[test]
    fn views_match_the_entities() {
        let s = setup(sta_content::fake::two_bases());
        let db = Arc::clone(&s.content);
        let mut sim = Sim::from_setup(&s);
        let first = WorldSource::step(&mut sim, &[spawn(0, &db, "fx_cruiser", 1, v(0, 0, -1000))]);
        assert_eq!(
            first.events,
            [
                SimEvent::Spawned { id: EntityId(1) },
                SimEvent::Spawned { id: EntityId(2) }
            ]
        );
        let to = v(0, 0, 600);
        WorldSource::step(&mut sim, &[mv(1, 0, &[2], to)]);
        let mut arrived = false;
        for t in 0..30 * 30 {
            let out = WorldSource::step(&mut sim, &[]);
            assert_eq!(
                // Autonomy joins the view in the sim, not on the entity.
                out.view.units.iter().cloned().map(|mut u| { u.autonomy = None; u }).collect::<Vec<_>>(),
                sim.units.iter().map(Entity::view).collect::<Vec<_>>()
            );
            let c = out.view.unit(EntityId(2)).unwrap();
            if t == 30 {
                // A second in: under way, no faster than its definition allows.
                assert!(
                    c.speed > Fixed::ZERO && c.speed <= Fixed::from_int(140),
                    "{:?}",
                    c.speed
                );
            }
            if sim.unit(EntityId(2)).unwrap().target.is_none() {
                arrived = true;
                break;
            }
        }
        assert!(arrived, "never arrived");
        let view = sim.view();
        let c = view.unit(EntityId(2)).unwrap();
        assert_eq!(
            (c.def, c.owner, c.pos, c.speed),
            (db.key("fx_cruiser").unwrap(), PlayerId(1), to, Fixed::ZERO)
        );
        assert_eq!(c.hull, [Fixed::from_int(800); 2]);
        assert_eq!(c.shields, [[Fixed::from_int(400); 2]; 4]);
        assert_eq!(c.flags, UnitFlags::SELECTABLE);
        assert_eq!(c.progress, None);
        let moon = view.unit(EntityId(1)).unwrap();
        assert_eq!(
            (moon.owner, moon.hull, moon.speed),
            (NEUTRAL, [Fixed::ZERO; 2], Fixed::ZERO)
        );
    }
}
