//! Section digests (SIM-31, NET_DECISIONS N6): one digest per section of the
//! sim's state, beside [`Sim::digest`], so peers that disagree can say where
//! the states first differ instead of exchanging a state dump.
//!
//! The sections, and what each holds:
//!
//! | section | state |
//! |---|---|
//! | `roster` | tick, content hash, seats and teams, AI-controlled seats (once any), who exists (id, kind, definition, owner), labels, craft names (once any), perceived owners, eliminations, pending start-effect rows |
//! | `movement` | position, heading, speed, turn rate, target and movement stats of every entity; queued waypoints and formations; map confinement; Armada I wormhole links; nebulae a mission moved or removed; Armada I asteroid belts; Armada II family mine arrays |
//! | `combat` | hull, shields, status flags, unit crew; weapon mounts, shots and attack orders; point defence; special energy and cloaks; craft autonomy levels; subsystem switches and damage; yard lines and the yards a computer's ship gave up; the enemies the stuck-order watch gave up and the idle craft's own picks |
//! | `economy` | stock, nodes, freighters, personnel; yard queues, rig deploys and rallies; build progress |
//! | `rng` | the sim generator |
//!
//! Every part of the state [`Sim::digest`] covers is in exactly one section,
//! so the full digest differs only if some section does, and it covers all that the sections do: it is the one
//! peers compare each turn, the sections only say where. `Sim::digest` hashes
//! the AI seats (once any exist) beside the players, as the roster does. A
//! system added to the digest picks its section here (the exhaustive `Entity` destructuring below breaks
//! the build when an entity field is added without one).
//!
//! A section digest is FNV-1a over its fields in a fixed order, each section
//! starting from its own name, so equal values in two sections do not collide.
//! Platform-independent like the full digest (fixed point, integers only).

use crate::world::{Entity, Fnv};
use crate::{EntityId, Fixed, Sim, Vec3};

/// One digest per section of a [`Sim`]'s state (module docs: the list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SectionDigests {
    pub roster: u64,
    pub movement: u64,
    pub combat: u64,
    pub economy: u64,
    pub rng: u64,
}

impl SectionDigests {
    /// The section names, in the order of [`SectionDigests::values`].
    pub const NAMES: [&'static str; 5] = ["roster", "movement", "combat", "economy", "rng"];

    /// The digests in [`SectionDigests::NAMES`] order.
    pub fn values(&self) -> [u64; 5] {
        [self.roster, self.movement, self.combat, self.economy, self.rng]
    }

    /// `(name, digest)` pairs.
    pub fn named(&self) -> [(&'static str, u64); 5] {
        let v = self.values();
        std::array::from_fn(|i| (Self::NAMES[i], v[i]))
    }

    /// The names of the sections whose digests differ from `other`'s, in order.
    pub fn differing(&self, other: &SectionDigests) -> Vec<&'static str> {
        self.named().into_iter().zip(other.values()).filter(|((_, a), b)| a != b).map(|((n, _), _)| n).collect()
    }
}

/// Fails to compile when `Entity` gains a field: give it a section below.
fn _every_entity_field_has_a_section(e: &Entity) {
    let Entity { id: _, kind: _, mobile_station: _, def: _, owner: _, pos: _, heading: _, speed: _, omega: _, a1_flight: _, borg: _, attitude: _, target: _, stats: _, hull: _, shields: _, crew: _, flags: _, progress: _ } = e;
}

/// Fails to compile when `Sim` gains a field: decide its section (or that it is
/// not in the digest) here and in `Sim::digest`.
fn _every_sim_field_is_decided(s: &Sim) {
    let Sim {
        tick: _, clock: _, rng: _, units: _, labels: _, craft_names: _, players: _, ai_seats: _, plan_skips_tech: _, ai_levels: _, base_sites: _, script_order: _, mine_cast: _, idle_seats: _, scripted_mission: _, ai_team: _, content: _, directors_cut: _, match_warp_off: _, match_switches: _, map_depth: _, starts: _, map_objects: _, regions: _, a1_hero_flags: _,
        bounds: _, confinement: _, perception: _, events: _, weapons: _, movement: _, black_hole_drift: _, a1_maneuvers: _, a1_exploration: _, scout_plans: _, ship_upgrades: _, economy: _,
        production: _, victory: _, collect_latinum: _, match_flags: _, planet_majority: _, defended_planets: _, assault: _, disabled_map_lights: _, specials: _, automatic_specials: _, threat_peaks: _, retreat_spots: _, autonomy: _, attack_modes: _, flyby_runs: _, ferengi: _, start_effects: _, replacements: _, warp_ins: _, ranks: _, fleet_ops4: _, nav: _, subsystems: _, zero_shield_holds: _, attrs: _, scripted: _, switches: _, relations: _, team_changes: _, owner_changes: _, appearance_factions: _, approach_warp: _, engagement: _, invalid_targets: _, enemy_of_all: _, last_special_beneficial: _, watchdog: _, colonies: _, transports: _, recrew: _, repairs: _, recycles: _, nebula_shields: _, alerts: _, mission_switches: _, script_paused: _, held_orders: _, groups: _, dying: _, gone_objects: _, over_stations: _, death_rings: _, wormhole_links: _, region_states: _, wormhole_transit: _, belts: _, mine_arrays: _, script_objects: _, craft_systems: _, script_draw: _, last_races: _, game_speed_setting: _,
    } = s;
}

fn start(name: &str) -> Fnv {
    let mut h = Fnv::new();
    h.str(name);
    h
}

impl Sim {
    /// A digest per section of the state; see the [module](crate::digest).
    pub fn section_digests(&self) -> SectionDigests {
        SectionDigests {
            roster: self.roster_digest(),
            movement: self.movement_digest(),
            combat: self.combat_digest(),
            economy: self.economy_digest(),
            rng: {
                let mut h = start("rng");
                h.u64(self.rng.0);
                h.0
            },
        }
    }

    fn roster_digest(&self) -> u64 {
        let mut h = start("roster");
        h.u64(self.tick);
        h.u64(self.content.as_ref().map_or(0, |c| c.hash()));
        h.u64(self.players.len() as u64);
        for &(p, t) in &self.players {
            h.u64(p.0 as u64);
            h.u64(t.0 as u64);
        }
        // Which seats are AI-controlled is rules state (tech gate, passive
        // economy, start helpers); only hashed once any exists.
        if !self.ai_seats.is_empty() {
            h.str("ai_seats");
            h.u64(self.ai_seats.len() as u64);
            for p in &self.ai_seats {
                h.u64(p.0 as u64);
            }
        }
        self.hash_idle_seats(&mut h);
        self.hash_plan_skips_tech(&mut h);
        self.base_sites.hash_into(&mut h);
        self.hash_ai_team(&mut h);
        h.u64(self.units.next_id().0 as u64);
        h.u64(self.units.len() as u64);
        for e in self.units.iter() {
            h.u64(e.id.0 as u64);
            h.u64(e.kind as u64);
            h.u64(e.def.0 as u64);
            h.u64(e.owner.0 as u64);
        }
        h.u64(self.labels.len() as u64);
        for (id, label) in self.labels.iter() {
            h.u64(id.0 as u64);
            h.str(label);
        }
        if !self.craft_names.is_empty() {
            self.craft_names.hash_into(&mut h);
        }
        h.u64(self.perception.len() as u64);
        for (id, owner) in self.perception.iter() {
            h.u64(id.0 as u64);
            h.u64(owner.0 as u64);
        }
        if !self.victory.is_empty() {
            self.victory.hash_into(&mut h);
        }
        if let Some(mode) = &self.collect_latinum {
            mode.hash_into(&mut h);
        }
        self.hash_match_flags(&mut h);
        self.hash_a1_hero_flags(&mut h);
        self.hash_defended_planets(&mut h);
        if let Some(mode) = &self.assault {
            mode.hash_into(&mut h);
        }
        if let Some(mode) = &self.planet_majority {
            mode.hash_into(&mut h);
        }
        // SIM-28: pending expiry and replacement of start helpers decide who
        // will exist, so they belong with the roster.
        if !self.start_effects.is_empty() {
            self.start_effects.hash_into(&mut h);
        }
        if !self.replacements.is_empty() {
            self.replacements.hash_into(&mut h);
        }
        if !self.warp_ins.is_empty() {
            self.warp_ins.hash_into(&mut h);
        }
        self.ranks.hash_into(&mut h);
        self.fleet_ops4.hash_into(&mut h);
        h.0
    }

    fn movement_digest(&self) -> u64 {
        let mut h = start("movement");
        self.hash_directors_cut(&mut h);
        self.hash_match_warp(&mut h);
        self.hash_match_switches(&mut h);
        self.hash_map_depth(&mut h);
        for e in self.units.iter() {
            h.u64(e.id.0 as u64);
            for f in [e.pos.x, e.pos.y, e.pos.z, e.heading.0, e.heading.1, e.speed, e.omega] {
                h.fixed(f);
            }
            if let Some(flight) = e.a1_flight {
                flight.hash_into(&mut h);
            }
            if let Some(borg) = e.borg {
                borg.hash_into(&mut h);
            }
            if let Some(attitude) = e.attitude {
                attitude.hash_into(&mut h);
            }
            match e.target {
                Some(t) => {
                    h.u64(1);
                    for f in [t.x, t.y, t.z] {
                        h.fixed(f);
                    }
                }
                None => h.u64(0),
            }
            let s = &e.stats;
            for f in [s.max_speed, s.forward_accel, s.turn_omega, s.turn_alpha, s.turn_at_rest] {
                h.fixed(f);
            }
            if s.has_smooth_keys() {
                for f in s.smooth_fields() {
                    h.fixed(f);
                }
            }
        }
        self.movement.hash_into(&mut h);
        self.black_hole_drift.hash_into(&mut h);
        // SIM-76: movement groups (nothing is hashed before any group is created).
        self.groups.hash_into(&mut h);
        // SIM-36: crafts in warp on an attack approach.
        if !self.approach_warp.is_empty() {
            self.approach_warp.hash_into(&mut h);
        }
        // LUA-31: scripted warp speeds are movement state.
        self.hash_warp_overrides(&mut h);
        // LUA-41: the mission switches (nothing is hashed at the default).
        self.mission_switches.hash_into(&mut h);
        self.hash_script_pause(&mut h);
        self.confinement.hash_into(&mut h);
        // #1480: Armada I wormhole links (nothing is hashed before a gate exists).
        self.wormhole_links.hash_into(&mut h);
        // #1485: nebulae a mission moved or removed (nothing is hashed before one is).
        self.region_states.hash_into(&mut h);
        // #1481: Armada I gate animations and craft going through gates.
        self.wormhole_transit.hash_into(&mut h);
        // #1482: Armada I asteroid belts (nothing is hashed on a map without one).
        self.belts.hash_into(&mut h, &self.regions);
        // #2004: Armada II family mine arrays (nothing is hashed without one).
        self.mine_arrays.hash_into(&mut h);
        // #2028: engine fields missions wrote (nothing is hashed before one is).
        self.script_objects.hash_into(&mut h);
        // #2028 S1: craft-system fields missions wrote (nothing is hashed before one is).
        self.craft_systems.hash_into(&mut h);
        // #2028 H1: draw scales and seat colours missions wrote (nothing is hashed before one is).
        self.script_draw.hash_into(&mut h);
        // The race each planet last lived under (nothing is hashed before a planet has one).
        self.last_races.hash_into(&mut h);
        self.a1_exploration.hash_into(&mut h);
        self.scout_plans.hash_into(&mut h);
        h.0
    }

    fn combat_digest(&self) -> u64 {
        let mut h = start("combat");
        for e in self.units.iter() {
            h.u64(e.id.0 as u64);
            for f in e.hull.into_iter().chain(e.shields.now).chain([e.shields.max]) {
                h.fixed(f);
            }
            e.shields.hash_instance_facings(&mut h);
            h.u64(e.shields.directional as u64);
            h.u64(e.flags.0 as u64);
            match e.crew {
                Some([now, max]) => {
                    h.u64(1);
                    h.fixed(now);
                    h.fixed(max);
                }
                None => h.u64(0),
            }
        }
        if !self.weapons.is_empty() {
            self.weapons.hash_into(&mut h);
        }
        if !self.specials.is_empty() {
            self.specials.hash_into(&mut h, self.hash_fleet_cloak());
        }
        self.automatic_specials.hash_into(&mut h);
        self.threat_peaks.hash_into(&mut h);
        self.retreat_spots.hash_into(&mut h);
        self.over_stations.hash_into(&mut h);
        self.death_rings.hash_into(&mut h);
        // SIM-36: recent hits and shots decide assists.
        if !self.engagement.is_empty() {
            self.engagement.hash_into(&mut h);
        }
        if !self.invalid_targets.is_empty() {
            self.invalid_targets.hash_into(&mut h);
        }
        if !self.enemy_of_all.is_empty() {
            self.enemy_of_all.hash_into(&mut h);
        }
        if !self.last_special_beneficial.is_empty() {
            self.last_special_beneficial.hash_into(&mut h);
        }
        // SIM-38: autonomy decides assists and targets of opportunity.
        if !self.autonomy.is_empty() {
            self.autonomy.hash_into(&mut h);
        }
        self.hash_attack_modes(&mut h);
        // LUA-32: alert levels gate fire and assists (nothing is hashed at the default).
        self.alerts.hash_into(&mut h);
        if !self.subsystems.is_empty() {
            self.subsystems.hash_into(&mut h);
        }
        if !self.zero_shield_holds.is_empty() {
            self.zero_shield_holds.hash_into(&mut h);
        }
        // #1100: the dying phases decide when units are removed (nothing is hashed without any).
        if !self.dying.is_empty() {
            self.dying.hash_into(&mut h);
        }
        if !self.scripted.is_empty() {
            self.scripted.hash_into(&mut h);
        }
        if !self.switches.is_empty() {
            self.switches.hash_into(&mut h);
        }
        // SIM-46: transport orders, parties in flight, shield holds.
        if !self.transports.is_empty() {
            self.transports.hash_into(&mut h);
        }
        if !self.recrew.is_empty() {
            self.recrew.hash_into(&mut h);
        }
        if !self.repairs.is_empty() {
            self.repairs.hash_into(&mut h);
        }
        // What decides later orders and is not seen in positions: the yards a computer's ship gave up, the enemies
        // the stuck-order watch ended attacks on and the idle craft's own picks (nothing is hashed without any).
        self.repairs.hash_unreached(&mut h);
        self.watchdog.hash_picks(&mut h);
        self.repairs.hash_trip_marks(&mut h);
        self.recycles.hash_into(&mut h);
        self.nebula_shields.hash_into(&mut h);
        if !self.relations.is_empty() {
            self.relations.hash_into(&mut h);
        }
        if !self.attrs.is_empty() {
            self.attrs.hash_into(&mut h);
        }
        h.0
    }

    fn economy_digest(&self) -> u64 {
        let mut h = start("economy");
        self.ferengi.hash_into(&mut h);
        for e in self.units.iter() {
            match e.progress {
                Some(p) => {
                    h.u64(1);
                    h.fixed(p);
                }
                None => h.u64(0),
            }
        }
        if !self.economy.is_empty() {
            self.economy.hash_into(&mut h);
        }
        if self.production.has_digest_state() {
            self.production.hash_into(&mut h);
        }
        self.production.hash_build_time(&mut h);
        self.production.hash_memory(&mut h);
        // SIM-30: population and crew income feed the economy.
        if !self.colonies.is_empty() {
            self.colonies.hash_into(&mut h);
        }
        h.0
    }
}

/// One itemised value of a section's state (NET-06): what a developer reads
/// to see which entity and field two diverged sims disagree on.
///
/// Rows come in a fixed order (entity id, then field order of the section), so
/// two sims' rows can be merged by key. State without an entity (the sim
/// generator, per-player stock, queued waypoints, shots, yards ...) that this
/// package does not itemise appears as one row per subsystem whose value is
/// that subsystem's own hash, with `entity: None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRow {
    pub entity: Option<EntityId>,
    pub field: String,
    pub value: String,
}

fn fx(f: Fixed) -> String {
    format!("{:.4} (raw {})", f.to_f32(), f.to_bits())
}

fn v3(v: Vec3) -> [Fixed; 3] {
    [v.x, v.y, v.z]
}

impl Sim {
    /// The itemised state of one section (a name in [`SectionDigests::NAMES`]);
    /// `None` for any other name. Two sims whose section digests are equal
    /// have equal rows, and two whose digests differ have rows that differ in
    /// at least one value (up to hash collisions).
    pub fn section_rows(&self, section: &str) -> Option<Vec<StateRow>> {
        let mut rows = Vec::new();
        let mut row = |entity: Option<EntityId>, field: &str, value: String| {
            rows.push(StateRow { entity, field: field.to_owned(), value });
        };
        let block = |name: &str, f: &dyn Fn(&mut Fnv)| {
            let mut h = start(name);
            f(&mut h);
            format!("{:#018x}", h.0)
        };
        match section {
            "roster" => {
                row(None, "tick", self.tick.to_string());
                row(None, "content hash", format!("{:#018x}", self.content.as_ref().map_or(0, |c| c.hash())));
                row(None, "players", format!("{:?}", self.players.iter().map(|&(p, t)| (p.0, t.0)).collect::<Vec<_>>()));
                if !self.ai_seats.is_empty() {
                    row(None, "ai seats", format!("{:?}", self.ai_seats.iter().map(|p| p.0).collect::<Vec<_>>()));
                }
                if !self.plan_skips_tech.is_empty() {
                    row(None, "plans skipping tech", format!("{:?}", self.plan_skips_tech.iter().map(|p| p.0).collect::<Vec<_>>()));
                }
                if !self.base_sites.is_empty() {
                    row(None, "computer base sites", format!("{:?}", self.base_sites.rows()));
                }
                if !self.ai_team.is_empty() {
                    row(None, "script AI-team flags", format!("{:?}", self.ai_team_rows().iter().map(|&(p, ai, human)| (p.0, ai, human)).collect::<Vec<_>>()));
                }
                if self.armada1() && !self.idle_seats.is_empty() {
                    row(None, "idle seats", format!("{:?}", self.idle_seats.iter().map(|p| p.0).collect::<Vec<_>>()));
                }
                row(None, "next entity id", self.units.next_id().0.to_string());
                row(None, "entity count", self.units.len().to_string());
                for e in self.units.iter() {
                    row(Some(e.id), "kind", format!("{:?}", e.kind));
                    row(Some(e.id), "def", e.def.0.to_string());
                    row(Some(e.id), "owner", e.owner.0.to_string());
                }
                for (id, label) in self.labels.iter() {
                    row(Some(id), "label", format!("{label:?}"));
                }
                for (id, name) in self.craft_names.iter() {
                    row(Some(id), "craft name", format!("row {} repeat {}", name.row, name.repeat));
                }
                for (id, owner) in self.perception.iter() {
                    row(Some(id), "perceived owner", owner.0.to_string());
                }
                if !self.victory.is_empty() {
                    row(None, "victory (hash)", block("victory", &|h| self.victory.hash_into(h)));
                }
                if !self.start_effects.is_empty() {
                    row(None, "start effects (hash)", block("start_effects", &|h| self.start_effects.hash_into(h)));
                }
                if !self.replacements.is_empty() {
                    row(None, "replacement weapons (hash)", block("replaceweapon", &|h| self.replacements.hash_into(h)));
                }
                if !self.warp_ins.is_empty() {
                    row(None, "replacement results warping in (hash)", block("warp_in", &|h| self.warp_ins.hash_into(h)));
                }
            }
            "movement" => {
                for e in self.units.iter() {
                    let id = Some(e.id);
                    row(id, "pos", v3(e.pos).map(fx).join(", "));
                    row(id, "heading", format!("{}, {}", fx(e.heading.0), fx(e.heading.1)));
                    row(id, "speed", fx(e.speed));
                    row(id, "omega", fx(e.omega));
                    row(id, "target", e.target.map_or("none".into(), |t| v3(t).map(fx).join(", ")));
                    let s = &e.stats;
                    let stats = [s.max_speed, s.forward_accel, s.turn_omega, s.turn_alpha, s.turn_at_rest];
                    row(id, "stats", stats.map(fx).join(", "));
                    if s.has_smooth_keys() {
                        row(id, "smooth stats", s.smooth_fields().into_iter().map(fx).collect::<Vec<_>>().join(", "));
                    }
                }
                for (id, v) in self.warp_overrides() {
                    row(Some(id), "warp speed (script)", fx(v));
                }
                if !self.mission_switches.is_default() {
                    row(None, "mission switches (script)", format!("{:?}", self.mission_switches));
                }
                if self.script_paused || self.tick != self.clock {
                    row(None, "script pause", format!("{}, game clock {}", if self.script_paused { "on" } else { "off" }, self.clock));
                }
                if !self.wormhole_links.is_empty() {
                    row(None, "wormhole links (hash)", block("wormhole links", &|h| self.wormhole_links.hash_into(h)));
                }
                if !self.region_states.is_empty() {
                    row(None, "region state", format!("{:?}", self.region_states.to_rec().rows));
                }
                if !self.belts.is_empty() {
                    row(None, "asteroid belts (hash)", block("asteroid belts", &|h| self.belts.hash_into(h, &self.regions)));
                }
                if !self.mine_arrays.is_empty() {
                    row(None, "mine arrays (hash)", block("mine arrays", &|h| self.mine_arrays.hash_into(h)));
                }
                if !self.script_objects.is_empty() {
                    row(None, "script-written objects (hash)", block("script objects", &|h| self.script_objects.hash_into(h)));
                }
                if !self.craft_systems.is_empty() {
                    row(None, "script-written craft systems (hash)", block("craft systems", &|h| self.craft_systems.hash_into(h)));
                }
                if !self.script_draw.is_empty() {
                    row(None, "script-written draw scales and seat colours (hash)", block("script draw", &|h| self.script_draw.hash_into(h)));
                }
                if !self.last_races.is_empty() {
                    row(None, "planets' last races", format!("{:?}", self.last_races.rows()));
                }
                if !self.wormhole_transit.is_empty() {
                    row(None, "wormhole transit (hash)", block("wormhole transit", &|h| self.wormhole_transit.hash_into(h)));
                }
                for (id, course) in self.movement.rows() {
                    row(Some(id), "formation", course.formation.to_string());
                    row(Some(id), "waypoints", course.waypoints.iter().map(|w| v3(*w).map(fx).join(", ")).collect::<Vec<_>>().join("; "));
                }
                for (id, velocity) in self.black_hole_drift.to_rows() {
                    row(Some(id), "black-hole drift velocity", v3(velocity).map(fx).join(", "));
                }
                let mut group_rows: Vec<(EntityId, String)> = Vec::new();
                for g in self.groups.iter() {
                    let dest = v3(g.destination).map(fx).join(", ");
                    for m in &g.members {
                        let off = v3(m.offset).map(fx).join(", ");
                        group_rows.push((
                            m.entity,
                            format!(
                                "id={} form={:?} leader={} mode={:?} slot={} rank={} dest=({dest}) offset=({off}) pace=({}, {})",
                                g.id.0,
                                g.formation,
                                g.leader.0,
                                g.mode,
                                m.slot,
                                m.rank,
                                fx(g.min_cruise_speed),
                                fx(g.min_warp_speed),
                            ),
                        ));
                    }
                }
                for g in self.groups.iter() {
                    for f in &g.files {
                        let p = |at| v3(at).map(fx).join(", ");
                        group_rows.push((g.leader, format!("id={} file from=({}) to=({}) gap={}", g.id.0, p(f.from), p(f.to), fx(f.gap))));
                    }
                }
                for (id, points) in self.groups.filed() {
                    let points: Vec<String> = points.iter().map(|&p| v3(p).map(fx).join(", ")).collect();
                    group_rows.push((id, format!("points in a file=({})", points.join(") ("))));
                }
                group_rows.sort_by_key(|(id, _)| *id);
                for (id, value) in group_rows {
                    row(Some(id), "group", value);
                }
                row(None, "map confinement (hash)", block("confinement", &|h| self.confinement.hash_into(h)));
                if !self.a1_exploration.is_empty() {
                    row(None, "Armada I exploration (hash)", block("exploration", &|h| self.a1_exploration.hash_into(h)));
                }
                if !self.scout_plans.rows().is_empty() {
                    row(None, "scouting plans (hash)", block("scout-plans", &|h| self.scout_plans.hash_into(h)));
                }
            }
            "combat" => {
                for e in self.units.iter() {
                    let id = Some(e.id);
                    row(id, "hull", format!("{} / {}", fx(e.hull[0]), fx(e.hull[1])));
                    row(id, "shields", e.shields.now.map(fx).join(", "));
                    row(id, "shields max", fx(e.shields.max));
                    row(id, "shields directional", e.shields.directional.to_string());
                    row(id, "flags", format!("{:#04x}", e.flags.0));
                    row(id, "crew", e.crew.map_or("none".into(), |[n, m]| format!("{} / {}", fx(n), fx(m))));
                }
                if !self.weapons.is_empty() {
                    row(None, "weapons, shots, point defence (hash)", block("weapons", &|h| self.weapons.hash_into(h)));
                }
                if !self.specials.is_empty() {
                    row(
                        None,
                        "specials and cloaks (hash)",
                        block("specials", &|h| {
                            self.specials.hash_into(h, self.hash_fleet_cloak())
                        }),
                    );
                }
                if !self.threat_peaks.is_empty() {
                    row(None, "threat peaks", format!("{:?}", self.threat_peaks.rows()));
                }
                if !self.retreat_spots.is_empty() {
                    row(None, "retreat spots", format!("{:?}", self.retreat_spots.rows()));
                }
                if !self.over_stations.is_empty() {
                    row(None, "craft over stations", format!("{:?}", self.over_stations.rows()));
                }
                if !self.death_rings.is_empty() {
                    row(None, "death shockwaves and last attackers", format!("{:?}", self.death_rings.rec()));
                }
                if !self.automatic_specials.is_empty() {
                    row(None, "automatic special weapon schedule (hash)", block("automatic specials", &|h| self.automatic_specials.hash_into(h)));
                }
                if !self.autonomy.is_empty() {
                    row(None, "autonomy levels (hash)", block("autonomy", &|h| self.autonomy.hash_into(h)));
                }
                for (id, level) in self.alerts.levels() {
                    row(Some(id), "alert (script)", format!("{level:?}"));
                }
                if !self.alerts.is_default() {
                    row(None, "alert levels, enemy hits, ally attacks (hash)", block("alerts", &|h| self.alerts.hash_into(h)));
                }
                if !self.scripted.is_empty() {
                    row(None, "scripted orders (hash)", block("scripted", &|h| self.scripted.hash_into(h)));
                }
                if !self.transports.is_empty() {
                    row(None, "transports, parties in flight, shield holds (hash)", block("transports", &|h| self.transports.hash_into(h)));
                }
                if !self.zero_shield_holds.is_empty() {
                    row(None, "shield zero holds (hash)", block("shield-zero-holds", &|h| self.zero_shield_holds.hash_into(h)));
                }
                if !self.relations.is_empty() {
                    row(None, "mission relations (hash)", block("relations", &|h| self.relations.hash_into(h)));
                }
                if !self.switches.is_empty() {
                    row(None, "per-craft switches (hash)", block("switches", &|h| self.switches.hash_into(h)));
                }
                // SIM-55: itemised, one row per unit with a switched-off or damaged system.
                for (id, r) in self.subsystems.to_rows() {
                    row(Some(id), "subsystems (off bits, damage)", format!("{:#04x}{}, {:?}", r.off, if r.derelict { ", derelict" } else { "" }, r.damage.map(|d| fx(Fixed::from_bits(d)))));
                }
                // SIM-54: itemised mission-set names and races.
                let a = self.attrs.view();
                for (id, r) in &a.races {
                    row(Some(*id), "race (script)", format!("{r:?}"));
                }
                for (p, r) in &a.player_races {
                    row(None, "player race (script)", format!("{} {r:?}", p.0));
                }
            }
            "economy" => {
                for e in self.units.iter() {
                    row(Some(e.id), "build progress", e.progress.map_or("none".into(), fx));
                }
                if !self.economy.is_empty() {
                    row(None, "stock, nodes, freighters, personnel (hash)", block("economy", &|h| self.economy.hash_into(h)));
                }
                if self.production.has_digest_state() {
                    row(None, "yards, rigs, rallies (hash)", block("production", &|h| self.production.hash_into(h)));
                }
                if self.production.memory_rec() != Default::default() {
                    row(None, "builds that are over, by producer", format!("{:?}", self.production.memory_rec()));
                }
                if !self.colonies.is_empty() {
                    row(None, "planet population, colony orders (hash)", block("colonies", &|h| self.colonies.hash_into(h)));
                }
            }
            "rng" => row(None, "generator state", format!("{:#018x}", self.rng.0)),
            _ => return None,
        }
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, CommandKind, Order};
    use crate::{Fixed, MoveStats, PlayerId, Vec3, WorldSource};

    fn v(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    fn sim() -> Sim {
        let mut sim = Sim::new(1);
        let stats = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
        let a = sim.spawn(0, v(0, 0), (Fixed::ZERO, Fixed::ONE), stats);
        sim.spawn(1, v(1000, 0), (-Fixed::ONE, Fixed::ZERO), stats);
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![a], to: v(500, -300), queue: false, mode: None }) }]);
        for _ in 0..40 {
            sim.step(&[]);
            sim.rng.next_u64();
        }
        sim
    }

    /// The sections that differ after `change`, and whether the full digest did. The full digest is the one peers
    /// compare each turn, so it has to move whenever a section does: every test that goes through here checks it.
    fn effect(change: impl FnOnce(&mut Sim)) -> (Vec<&'static str>, bool) {
        let before = sim();
        let mut after = before.clone();
        change(&mut after);
        let sections = before.section_digests().differing(&after.section_digests());
        let full = before.digest() != after.digest();
        assert_eq!(full, !sections.is_empty(), "the full digest and the sections {sections:?} must move together");
        (sections, full)
    }

    #[test]
    fn deterministic_and_pinned() {
        assert_eq!(sim().section_digests(), sim().section_digests());
        // Equal on every platform (fixed point, integer hashing).
        assert_eq!(sim().section_digests().values(), PINNED, "{:#x?}", sim().section_digests().values());
    }

    /// Measured once on this scenario; a change here is a change of a section's
    /// meaning and goes with a note in the PR, like the pinned full digest.
    const PINNED: [u64; 5] = [0x152b_54c2_e0ee_8e52, 0xab80_c411_9972_840f, 0x7dce_5ffd_36e3_d6b0, 0xb514_87e8_d035_289e, 0xcc8f_d429_d225_a655];

    /// SIM-30: the layout of the colony hash (a planet row and an active colonizing
    /// ship) is pinned through the full digest of the sample (colony state is in the full
    /// digest and in the economy section); PINNED above is
    /// untouched.
    #[test]
    fn a_colony_with_an_active_colonizing_ship_is_pinned() {
        let mut s = sim();
        s.colonies = crate::colony::Colonies::sample_for_test();
        assert_eq!(s.digest(), COLONY_DIGEST, "{:#x}", s.digest());
        assert_ne!(s.digest(), sim().digest());
    }

    const COLONY_DIGEST: u64 = 0x3311_80b9_9196_2def;

    /// SIM-46: the layout of the transporter hash (a transport, a party in flight and
    /// two shield holds) is pinned through the full digest of the sample, which is
    /// also in the combat section; PINNED and COLONY_DIGEST above are untouched
    /// (a sim that never transports hashes nothing new).
    #[test]
    fn live_transport_state_is_pinned() {
        let mut s = sim();
        s.transports = crate::combat::boarding::Transports::sample_for_test();
        assert_eq!(s.digest(), TRANSPORT_DIGEST, "{:#x}", s.digest());
        assert_ne!(s.digest(), sim().digest());
        assert_eq!(sim().section_digests().differing(&s.section_digests()), ["combat"]);
    }

    const TRANSPORT_DIGEST: u64 = 0x8050_ac8a_c814_2a27;

    #[test]
    fn a_set_autonomy_level_changes_the_combat_section_and_the_full_digest() {
        let before = sim();
        let mut after = before.clone();
        let id = after.units.iter().next().unwrap().id;
        after.autonomy.set_for_test(id, [2, 0]);
        assert_eq!(before.section_digests().differing(&after.section_digests()), ["combat"]);
        assert_ne!(before.digest(), after.digest());
    }

    /// What a retreat and the stuck-order watch remember for later orders is in the combat section; without any of it
    /// a world hashes as before.
    #[test]
    fn given_up_yards_and_enemies_and_own_picks_are_in_the_combat_section() {
        let ids: Vec<EntityId> = sim().units.iter().map(|u| u.id).collect();
        let (a, b) = (ids[0], ids[1]);
        let cases: [fn(&mut Sim, EntityId, EntityId); 4] = [
            |s, a, b| assert!(s.repairs.restore_unreached(vec![(a, b, v(3, 4), 7)], &s.units)),
            |s, a, b| s.watchdog.give_up_for_test(a, b, v(3, 4)),
            |s, a, b| s.watchdog.picked(a, crate::watchdog::OwnPick { enemy: b, named: false }),
            |s, a, _| s.repairs.mark_trip(a),
        ];
        for (i, case) in cases.into_iter().enumerate() {
            let (sections, full) = effect(|s| case(s, a, b));
            assert_eq!(sections, ["combat"], "case {i}");
            assert!(full, "case {i}: peers compare the full digest");
        }
    }

    #[test]
    fn a_moved_unit_changes_the_movement_section_and_no_other() {
        let (sections, full) = effect(|s| s.units.iter_mut().next().unwrap().pos.x = Fixed::from_int(77));
        assert_eq!(sections, ["movement"]);
        assert!(full);
    }

    #[test]
    fn each_kind_of_state_changes_its_own_section_only() {
        type Change = Box<dyn FnOnce(&mut Sim)>;
        let cases: Vec<(&str, Change, &str)> = vec![
            ("hull", Box::new(|s| s.units.iter_mut().next().unwrap().hull[0] = Fixed::from_int(5)), "combat"),
            ("shields", Box::new(|s| s.units.iter_mut().next().unwrap().shields.max = Fixed::from_int(5)), "combat"),
            ("flags", Box::new(|s| s.units.iter_mut().next().unwrap().flags = crate::view::UnitFlags::default()), "combat"),
            ("crew", Box::new(|s| s.units.iter_mut().next().unwrap().crew = Some([Fixed::ONE; 2])), "combat"),
            ("subsystems", Box::new(|s| { let id = s.units.iter().next().unwrap().id; s.subsystems.set_off_for_test(id); }), "combat"),
            ("script race", Box::new(|s| { let id = s.units.iter().next().unwrap().id; s.attrs.set_race(id, "x"); }), "combat"),
            ("owner", Box::new(|s| s.units.iter_mut().next().unwrap().owner = PlayerId(1)), "roster"),
            ("label", Box::new(|s| { let id = s.units.iter().next().unwrap().id; s.labels.insert(id, "x".into()); }), "roster"),
            ("progress", Box::new(|s| s.units.iter_mut().next().unwrap().progress = Some(Fixed::from_int(1))), "economy"),
            ("stock", Box::new(|s| s.economy.set_stock(PlayerId(0), [Fixed::from_int(9); 4])), "economy"),
            ("rng", Box::new(|s| { s.rng.next_u64(); }), "rng"),
            ("tick", Box::new(|s| { s.tick += 1; s.clock += 1; }), "roster"),
            ("ai seats", Box::new(|s| s.ai_seats.push(PlayerId(1))), "roster"),
            ("plan skips tech", Box::new(|s| s.plan_skips_tech.push(PlayerId(1))), "roster"),
            ("computer base site", Box::new(|s| s.base_sites.set(PlayerId(1), Vec3::ZERO)), "roster"),
            ("script AI-team flags", Box::new(|s| s.ai_team.push((PlayerId(1), crate::ai_team::AiTeamFlag { ai: true, lobby_human: false }))), "roster"),
        ];
        for (name, change, section) in cases {
            let (sections, full) = effect(change);
            assert_eq!(sections, [section], "{name}");
            assert!(full, "{name}: the full digest must differ too");
        }
    }

    #[test]
    fn section_rows_name_the_entity_and_field_that_changed() {
        let before = sim();
        let first = before.units.iter().next().unwrap().id;
        let mut after = before.clone();
        after.units.iter_mut().next().unwrap().pos.x = Fixed::from_int(77);
        after.units.iter_mut().next().unwrap().hull[0] = Fixed::from_int(5);
        let mut changed = Vec::new();
        for name in SectionDigests::NAMES {
            let (a, b) = (before.section_rows(name).unwrap(), after.section_rows(name).unwrap());
            assert_eq!(a.len(), b.len(), "{name}");
            for (x, y) in a.iter().zip(&b) {
                assert_eq!((x.entity, &x.field), (y.entity, &y.field));
                if x.value != y.value {
                    changed.push((name, x.entity, x.field.clone()));
                }
            }
            // Rows differ exactly where the section digest does.
            assert_eq!(a != b, before.section_digests().differing(&after.section_digests()).contains(&name), "{name}");
        }
        assert_eq!(changed, [("movement", Some(first), "pos".to_owned()), ("combat", Some(first), "hull".to_owned())]);
        assert!(before.section_rows("nope").is_none());
    }

    #[test]
    fn section_names_and_values_line_up() {
        let d = sim().section_digests();
        assert_eq!(d.named().map(|(n, _)| n), SectionDigests::NAMES);
        assert_eq!(d.named().map(|(_, x)| x), d.values());
        assert!(d.differing(&d).is_empty());
    }
}
