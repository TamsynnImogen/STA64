//! Fleet Operations 4 experience and promotion. The clean hook awards the
//! destroyed class's worth to a credited enemy craft and uses the owner's
//! race flag and cumulative experience to admit each authored rank (static).

mod collective;

use std::collections::BTreeMap;

use sta_content::{ContentDb, Profile, def::PromotionDef};
use sta_core::{EntityId, Fixed, PlayerId};

use crate::{Sim, SimEvent, economy::seat::scaled_amount, view::UnitFlags};
use crate::world::{Entities, EntityKind, Fnv, Table};

pub(crate) type RankProgressRec = Vec<(EntityId, Fixed)>;

#[derive(Debug, Clone, Default)]
pub(crate) struct RankProgress {
    personal: Table<Fixed>,
    pub(crate) collective: BTreeMap<PlayerId, CollectiveRank>,
    // Derived from the immutable class of each live entity. Rebuilt after loading.
    observed: u32,
    candidates: Vec<EntityId>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct CollectiveRank {
    pub(crate) level: u8,
    pub(crate) pool: Fixed,
}

impl Default for CollectiveRank {
    fn default() -> Self { Self { level: 1, pool: Fixed::ZERO } }
}

impl RankProgress {
    fn observe(&mut self, db: &ContentDb, units: &Entities) {
        let (list, next) = units.saved();
        if next == self.observed { return; }
        self.candidates.retain(|&id| units.contains(id));
        let first = list.partition_point(|u| u.id.0 < self.observed);
        self.candidates.extend(list[first..].iter().filter(|u| db.rank_family(u.def).is_some()).map(|u| u.id));
        self.observed = next;
    }

    /// Set a vessel's experience (not zero; a Roots script replace can leave it negative).
    pub(crate) fn insert(&mut self, id: EntityId, xp: Fixed) {
        self.personal.insert(id, xp);
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.personal.remove(id);
    }

    pub(crate) fn to_rec(&self) -> RankProgressRec {
        self.personal.iter().map(|(id, xp)| (id, *xp)).collect()
    }

    pub(crate) fn restore(rows: RankProgressRec, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        if !rows.is_empty() && (db.is_none_or(|db| !craft_earn_ranks(db.profile()))
            || rows.iter().any(|&(id, xp)| xp == Fixed::ZERO || units.get(id).is_none_or(|u| !vessel(u.kind))))
        {
            return None;
        }
        Some(Self { personal: Table::from_rows(rows)?, ..Default::default() })
    }

    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        if !self.collective.is_empty() {
            hash.str("collective-xp");
            hash.u64(self.collective.len() as u64);
            for (seat, state) in &self.collective {
                hash.u64(u64::from(seat.0));
                hash.u64(u64::from(state.level));
                hash.fixed(state.pool);
            }
        }
        if self.personal.is_empty() { return; }
        hash.str("fleet-ops-experience");
        hash.u64(self.personal.len() as u64);
        for (id, xp) in self.personal.iter() {
            hash.u64(u64::from(id.0));
            hash.fixed(*xp);
        }
    }
}

/// Whether a kill earns experience, and enough of it a rank.
fn craft_earn_ranks(profile: Profile) -> bool {
    match profile {
        // Read from the hooks, static.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The ranks are the hooks' own.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        // Ours.
        Profile::Native => false,
    }
}

fn vessel(kind: EntityKind) -> bool {
    matches!(kind, EntityKind::Craft | EntityKind::Station)
}

fn eligible(unit: &crate::world::Entity) -> bool {
    vessel(unit.kind) && unit.hull[0] > Fixed::ZERO && !unit.is_unfinished() && !unit.flags.contains(UnitFlags::DYING)
}

fn add(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

impl Sim {
    /// Experience credited to a live vessel through Fleet Operations combat.
    pub fn experience(&self, id: EntityId) -> Fixed {
        self.ranks.personal.get(id).copied().unwrap_or(Fixed::ZERO)
    }

    pub(crate) fn credit_rank_kill(&mut self, victim: EntityId, by: EntityId) {
        let Some(db) = self.content.clone() else { return };
        let (Some(dead), Some(killer)) = (self.units.get(victim), self.units.get(by)) else { return };
        if !vessel(killer.kind) || killer.hull[0] <= Fixed::ZERO || killer.flags.contains(UnitFlags::DYING)
            || !self.diplomacy().is_enemy(killer.owner, dead.owner)
        {
            return;
        }
        let Some(rank) = db.unit(dead.def).filter(|def| !def.hidden).and_then(|def| def.rank.as_ref()) else { return };
        let owner = killer.owner;
        let race = self.seat_race(owner).unwrap_or_default();
        if rank.worth_xp <= Fixed::ZERO { return; }
        if let Some(modifier) = db.collective_xp_modifier(race) {
            let state = self.ranks.collective.entry(owner).or_default();
            state.pool = add(state.pool, rank.worth_xp);
            self.advance_collective_rank(&db, owner, modifier);
        } else if db.race_earns_xp(race) {
            let xp = add(self.experience(by), rank.worth_xp);
            self.ranks.personal.insert(by, xp);
        }
    }

    pub(crate) fn step_rank_promotions(&mut self, db: &ContentDb) {
        self.step_collective_promotions(db);
        if self.ranks.personal.is_empty() || !craft_earn_ranks(db.profile()) { return; }
        for (mut id, xp) in self.ranks.to_rec() {
            let owner = self.units.get(id).map(|u| u.owner);
            if owner.and_then(|p| self.seat_race(p)).and_then(|race| db.collective_xp_modifier(race)).is_some() {
                // A formerly stock craft joins the pool without donating its accumulated personal XP.
                self.ranks.remove(id);
                continue;
            }
            let original = id;
            // Strictly ascending authored levels bound even a malformed class
            // graph. Keep the total so one large award can cross several ranks.
            while let Some(unit) = self.units.get(id).filter(|u| {
                u.hull[0] > Fixed::ZERO && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)
            }) {
                let Some(rank) = db.unit(unit.def).filter(|def| !def.hidden).and_then(|def| def.rank.as_ref()) else { break };
                let Some(rule) = rank.promotion.as_ref().filter(|p| p.required_xp > Fixed::ZERO && xp >= p.required_xp) else { break };
                let owner = unit.owner;
                let race = self.seat_race(owner).unwrap_or_default();
                if !db.race_earns_xp(race) { break; }
                let Some(key) = db.key(&rule.odf).filter(|&key| {
                    db.unit(key).and_then(|def| def.rank.as_ref()).is_some_and(|next| next.level > rank.level)
                }) else { break };
                let Some(new) = self.promote_vessel(db, id, key) else { break };
                self.ranks.personal.insert(new, xp);
                self.apply_promotion_stock(owner, rule);
                id = new;
            }
            if id != original && let Some(unit) = self.units.get(id) {
                self.events.push(SimEvent::RankPromoted { id, owner: unit.owner });
            }
        }
    }

    fn apply_promotion_stock(&mut self, owner: PlayerId, rule: &PromotionDef) {
        if rule.stock.iter().any(|&amount| amount != Fixed::ZERO) {
            let mut stock: [Fixed; crate::economy::RESOURCES] = self.economy.stock_of(owner).try_into().expect("fixed stock slots");
            // The hooks scale the amounts by the owner's cost factor, not truncated; no race exemption applies to a
            // promotion's payout, and the crew is paid as authored (read from the hooks, static).
            let factor = self.economy.amount_factor(owner);
            for (balance, &delta) in stock.iter_mut().zip(&rule.stock) {
                *balance = add(*balance, scaled_amount(delta, factor)).max(Fixed::ZERO);
            }
            if let Some(db) = self.content.as_deref() {
                stock = self.economy.within_store(db, owner, stock);
            }
            self.economy.set_stock(owner, stock);
        }
        if rule.crew != Fixed::ZERO {
            let crew = self.economy.crew_of(owner).unwrap_or(Fixed::ZERO);
            self.economy.edit_team_crew(owner, add(crew, rule.crew));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use sta_content::{DefRef, MapDef, MoveStats, UnitDef, def::RankDef};
    use sta_core::{TeamId, Vec3};
    use crate::{WorldSource, command::{Command, CommandKind, Order, Target}, setup::{Control, GameOptions, GameSetup, PlayerSetup}};

    fn n(n: i32) -> Fixed { Fixed::from_int(n) }
    fn point(x: i32, z: i32) -> Vec3 { Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) } }

    fn content(profile: Profile, ranks: bool) -> Arc<ContentDb> {
        let mut builder = ContentDb::builder().profile(profile).features(profile.features());
        for (key, level, hull, next) in [("patrol", 1, 200, Some(("patrol_two", 10))),
            ("patrol_two", 2, 220, Some(("patrol_three", 30))), ("patrol_three", 3, 250, None), ("victim", 0, 200, None)]
        {
            let mut def = UnitDef::new(key, "craft");
            def.hull = n(hull);
            def.crew = n(100);
            def.radius = n(20);
            def.movement = MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 0.2);
            if level != 0 { def.build.list.push(DefRef::new("victim")); }
            if ranks {
                let promotion = next.map(|(odf, xp)| PromotionDef {
                    odf: odf.into(), required_xp: n(xp), stock: [n(5), n(4), n(-3), Fixed::ZERO], crew: n(2),
                });
                def.rank = Some(RankDef { level, worth_xp: n(8), promotion });
            }
            builder = builder.unit(def);
        }
        Arc::new(builder.build().unwrap())
    }

    fn game(db: Arc<ContentDb>) -> Sim {
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fixture".into(), control: Control::Human };
        Sim::from_setup(&GameSetup { seed: 9, content: db, map: Arc::new(MapDef::empty()), players: vec![seat(0), seat(1)], options: GameOptions::default() })
    }

    fn spawn(sim: &mut Sim, odf: &str, owner: u8, x: i32, z: i32) -> EntityId {
        sim.spawn_def(sim.content().unwrap().key(odf).unwrap(), PlayerId(owner), point(x, z), (Fixed::ZERO, Fixed::ONE)).unwrap()
    }

    #[test]
    fn ranks_keep_the_vessel_state_and_earned_experience_through_a_snapshot() {
        let db = content(Profile::FleetOps4, true);
        let mut sim = game(Arc::clone(&db));
        let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
        let wing = spawn(&mut sim, "patrol", 0, 1050, 1000);
        let friend = spawn(&mut sim, "victim", 0, 2000, 2000);
        sim.despawn(friend, Some(ship));
        assert_eq!(sim.experience(ship), Fixed::ZERO);
        let destination = point(2600, 2500);
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![ship, wing], to: destination, queue: false, mode: None }) }]);
        assert!(sim.groups.of_entity(ship).is_some());
        sim.movement.push_waypoint(ship, point(3200, 2900));
        let rally = point(2400, 1200);
        assert!(sim.production.order_rally(&db, &sim.units, PlayerId(0), &[ship], Target::Point(rally)));
        sim.switches.edit(ship, |switch| switch.name = Some("Pathfinder".into()));
        sim.units.get_mut(ship).unwrap().hull[0] = n(100);
        sim.economy.set_stock(PlayerId(0), [n(20); 4]);
        let enemy = spawn(&mut sim, "victim", 1, 2150, 1600);
        sim.despawn(enemy, Some(ship));
        assert_eq!(sim.experience(ship), n(8));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(restored.digest(), sim.digest());
        for game in [&mut sim, &mut restored] {
            // A large batch of credits crosses two cumulative thresholds.
            for _ in 0..3 {
                let enemy = spawn(game, "victim", 1, 2150, 1600);
                game.despawn(enemy, Some(ship));
            }
            assert_eq!(game.experience(ship), n(32));
            let out = game.step(&[]);
            assert_eq!(out.events.iter().filter(|e| matches!(e, SimEvent::Replaced { .. })).count(), 2);
            assert!(game.unit(ship).is_none());
            let new = out.view.units.iter().find(|u| db.name(u.def) == Some("patrol_three")).unwrap().id;
            assert!(out.events.contains(&SimEvent::RankPromoted { id: new, owner: PlayerId(0) }));
            assert_eq!(game.experience(new), n(32));
            assert_eq!(game.unit(new).unwrap().hull[0], n(125));
            assert_eq!(game.switches.get(new).name.as_deref(), Some("Pathfinder"));
            assert!(game.groups.of_entity(new).unwrap().contains(wing));
            assert_eq!(game.movement.course(new).unwrap().waypoints, [point(3200, 2900)]);
            assert_eq!(game.production.repair_rally(&db, &game.units, new, None), Some(rally));
            assert_eq!(game.economy.stock_of(PlayerId(0)), [n(30), n(28), n(14), n(20)]);
        }
        assert_eq!(restored.digest(), sim.digest());
    }

    #[test]
    fn previous_fleet_ops_snapshots_load_with_no_experience_and_stock_does_not_award_it() {
        let old_db = content(Profile::FleetOps4, false);
        let current_db = content(Profile::FleetOps4, true);
        assert_ne!(old_db.hash(), current_db.hash());
        let sim = game(old_db);
        let bytes = sim.snapshot();
        let old = crate::snapshot::chain::legacy(&bytes, crate::snapshot::chain::RANKS, 75);
        assert!(Sim::from_snapshot(&old, Some(current_db)).unwrap().ranks.personal.is_empty());
        for profile in [Profile::Sta2Classic, Profile::Native] {
            let mut sim = game(content(profile, true));
            let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
            let enemy = spawn(&mut sim, "victim", 1, 1800, 1000);
            sim.despawn(enemy, Some(ship));
            assert_eq!(sim.experience(ship), Fixed::ZERO, "{profile:?}");
        }
    }

    #[test]
    fn craft_earn_ranks_in_the_fleet_operations_family_only() {
        let games: Vec<Profile> = Profile::ALL.into_iter().filter(|&p| craft_earn_ranks(p)).collect();
        assert_eq!(games, [Profile::Fo4, Profile::FleetOps4, Profile::Fo3]);
    }

    #[test]
    fn promotion_payouts_ignore_the_seat_race_cost_rules() {
        // A race freed of latinum by name or of every resource by `uses<resource>` still receives a
        // promotion's whole payout: the hooks pay it as authored.
        let rule = sta_content::SeatRaceRule { latinum_scale: Fixed::ZERO, unused: [true; 4], ..Default::default() };
        let rules = sta_content::Rules::default().with_seat_races(vec![("fixture".into(), rule)]);
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = Arc::new(Arc::try_unwrap(content(profile, true)).unwrap().with_rules(rules.clone()));
            let mut sim = game(db);
            sim.economy.set_stock(PlayerId(0), [n(20); 4]);
            let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
            for _ in 0..2 {
                let enemy = spawn(&mut sim, "victim", 1, 1800, 1000);
                sim.despawn(enemy, Some(ship));
            }
            sim.step(&[]);
            assert!(sim.unit(ship).is_none(), "{profile:?}: promoted");
            assert_eq!(sim.economy.stock_of(PlayerId(0)), [n(25), n(24), n(17), n(20)], "{profile:?}");
        }
    }

    #[test]
    fn a_promotion_payout_stops_at_the_teams_maximum() {
        let rules = sta_content::Rules::from_header("int MAX_DILITHIUM = 22;\n").0;
        let mut sim = game(Arc::new(Arc::try_unwrap(content(Profile::Fo4, true)).unwrap().with_rules(rules)));
        sim.economy.set_stock(PlayerId(0), [n(20); 4]);
        let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
        for _ in 0..2 {
            let enemy = spawn(&mut sim, "victim", 1, 1800, 1000);
            sim.despawn(enemy, Some(ship));
        }
        sim.step(&[]);
        assert_eq!(sim.economy.stock_of(PlayerId(0)), [n(22), n(24), n(17), n(20)]);
    }

    #[test]
    fn promotion_payouts_take_the_owners_cost_factor_and_the_crew_does_not() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut sim = game(content(profile, true));
            sim.economy.set_ai_cost(vec![(PlayerId(0), 0.5f32.to_bits())]);
            sim.economy.set_stock(PlayerId(0), [n(20); 4]);
            sim.economy.edit_team_crew(PlayerId(0), n(30));
            let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
            for _ in 0..2 {
                let enemy = spawn(&mut sim, "victim", 1, 1800, 1000);
                sim.despawn(enemy, Some(ship));
            }
            let crew = sim.economy.crew_of(PlayerId(0)).unwrap();
            sim.step(&[]);
            assert!(sim.unit(ship).is_none(), "{profile:?}: promoted");
            // 5, 4, -3 and 0, halved and not truncated.
            assert_eq!(sim.economy.stock_of(PlayerId(0)), [22.5, 22.0, 18.5, 20.0].map(Fixed::from_f64), "{profile:?}");
            assert_eq!(sim.economy.crew_of(PlayerId(0)), Some(crew + n(2)), "{profile:?}");
        }
    }

    #[test]
    fn every_fleet_operations_hook_awards_experience_and_keeps_it_through_a_snapshot() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = content(profile, true);
            let mut sim = game(Arc::clone(&db));
            let ship = spawn(&mut sim, "patrol", 0, 1000, 1000);
            let enemy = spawn(&mut sim, "victim", 1, 1800, 1000);
            sim.despawn(enemy, Some(ship));
            assert_eq!(sim.experience(ship), n(8), "{profile:?}");
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
            assert_eq!(restored.experience(ship), n(8), "{profile:?}");
        }
    }
}

#[cfg(test)]
mod collective_tests;
