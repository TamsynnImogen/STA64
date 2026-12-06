//! Stock tactical special weapon selection. The executables arbitrate one cast
//! per computer team, using a five-second interval modified by difficulty.
//! A team switch or `alwaysUseSpecialWeapons` allows a craft to bypass that
//! wait. Armada II also bypasses it for a human team. Evidence is static.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{A1SpecialKind, A2Effect, A2Target, ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::combat::targeting::{self, Derelicts};
use crate::command::{AlertState, SpecialWeaponPolicy, Subsystem, Target};
use crate::orders::Job;
use crate::relations::Diplomacy;
use crate::setup::{Control, GameSetup};
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv, NEUTRAL};
use crate::Sim;

const DEFAULT_INTERVAL: Fixed = Fixed::from_int(5);
const DEFAULT_READY: Tick = 5 * TICK_HZ as Tick;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Cast {
    caster: EntityId,
    slot: u8,
    weapon: ContentKey,
    target: Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Timing {
    Normal,
    Easy,
    Hard,
}

impl Timing {
    fn ticks(self, seconds: Fixed) -> Tick {
        let scaled = match self {
            Self::Normal => seconds,
            Self::Easy => seconds * Fixed::from_int(2),
            Self::Hard => seconds / Fixed::from_int(4),
        };
        let bits = u128::from(scaled.to_bits().max(0) as u64);
        ((bits * u128::from(TICK_HZ)) >> 32) as Tick
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Team {
    interval: Fixed,
    timing: Timing,
    multiple: bool,
    ready_after: Tick,
    queued: Option<Cast>,
}

impl Default for Team {
    fn default() -> Self {
        Self { interval: DEFAULT_INTERVAL, timing: Timing::Normal, multiple: false, ready_after: DEFAULT_READY, queued: None }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Teams(BTreeMap<PlayerId, Team>);

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Record(Vec<(PlayerId, Team)>);

fn supported(db: &ContentDb) -> bool {
    matches!(db.profile(), Profile::Sta1Classic | Profile::Sta2Classic)
}

fn valid_seat(seat: PlayerId) -> bool {
    seat.is_player() || seat == NEUTRAL
}

impl Teams {
    pub(crate) fn from_setup(setup: &GameSetup) -> Self {
        let mut teams = Self::default();
        if supported(&setup.content) {
            for player in &setup.players {
                let (Control::Ai(name) | Control::RemoteAi(name)) = &player.control else { continue };
                let timing = match name.as_str() {
                    "skirmish_easy" => Timing::Easy,
                    "skirmish_hard" => Timing::Hard,
                    _ => continue,
                };
                teams.0.insert(player.id, Team { timing, ready_after: timing.ticks(DEFAULT_INTERVAL), ..Team::default() });
            }
        }
        teams
    }

    fn get(&self, seat: PlayerId) -> Team {
        self.0.get(&seat).copied().unwrap_or_default()
    }

    fn edit(&mut self, seat: PlayerId, edit: impl FnOnce(&mut Team)) {
        let mut team = self.get(seat);
        edit(&mut team);
        if team == Team::default() {
            self.0.remove(&seat);
        } else {
            self.0.insert(seat, team);
        }
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.retain(|_, team| {
            if team.queued.is_some_and(|cast| cast.caster == id) {
                team.queued = None;
            }
            *team != Team::default()
        });
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn to_record(&self) -> Record {
        Record(self.0.iter().map(|(&seat, &team)| (seat, team)).collect())
    }

    pub(crate) fn from_record(record: Record, db: Option<&ContentDb>) -> Option<Self> {
        let Record(rows) = record;
        if rows.is_empty() {
            return Some(Self::default());
        }
        let db = db.filter(|db| supported(db))?;
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || rows.iter().any(|&(seat, team)| !valid_seat(seat) || team == Team::default()
                || team.queued.is_some_and(|cast| cast.caster == EntityId::NONE || db.weapon(cast.weapon).is_none()))
        {
            return None;
        }
        Some(Self(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        if self.0.is_empty() {
            return;
        }
        hash.str("automatic-special-weapons-v1");
        hash.u64(self.0.len() as u64);
        for (&id, team) in &self.0 {
            hash.u64(u64::from(id.0));
            hash.fixed(team.interval);
            hash.u64(team.timing as u64);
            hash.u64(u64::from(team.multiple));
            hash.u64(team.ready_after);
            if let Some(cast) = team.queued {
                hash.u64(1);
                hash.u64(u64::from(cast.caster.0));
                hash.u64(u64::from(cast.slot));
                hash.u64(u64::from(cast.weapon.0));
                match cast.target {
                    Target::None => hash.u64(0),
                    Target::Entity(id) => {
                        hash.u64(1);
                        hash.u64(u64::from(id.0));
                    }
                    Target::Point(at) => {
                        hash.u64(2);
                        for axis in [at.x, at.y, at.z] {
                            hash.fixed(axis);
                        }
                    }
                }
            } else {
                hash.u64(0);
            }
        }
    }
}

fn distance(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn shield_ratio(unit: &Entity) -> Fixed {
    if unit.shields.max > Fixed::ZERO { unit.shields.now[0] / unit.shields.max } else { Fixed::ZERO }
}

struct Situation<'a> {
    caster: &'a Entity,
    enemies: Vec<&'a Entity>,
    allies: Vec<&'a Entity>,
}

impl Situation<'_> {
    fn enemies_in(&self, range: Fixed) -> impl Iterator<Item = &Entity> {
        self.enemies.iter().copied().filter(move |target| distance(self.caster.pos, target.pos) <= range)
    }

    fn ally_support(&self, range: Fixed) -> impl Iterator<Item = &Entity> {
        std::iter::once(self.caster).chain(self.allies.iter().copied())
            .filter(move |target| distance(self.caster.pos, target.pos) <= range)
    }
}

impl Sim {
    pub(crate) fn edit_special_weapon_policy(&mut self, seat: PlayerId, policy: SpecialWeaponPolicy) -> bool {
        if !valid_seat(seat) || !self.content.as_deref().is_some_and(supported) {
            return false;
        }
        self.automatic_specials.edit(seat, |team| match policy {
            SpecialWeaponPolicy::Interval(interval) => team.interval = interval,
            SpecialWeaponPolicy::AllowMultiple(multiple) => team.multiple = multiple,
        });
        true
    }

    fn eligible_automatic_caster(&self, db: &ContentDb, unit: &Entity, def: &UnitDef) -> bool {
        if !matches!(unit.kind, EntityKind::Craft | EntityKind::Station) || unit.hull[0] <= Fixed::ZERO
            || unit.is_unfinished() || unit.flags.0 & (UnitFlags::DYING | UnitFlags::WEAPONS_OFF | UnitFlags::CLOAKED).0 != 0
            || self.specials.stasis(unit.id, self.clock) || self.wormhole_transit.is_stuffed(unit.id)
            || self.alerts.state(unit.id) == AlertState::Green
        {
            return false;
        }
        let job = self.scripted.job(unit.id);
        if db.profile() == Profile::Sta1Classic {
            if matches!(job, Some(Job::AttackAny)) {
                return true;
            }
            return self.computer_seat(unit.owner) && !self.switches.get(unit.id).special_forces
                && !matches!(job, Some(Job::AttackPoint { .. } | Job::TacticalAttackPoint { .. } | Job::StandDown | Job::Scout { .. }));
        }
        if self.switches.get(unit.id).special_forces
            || matches!(job, Some(Job::AttackPoint { .. } | Job::StandDown | Job::Scout { .. }))
        {
            return false;
        }
        let energy = self.specials.energy_of(unit.id).unwrap_or(def.special_energy_max);
        match self.autonomy.levels(unit.id)[1] {
            2 => true,
            1 => energy * Fixed::from_int(2) > def.special_energy_max,
            _ => false,
        }
    }

    fn select_automatic_special(&self, db: &ContentDb, def: &UnitDef, combat: &Situation<'_>, dip: Diplomacy<'_>) -> Option<(Fixed, Cast)> {
        let caster = combat.caster;
        let mut best = None;
        let slots = super::with_assimilated(db, def, self.specials.assimilated(caster.id));
        for (slot, (_, _, weapon)) in (0..=u8::MAX).zip(slots) {
            let choice = if let Some(data) = weapon.a2_special {
                self.automatic_a2_utility(db, combat, weapon, data, dip)
                    .filter(|_| self.ready_automatic_a2(db, caster, def, weapon, slot))
            } else if let Some(data) = weapon.a1_special {
                self.automatic_a1_utility(combat, weapon, data)
                    .filter(|_| self.ready_automatic_a1(db, caster, def, weapon, data, slot))
            } else {
                None
            };
            if let Some((score, target)) = choice.filter(|(score, _)| *score > Fixed::ZERO)
                && best.as_ref().is_none_or(|(previous, _)| score > *previous)
            {
                best = Some((score, Cast { caster: caster.id, slot, weapon: weapon.key, target }));
            }
        }
        best
    }

    fn consume_automatic(&mut self, db: &ContentDb, owner: PlayerId, cast: Cast) {
        let Some(unit) = self.units.get(cast.caster).filter(|unit| unit.owner == owner) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let mount = super::with_assimilated(db, def, self.specials.assimilated(cast.caster)).nth(usize::from(cast.slot));
        let Some((_, _, weapon)) = mount.filter(|(_, _, weapon)| weapon.key == cast.weapon) else { return };
        let ready = if let Some(data) = weapon.a1_special {
            self.ready_automatic_a1(db, unit, def, weapon, data, cast.slot)
        } else {
            self.ready_automatic_a2(db, unit, def, weapon, cast.slot)
        };
        if ready {
            let _ = self.order_a2_special(db, owner, cast.caster, cast.slot, cast.target)
                .or_else(|| self.order_a1_special(db, owner, cast.caster, cast.slot, cast.target));
        }
    }

    pub(crate) fn step_automatic_specials(&mut self, db: &ContentDb, hidden: &[EntityId], held: &[EntityId]) {
        if !supported(db) || self.players.is_empty() {
            return;
        }
        let commanded: std::collections::BTreeSet<_> = self.events.iter().filter_map(|event| match event {
            crate::SimEvent::Fired { shooter, weapon, .. } if db.weapon(*weapon).is_some_and(super::is_special) => Some(*shooter),
            _ => None,
        }).collect();
        let can_scan = |unit: &Entity, def: &UnitDef, sim: &Sim| {
            sim.eligible_automatic_caster(db, unit, def) && held.binary_search(&unit.id).is_err()
                && !commanded.contains(&unit.id)
        };
        let pending: Vec<_> = self.automatic_specials.0.iter()
            .filter_map(|(&owner, row)| row.queued.map(|cast| (owner, cast)))
            .collect();
        for (owner, cast) in pending {
            let ready = !self.automatic_specials.get(owner).multiple
                && self.units.get(cast.caster).filter(|unit| unit.owner == owner)
                    .and_then(|unit| db.unit(unit.def).map(|def| can_scan(unit, def, self))).unwrap_or(false);
            let clock = self.clock;
            self.automatic_specials.edit(owner, |row| {
                row.queued = None;
                if ready {
                    row.ready_after = clock.saturating_add(row.timing.ticks(row.interval));
                }
            });
            if ready {
                self.consume_automatic(db, owner, cast);
            }
        }
        let armada_two = db.profile() == Profile::Sta2Classic;
        let immediate = |sim: &Sim, unit: &Entity, def: &UnitDef, team: Team| {
            team.multiple || def.stats.always_use_special_weapons == Some(true) || armada_two && !sim.computer_seat(unit.owner)
        };
        let casters: Vec<_> = self.units.iter().filter_map(|unit| {
            let def = db.unit(unit.def)?;
            let team = self.automatic_specials.get(unit.owner);
            if !valid_seat(unit.owner) || (self.clock <= team.ready_after && !immediate(self, unit, def, team))
                || !can_scan(unit, def, self)
            {
                return None;
            }
            let weapon = super::with_assimilated(db, def, self.specials.assimilated(unit.id))
                .any(|(_, _, weapon)| weapon.a1_special.is_some() || weapon.a2_special.is_some());
            weapon.then_some((unit.id, immediate(self, unit, def, team)))
        }).collect();
        if casters.is_empty() {
            return;
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        let sight = crate::sensors::compute_memo(
            &mut self.nav.sight, &self.units, Some(db), dip, &self.specials, &self.subsystems, self.clock,
        ).shared;
        let mut scheduled = BTreeMap::<PlayerId, (Fixed, Cast)>::new();
        let mut bypassed = Vec::new();
        for (id, bypass) in casters {
            let Some(caster) = self.units.get(id) else { continue };
            let Some(def) = db.unit(caster.def) else { continue };
            let seen = sight.iter().find(|(owner, _)| *owner == caster.owner).map_or(&[][..], |(_, ids)| ids.as_slice());
            let nearby = self.units.iter().filter(|target| target.id != id && target.hull[0] > Fixed::ZERO
                && !target.flags.contains(UnitFlags::DYING) && !target.is_unfinished()
                && hidden.binary_search(&target.id).is_err() && !self.wormhole_transit.is_stuffed(target.id));
            let arms = Derelicts::of(db, &self.subsystems, &self.ai_seats, &self.idle_seats);
            let enemies: Vec<_> = nearby.clone().filter(|target| {
                let max = Fixed::from_int(750);
                distance(caster.pos, target.pos) < max
                    && targeting::candidate(db, caster, target, dip, &self.perception, Some(seen), Some(&self.switches), arms)
            }).collect();
            if enemies.is_empty() {
                continue;
            }
            let allies = nearby.filter(|target| dip.view(caster.owner, target.owner) == crate::view::Relation::Ally
                && distance(caster.pos, target.pos) < Fixed::from_int(750)).collect();
            let situation = Situation { caster, enemies, allies };
            let Some((score, cast)) = self.select_automatic_special(db, def, &situation, dip) else { continue };
            if bypass {
                bypassed.push((caster.owner, cast));
            } else if scheduled.get(&caster.owner).is_none_or(|(old_score, _)| score > *old_score) {
                scheduled.insert(caster.owner, (score, cast));
            }
        }
        for (owner, (_, cast)) in scheduled {
            self.automatic_specials.edit(owner, |row| row.queued = Some(cast));
        }
        for (owner, cast) in bypassed {
            self.consume_automatic(db, owner, cast);
        }
    }

    fn automatic_a1_utility(&self, combat: &Situation<'_>, weapon: &WeaponDef, data: sta_content::A1SpecialDef) -> Option<(Fixed, Target)> {
        use A1SpecialKind::*;
        let enemy_count = || Fixed::from_int(combat.enemies_in(weapon.range).count() as i32);
        match data.kind {
            Mines if self.armada1() => Some((Fixed::ONE / Fixed::from_int(2), Target::None)),
            Mines => Some(((enemy_count() / Fixed::from_int(4)).min(Fixed::ONE), Target::None)),
            ChainPulsar => {
                let count = combat.enemies_in(weapon.range).count();
                let n = Fixed::from_int(count as i32);
                (count >= 3).then_some(((weapon.damage + (n + Fixed::ONE) * data.bonus_damage / Fixed::from_int(2)) * n, Target::None))
            }
            EngineOverload if enemy_count() >= Fixed::from_int(2) => Some((enemy_count(), Target::None)),
            ShieldDisruptor => {
                let n = enemy_count();
                let shields = combat.enemies_in(weapon.range).fold(Fixed::ZERO, |total, target| total + target.shields.now[0]);
                (n >= Fixed::from_int(2) || shields >= Fixed::from_int(3000)).then_some((shields / Fixed::from_int(8000), Target::None))
            }
            EngineeringTeam => {
                combat.ally_support(weapon.range).filter(|target| {
                    super::a1::target_allowed(weapon, data.kind, target.kind == EntityKind::Craft, crate::view::Relation::Ally)
                        && target.hull[0] >= Fixed::from_int(100) && target.shields.now[0] < data.shields_returned
                }).map(|target| (data.shields_returned - target.shields.now[0], Target::Entity(target.id))).max_by_key(|(score, target)| {
                    let Target::Entity(id) = target else { unreachable!() };
                    (*score, std::cmp::Reverse(*id))
                })
            }
            _ => None,
        }
    }

    fn automatic_a2_utility(&self, db: &ContentDb, combat: &Situation<'_>, weapon: &WeaponDef, rule: sta_content::A2SpecialDef, dip: Diplomacy<'_>) -> Option<(Fixed, Target)> {
        if rule.target != A2Target::Entity {
            return None;
        }
        combat.enemies_in(weapon.range)
            .filter(|target| super::a2::target_ok(db, weapon, rule, combat.caster, target, dip, weapon.range))
            .filter_map(|target| {
                let score = match rule.effect {
                    A2Effect::Polaron if !self.specials.a2_held(target.id, Subsystem::Engines, self.clock) => {
                        let value = db.unit(target.def).and_then(|def| def.stats.intrinsic_value).unwrap_or(Fixed::ONE);
                        value / Fixed::from_int(2) + shield_ratio(target) / Fixed::from_int(4)
                    }
                    A2Effect::Plasma => shield_ratio(target).max(target.hull[0] / target.hull[1]),
                    A2Effect::ShieldInversion(_) if shield_ratio(combat.caster) >= Fixed::from_f64(0.3)
                        && target.shields.now[0] >= combat.caster.shields.max / Fixed::from_int(10) =>
                    {
                        shield_ratio(target) * Fixed::from_int(2)
                    }
                    _ => return None,
                };
                Some((score, target.id))
            })
            .max_by_key(|(score, id)| (*score, std::cmp::Reverse(*id)))
            .map(|(score, id)| (score, Target::Entity(id)))
    }
}

#[cfg(test)]
mod tests;
