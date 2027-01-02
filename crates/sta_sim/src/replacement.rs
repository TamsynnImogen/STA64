//! Fleet Operations ReplaceWeapon. The ODF loader, choice rules and vessel
//! transfer are based on the clean FleetOpsHook reconstruction (static).

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, WeaponDef, lifecycle::{ReplaceClass, ReplaceDef}};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick, Vec3};

use crate::{Sim, SimEvent, command::{Order, Target}, specials::{SpecialKind, specials_indexed}, view::UnitFlags};
use crate::production::{afford, rules::{PriceTest, taken}, site};
use crate::ship_log::LogEntry;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

pub(crate) mod orders;

/// What the engine's open-spot search adds to `MAP_EDGE_BUFFER` before it moves its starting point
/// into the map, in world units (read from the executable, static).
pub(crate) const OPEN_SPOT_EDGE_EXTRA: i32 = 20;

/// The distance between the points the engine's open-spot search tries (read from the executable, static).
const OPEN_SPOT_STEP: i32 = 75;

/// How a game looks for an open spot ([`Sim::open_spot`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenSpotRules {
    /// The Armada II engine's search, giving up after `tries` points.
    Engine { tries: usize },
    /// STA64's own.
    Ring,
}

impl OpenSpotRules {
    fn of(profile: sta_content::Profile) -> Self {
        use sta_content::Profile;
        match profile {
            Profile::Sta2Classic => Self::Engine { tries: 225 }, // S
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::Engine { tries: 2048 }, // S: the hooks raise it
            // Nothing in Armada I looks for an open spot in STA64; its own search was not read.
            Profile::Sta1Classic | Profile::Native => Self::Ring,
        }
    }

    /// Whether the object a replacement takes the place of blocks its own spot: the engine's search leaves nothing
    /// out (read from the hooks, static).
    fn source_blocks(self) -> bool {
        matches!(self, Self::Engine { .. })
    }
}

/// The points of the engine's open-spot search in its order, in steps from the start: square rings from the inside out,
/// each row by row from the lowest z, each row from the lowest x (read from the executable, static).
fn square_rings() -> impl Iterator<Item = (i32, i32)> {
    (0i32..).flat_map(|ring| (-ring..=ring).flat_map(move |j| {
        let step = if j.abs() == ring { 1 } else { 2 * ring };
        (-ring..=ring).step_by(step as usize).map(move |i| (i, j))
    }))
}

/// What a replacement does with a class the match's tech tree names nowhere ([`sta_content::techtree::TechTree::names`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnknownClass {
    /// Mode 0 admits it, over a full fleet cap too: the test the hooks make there answers yes before it looks at any
    /// requirement or capacity. Modes 1 and 2 ask whether the class is available, and there it is not (read from the
    /// hooks, static).
    AdmittedInModeZero,
    /// It goes through the same tests as any other class.
    Tested,
}

impl UnknownClass {
    fn of(profile: sta_content::Profile) -> Self {
        use sta_content::Profile;
        match profile {
            Profile::FleetOps4 | Profile::Fo4 => Self::AdmittedInModeZero,
            // The 3.x hook has no tech test, the Armada engines have no such weapon.
            Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::Native => Self::Tested,
        }
    }
}

/// Which of a slot's admission tests a replacement skips: `(tech, capacity)`.
///
/// Each game reads its own bypass key (read from the hooks, static). The 3.x hook has no tech
/// test at all: it admits on its fleet cap (and race limits) alone, skipped with
/// `replacementIgnoreFleetCap` or `warpIn`; it has no `ignoreTechTree`. The 4.x and Roots hooks
/// read `ignoreTechTree` and no fleet-cap key; with it, with `warpIn`, or (4.0 only) for a computer
/// owner whose current plan skips the tech test (`ai_unchecked`, [`Sim::ai_owner_skips_tech`]) they
/// admit the slot without their single tech test, which includes the capacity requirements. Native keeps both keys, each
/// for its own test. What a tree does not name has its own rule ([`Sim::slot_bypass`]).
fn admission_bypass(profile: sta_content::Profile, options: &sta_content::lifecycle::ReplaceOptions, ai_unchecked: bool) -> (bool, bool) {
    use sta_content::Profile;
    match profile {
        Profile::Fo3 => (true, options.ignore_fleet_cap || options.warp_in),
        Profile::FleetOps4 | Profile::Fo4 => {
            let admitted = options.ignore_tech_tree || options.warp_in || ai_unchecked;
            (admitted, admitted)
        }
        _ => (options.ignore_tech_tree || options.warp_in, options.ignore_fleet_cap),
    }
}

/// Whether a replacement's tech test is reversed: the 4.x hooks (and Native) admit mode 1's class only
/// while it is not available; the 3.x hook has no tech test to reverse (read from the hooks, static).
fn reverses_tech(profile: sta_content::Profile, mode: i64) -> bool {
    mode == 1 && profile != sta_content::Profile::Fo3
}

/// The slots of weapons a hit gave for a while (`extraWeapon`), above every hardpoint's: this plus the weapon's key,
/// since a unit has a given class once and its place in the list moves when another gift ends.
pub(crate) const GRANTED_SLOTS: usize = 1 << 16;

pub(crate) fn granted_slot(weapon: ContentKey) -> usize {
    GRANTED_SLOTS + weapon.0 as usize
}

/// The weapon of a [`granted_slot`].
fn granted_weapon(slot: usize) -> Option<ContentKey> {
    slot.checked_sub(GRANTED_SLOTS).and_then(|key| u32::try_from(key).ok()).map(ContentKey)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Mount {
    ready: Tick,
    /// The `concurrentChilds` child slots, as the hooks keep them: a slot is freed when its
    /// child is gone or has changed owner, and a new child takes the first free slot.
    children: Vec<Option<EntityId>>,
    /// Roots: an order to use the weapon given while its owner lacked the special energy, with
    /// its target. The Roots hook keeps the request instead of dropping it and carries it out
    /// once the energy is there (read from the hook, static; [`Sim::step_pending_replacements`]).
    /// Saved in a record of its own appended in the development format
    /// ([`Replacements::pending_rows`]); hashed only when set.
    #[serde(skip)]
    pending: Option<Target>,
    /// Fleet Operations `warpIn`: the point of the weapon's last use at a point, which a use at
    /// an object leaves in place (read from the executable, static); `None` after a use at the
    /// zero vector, which the hooks do not take for a point. Saved in a record of its own
    /// appended in the development format ([`Replacements::point_rows`]); hashed only when set.
    #[serde(skip)]
    last_point: Option<Vec3>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Actor {
    parent: Option<ContentKey>,
    original: Option<ContentKey>,
    mounts: Vec<(usize, Mount)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Replacements {
    actors: Table<Actor>,
    /// The orders `replacementMaintainOrders` hands on, by craft.
    pub(crate) orders: orders::OrderRecords,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Record(Vec<(EntityId, Actor)>);

impl Replacements {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.orders.remove(id);
        self.actors.remove(id);
        for (_, actor) in self.actors.iter_mut() {
            for (_, mount) in &mut actor.mounts {
                for slot in &mut mount.children {
                    if *slot == Some(id) { *slot = None; }
                }
                // A request aimed at a removed object could only fail when it is carried out.
                if mount.pending == Some(Target::Entity(id)) {
                    mount.pending = None;
                }
            }
        }
    }

    /// Put the first use of a new weapon off to `until`; a wait it already has is kept.
    pub(crate) fn seed_wait(&mut self, id: EntityId, index: usize, until: Tick) {
        if self.mount(id, index).is_none() {
            self.set_mount(id, index, Mount { ready: until, ..Mount::default() });
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.actors.is_empty() && self.orders.is_empty()
    }

    pub(crate) fn record(&self) -> Record {
        let Replacements { actors, orders: _ /* `OrderRecords::saved` */ } = self;
        Record(actors.iter().map(|(id, actor)| (id, actor.clone())).collect())
    }

    /// Refuses a mount with more child slots than its weapon's `concurrentChilds`.
    pub(crate) fn restore(record: Record, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        let cap = |id: EntityId, index: usize| db.map(|db| units.get(id).and_then(|unit| db.unit(unit.def))
            .and_then(|def| db.weapon(granted_weapon(index).or_else(|| Some(def.hardpoints.get(index)?.weapon.key))?))
            .and_then(|weapon| weapon.replace.as_ref())
            .map_or(0, |rule| rule.options.concurrent_children));
        let bad_mount = |id: EntityId, index: usize, mount: &Mount| {
            let live: Vec<EntityId> = mount.children.iter().flatten().copied().collect();
            cap(id, index).is_some_and(|cap| mount.children.len() > cap)
                || live.iter().enumerate().any(|(i, child)| !units.contains(*child) || live[..i].contains(child))
        };
        if record.0.iter().any(|(id, actor)| {
            !units.contains(*id)
                || !actor.mounts.windows(2).all(|pair| pair[0].0 < pair[1].0)
                || actor.mounts.iter().any(|(index, mount)| bad_mount(*id, *index, mount))
        }) {
            return None;
        }
        Some(Self { actors: Table::from_rows(record.0)?, orders: Default::default() })
    }

    /// The kept Roots orders ([`Mount::pending`]) by owner and hardpoint, ascending.
    pub(crate) fn pending_rows(&self) -> Vec<(EntityId, u32, Target)> {
        self.actors.iter()
            .flat_map(|(id, actor)| actor.mounts.iter().filter_map(move |(index, mount)| Some((id, u32::try_from(*index).ok()?, mount.pending?))))
            .collect()
    }

    /// Puts back the kept orders [`Self::pending_rows`] wrote. Refuses rows out of order or
    /// repeated, outside Roots, for a mount not kept, or aimed at an unknown object.
    pub(crate) fn restore_pending(&mut self, rows: Vec<(EntityId, u32, Target)>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if rows.is_empty() {
            return Some(());
        }
        if !db.is_some_and(|db| db.profile() == sta_content::Profile::Fo4)
            || !rows.windows(2).all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1))
        {
            return None;
        }
        for (id, index, target) in rows {
            let aimed = match target {
                Target::None | Target::Point(_) => true,
                Target::Entity(t) => units.contains(t),
            };
            let index = usize::try_from(index).ok()?;
            let mount = self.actors.get_mut(id)?.mounts.iter_mut().find(|(i, _)| *i == index)?;
            if !aimed {
                return None;
            }
            mount.1.pending = Some(target);
        }
        Some(())
    }

    /// The `warpIn` weapons' last points ([`Mount::last_point`]) by owner and hardpoint, ascending.
    pub(crate) fn point_rows(&self) -> Vec<(EntityId, u32, Vec3)> {
        self.actors.iter()
            .flat_map(|(id, actor)| actor.mounts.iter().filter_map(move |(index, mount)| Some((id, u32::try_from(*index).ok()?, mount.last_point?))))
            .collect()
    }

    /// Puts back the points [`Self::point_rows`] wrote. Refuses rows out of order or repeated,
    /// at the zero vector, outside the Fleet Operations profiles, or for a mount not kept.
    pub(crate) fn restore_points(&mut self, rows: Vec<(EntityId, u32, Vec3)>, db: Option<&ContentDb>) -> Option<()> {
        if rows.is_empty() {
            return Some(());
        }
        if !db.is_some_and(|db| db.profile().has_fo_hook())
            || !rows.windows(2).all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1))
        {
            return None;
        }
        for (id, index, point) in rows {
            let index = usize::try_from(index).ok()?;
            let mount = self.actors.get_mut(id)?.mounts.iter_mut().find(|(i, _)| *i == index)?;
            if point == Vec3::ZERO {
                return None;
            }
            mount.1.last_point = Some(point);
        }
        Some(())
    }

    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        hash.str("replaceweapon");
        hash.u64(self.actors.len() as u64);
        for (id, actor) in self.actors.iter() {
            hash.u64(u64::from(id.0));
            hash.u64(actor.parent.map_or(0, |key| u64::from(key.0)));
            hash.u64(actor.original.map_or(0, |key| u64::from(key.0)));
            hash.u64(actor.mounts.len() as u64);
            for (index, mount) in &actor.mounts {
                hash.u64(*index as u64);
                hash.u64(mount.ready);
                hash.u64(mount.children.len() as u64);
                for child in &mount.children {
                    hash.u64(child.map_or(0, |child| u64::from(child.0) + 1));
                }
                // A kept request adds its row, so mounts without one digest as before.
                if let Some(target) = mount.pending {
                    hash.str("pending");
                    match target {
                        Target::Entity(t) => { hash.u64(1); hash.u64(u64::from(t.0)); }
                        Target::Point(p) => { hash.u64(2); for v in [p.x, p.y, p.z] { hash.fixed(v); } }
                        _ => hash.u64(0),
                    }
                }
                // A kept point adds its row, so mounts without one digest as before.
                if let Some(p) = mount.last_point {
                    hash.str("lastpoint");
                    for v in [p.x, p.y, p.z] { hash.fixed(v); }
                }
            }
        }
        self.orders.hash_into(hash);
    }

    /// The class whose replacement weapon made `id`, if a replacement did.
    pub(crate) fn parent_of(&self, id: EntityId) -> Option<ContentKey> {
        self.actors.get(id)?.parent
    }

    /// The replacement weapons that wait before their next use: craft, hardpoint and the tick the wait ends.
    pub(crate) fn waits(&self, now: Tick) -> impl Iterator<Item = (EntityId, usize, Tick)> + '_ {
        self.actors.iter().flat_map(move |(id, actor)| {
            actor.mounts.iter().filter(move |(_, mount)| mount.ready > now).map(move |(index, mount)| (id, *index, mount.ready))
        })
    }

    /// The tick the replacement weapon at hardpoint `index` of `id` may be used again (tests).
    #[cfg(test)]
    pub(crate) fn ready_at(&self, id: EntityId, index: usize) -> Option<Tick> {
        self.mount(id, index).map(|mount| mount.ready)
    }

    fn mount(&self, id: EntityId, index: usize) -> Option<&Mount> {
        let actor = self.actors.get(id)?;
        let at = actor.mounts.binary_search_by_key(&index, |row| row.0).ok()?;
        Some(&actor.mounts[at].1)
    }

    /// The given `weapon` of `id` is gone, and what it kept with it.
    fn forget_granted(&mut self, id: EntityId, weapon: ContentKey) {
        if let Some(actor) = self.actors.get_mut(id) {
            actor.mounts.retain(|(index, _)| *index != granted_slot(weapon));
        }
    }

    fn set_mount(&mut self, id: EntityId, index: usize, mount: Mount) {
        if self.actors.get(id).is_none() {
            self.actors.insert(id, Actor::default());
        }
        let mounts = &mut self.actors.get_mut(id).expect("actor was inserted").mounts;
        match mounts.binary_search_by_key(&index, |row| row.0) {
            Ok(at) => mounts[at].1 = mount,
            Err(at) => mounts.insert(at, (index, mount)),
        }
    }
}

fn weighted<'a>(sim: &mut Sim, group: &'a [ReplaceClass]) -> Option<&'a ReplaceClass> {
    if group.len() <= 1 {
        return group.first();
    }
    let total = group.iter().fold(0i32, |sum, item| sum.wrapping_add(item.weight));
    let ticket = if total > 0 { (sim.rng.next_u64() % total as u64) as i32 + 1 } else { 1 };
    let mut cumulative = 0i32;
    group.iter().find(|item| {
        let previous = cumulative;
        cumulative = cumulative.wrapping_add(item.weight);
        previous < ticket && ticket <= cumulative
    }).or_else(|| group.first())
}

fn scaled(old: [Fixed; 2], new: [Fixed; 2]) -> Fixed {
    if old[1] > Fixed::ZERO {
        (old[0] / old[1] * new[1]).clamp(Fixed::ZERO, new[1])
    } else {
        new[0]
    }
}

impl Sim {
    /// The weapon in `slot` of `id`: a hardpoint's, or one it was given ([`granted_slot`]) and still has.
    pub(crate) fn replacement_weapon<'a>(&self, db: &'a ContentDb, id: EntityId, slot: usize) -> Option<&'a WeaponDef> {
        match granted_weapon(slot) {
            Some(key) => self.specials.fleet_extra_weapons(id, self.clock).any(|given| given == key).then(|| db.weapon(key))?,
            None => db.weapon(db.unit(self.units.get(id)?.def)?.hardpoints.get(slot)?.weapon.key),
        }
    }

    /// A `replaceweapon` that `id` is given for a while starts on its first wait, as a built-in one does.
    pub(crate) fn seed_granted_replacement(&mut self, db: &ContentDb, id: EntityId, weapon: ContentKey) {
        if !crate::specials::rules::weapon_start(db.profile()).specials_wait { return; }
        let Some(w) = db.weapon(weapon).filter(|w| w.replace.is_some()) else { return };
        let wait = crate::combat::weapons::first_reload(db, w, &mut self.rng);
        if wait > 0 {
            self.replacements.seed_wait(id, granted_slot(weapon), self.clock.saturating_add(wait));
        }
    }

    /// The given `weapon` of `id` ends: its timers and child slots are in the weapon object the engine deletes.
    pub(crate) fn forget_granted_replacement(&mut self, id: EntityId, weapon: ContentKey) {
        self.start_effects.drop_slot(id, granted_slot(weapon));
        self.replacements.forget_granted(id, weapon);
    }

    /// The 4.0 hook also admits a replacement without its tech test when its owner is a computer
    /// player (the team's AI flag, not whether its strategy is switched on) whose current plan sets
    /// `checkTechnologyAvailable` to 0 or leaves it out: the team's plan starts from the base plan
    /// and takes the value of the last plan loaded into it that sets the key (read from the hook
    /// and the executable, static). Roots' hook jumps past that test, so there only the key
    /// counts (read from the hook, static). The computer player reports the value
    /// ([`CommandKind::PlanSkipsTech`](crate::command::CommandKind::PlanSkipsTech)).
    fn ai_skips_tech(&self, db: &ContentDb, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| self.ai_owner_skips_tech(db, u.owner))
    }

    /// [`Sim::ai_skips_tech`] for the seat `owner`.
    pub(crate) fn ai_owner_skips_tech(&self, db: &ContentDb, owner: PlayerId) -> bool {
        db.profile() == sta_content::Profile::FleetOps4 && self.plan_skips_tech.binary_search(&owner).is_ok()
    }

    /// Take a computer player's report of whether its current plan skips the replacement tech
    /// test. Always accepted from a computer seat, AI or idle (the caller checks that).
    pub(crate) fn set_plan_skips_tech(&mut self, owner: PlayerId, skips: bool) -> bool {
        match (self.plan_skips_tech.binary_search(&owner), skips) {
            (Err(at), true) => self.plan_skips_tech.insert(at, owner),
            (Ok(at), false) => { self.plan_skips_tech.remove(at); }
            _ => {}
        }
        true
    }

    /// Hash the seats whose plan skips the test, once any exists.
    pub(crate) fn hash_plan_skips_tech(&self, h: &mut Fnv) {
        if !self.plan_skips_tech.is_empty() {
            h.str("plan-skips-tech");
            h.u64(self.plan_skips_tech.len() as u64);
            for p in &self.plan_skips_tech {
                h.u64(u64::from(p.0));
            }
        }
    }

    /// The Fleet Operations hooks' weapon-state copy, run by a replacement weapon, a rank-up and
    /// `Entity:replace` alike (read from the hooks, static): for each old hardpoint whose weapon sets
    /// `preserveStatus` (the old weapon's flag only), in hardpoint order, every new hardpoint whose
    /// weapon is its equivalent ([`WeaponDef::equivalent`]) takes its state, so a later old
    /// hardpoint overwrites an earlier one. A weapon passes its shot timer only; a replacement
    /// weapon also its live children, up to the smaller `concurrentChilds` of the two. A new
    /// weapon without an equivalent keeps the state it was built with. Stock Armada II and
    /// Armada I have no such copy.
    fn copy_preserved_weapons(&mut self, db: &ContentDb, source: &Entity, new: EntityId) {
        if !db.profile().has_fo_hook() { return; }
        let (Some(old_def), Some(new_def)) = (db.unit(source.def), self.units.get(new).and_then(|u| db.unit(u.def))) else { return };
        // The new craft's weapons are built, with their first waits, before the old ones' state is carried over.
        if old_def.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|weapon| weapon.preserve_status)) {
            self.make_first_waits(db, new);
        }
        let special_slot = |def, mount| specials_indexed(db, def).enumerate()
            .find(|(_, (i, kind, _))| *i == mount && matches!(kind, SpecialKind::A1(_) | SpecialKind::A2(_)))
            .and_then(|(slot, (_, kind, _))| Some((u8::try_from(slot).ok()?, matches!(kind, SpecialKind::A2(_)))));
        for (from, old_mount) in old_def.hardpoints.iter().enumerate() {
            let Some(old_weapon) = db.weapon(old_mount.weapon.key).filter(|weapon| weapon.preserve_status) else { continue };
            for (to, new_mount) in new_def.hardpoints.iter().enumerate() {
                let Some(new_weapon) = db.weapon(new_mount.weapon.key).filter(|weapon| old_weapon.equivalent(weapon)) else { continue };
                self.weapons.copy_preserved_mount(source.id, new, from, to, new_def.hardpoints.len());
                match (special_slot(old_def, from), special_slot(new_def, to)) {
                    (Some((from, true)), Some((to, true))) => self.specials.copy_preserved_a2(source.id, new, from, to),
                    (Some((from, false)), Some((to, false))) => self.specials.copy_preserved_a1(source.id, new, from, to),
                    _ => {}
                }
                if let (Some(old_rule), Some(new_rule)) = (&old_weapon.replace, &new_weapon.replace) {
                    let mut mount = self.replacements.mount(source.id, from).cloned().unwrap_or_default();
                    // The copy passes the shot timer and the children, not a kept order.
                    mount.pending = None;
                    self.free_moved_children(&mut mount, source.owner);
                    let cap = new_rule.options.concurrent_children;
                    mount.children.truncate(old_rule.options.concurrent_children.min(cap));
                    mount.children.resize(cap, None);
                    self.replacements.set_mount(new, to, mount);
                }
            }
        }
    }

    /// Frees the child slots whose child is gone or no longer `owner`'s (the hooks free a slot
    /// when its child dies or changes team; read from the hooks, static).
    fn free_moved_children(&self, mount: &mut Mount, owner: PlayerId) {
        for slot in &mut mount.children {
            if slot.is_some_and(|child| self.units.get(child).is_none_or(|u| u.owner != owner)) {
                *slot = None;
            }
        }
    }

    /// Links a replacement to its source class and the class it began as, keeping any weapon
    /// state already carried to it.
    fn link_replacement(&mut self, new: EntityId, parent: ContentKey, original: ContentKey) {
        let mounts = self.replacements.actors.get(new).map(|actor| actor.mounts.clone()).unwrap_or_default();
        self.replacements.actors.insert(new, Actor { parent: Some(parent), original: Some(original), mounts });
    }

    fn copy_replacement_stats(&mut self, db: &ContentDb, source: &Entity, new: EntityId, energy: Option<[Fixed; 2]>) {
        let new_vessel = self.units.get(new).is_some_and(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station));
        if matches!(source.kind, EntityKind::Craft | EntityKind::Station) && new_vessel {
            self.autonomy.copy_to(source.id, new);
            self.edit_alert(new, self.alert_of(source.id));
        }
        if new_vessel { self.apply_owner_shield_upgrade(db, new); }
        let Some(unit) = self.units.get_mut(new) else { return };
        unit.hull[0] = scaled(source.hull, unit.hull);
        let old_shields = source.shields.view();
        let faces = if unit.shields.directional { 4 } else { 1 };
        for (face, old) in old_shields.iter().take(faces).enumerate() {
            unit.shields.now[face] = scaled(*old, unit.shields.view()[face]);
        }
        if let (Some(old), Some(crew)) = (source.crew, &mut unit.crew) {
            crew[0] = scaled(old, *crew);
        }
        if let Some(energy) = energy && let Some(pool) = db.unit(unit.def).and_then(crate::specials::energy_def) {
            let transferred = scaled(energy, [pool.max, pool.max]);
            self.specials.set_energy(&self.units, db, new, transferred);
        }
    }

    /// `transferStats` beyond the four fractions, under the Fleet Operations hooks (read from the
    /// hooks, static; the 3.x, 4.x and Roots hooks alike unless marked):
    /// - each system the new craft has takes the source's state: its health as a fraction of the
    ///   source's maximum (left whole when the source's maximum is zero), whether it is online, its
    ///   permanent-disable flag and its timed disable. A system the source lacks is offline there,
    ///   so it arrives offline and the engine's step rule brings it back.
    /// - a slowing effect on the source is copied onto a new craft ([`crate::specials::Specials::copy_slow`]).
    /// - the other timed effects on the source are copied unscaled with the time they have left
    ///   ([`crate::specials::Specials::copy_timed_effects`]).
    /// - Roots only: a recrew the source has pending stays pending on the new unit, and when both
    ///   objects are yards (class label `shipyard` or `starbase`) the new one takes the source's rally point
    ///   ([`crate::production::Production::copy_rally`]). Roots copies no planet state: a planet
    ///   replaced by a planet keeps its new class's colony state.
    ///
    /// The hooks also merge the source's per-team visibility and seen masks into the new object's;
    /// STA64 derives sight each tick and keeps no such mask for ships, so nothing is carried.
    fn copy_replacement_systems(&mut self, db: &ContentDb, source: &Entity, new: EntityId) {
        if !db.profile().has_fo_hook() {
            return;
        }
        let vessel = |kind: EntityKind| matches!(kind, EntityKind::Craft | EntityKind::Station);
        let Some(unit) = self.units.get(new).cloned() else { return };
        if db.profile() == sta_content::Profile::Fo4 {
            self.production.copy_rally(source, &unit, db);
        }
        if unit.kind == EntityKind::Craft {
            self.specials.copy_slow(source.id, new, self.clock);
        }
        self.specials.copy_timed_effects(source.id, new, self.clock);
        if !vessel(source.kind) || !vessel(unit.kind) {
            return;
        }
        let Some(def) = db.unit(unit.def) else { return };
        let full: [Fixed; 5] = def.system_hit_points;
        let absent = def.systems_absent;
        let old_row = self.subsystems.get(source.id).unwrap_or_default();
        let old_permanent = self.craft_systems.get(source.id).permanent;
        let mut present = 0u8;
        for (n, full) in full.into_iter().enumerate() {
            // The hooks copy onto a system only while the new craft has it online, which a new
            // craft does for every system its class gives hit points.
            if full <= Fixed::ZERO || absent & (1 << n) != 0 {
                continue;
            }
            let bit = 1u8 << n;
            present |= bit;
            if let Some([now, max, _]) = self.system_points(source.id, n) && max > Fixed::ZERO {
                let share = (now / max).clamp(Fixed::ZERO, Fixed::ONE);
                let damage = (full - full * share).clamp(Fixed::ZERO, full);
                self.subsystems.edit(new, |r| r.damage[n] = damage.to_bits());
            }
            let off = self.system_switched_off(source.id, n);
            self.set_system_switch(new, n, off);
            let permanent = old_permanent & bit;
            let latched = old_row.destroyed(n) && self.subsystems.get(new).is_some_and(|r| r.damage[n] > 0);
            self.subsystems.edit(new, |r| r.set_destroyed(n, latched));
            // STA64 marks a system the step rule brings back; a destroyed one waits for repair and a
            // permanently disabled one for its flag.
            let returning = off && permanent == 0 && !latched;
            self.craft_systems.edit(new, |r| {
                r.permanent = (r.permanent & !bit) | permanent;
                r.returning = if returning { r.returning | bit } else { r.returning & !bit };
            });
        }
        self.specials.copy_timed_disables(source.id, new, present, self.clock);
        if present & (1 << crate::combat::damage::system(crate::command::Subsystem::Shields)) != 0 {
            self.copy_downed_shields(source, new);
        }
        if db.profile() == sta_content::Profile::Fo4 {
            self.recrew.copy_pending(source.id, &unit, db);
        }
    }

    /// What the Fleet Operations hooks' replace weapon hands every new unit whatever
    /// `transferStats` says (read from the hooks, static; the 3.x, 4.x and Roots hooks alike):
    /// - a craft built from a craft takes its motion while its engines are online
    ///   ([`Self::carry_motion`]);
    /// - a mining freighter built from one takes its load, capped at the new hold, when the new
    ///   class mines that resource ([`crate::economy::Economy::carry_cargo`]);
    /// - when both units have a cloaking device, the new one takes the source's device state
    ///   ([`crate::specials::Specials::carry_cloak`]).
    ///
    /// The hooks copy, so a source that stays (`replacementKeepOwner`) keeps its own load and cloak.
    fn carry_replacement_state(&mut self, db: &ContentDb, source: &Entity, new: EntityId) {
        let Some(unit) = self.units.get(new).filter(|u| u.kind == EntityKind::Craft) else {
            return;
        };
        let def = unit.def;
        if source.kind == EntityKind::Craft {
            if let Some(next) = db.unit(def) {
                self.carry_motion(source, new, next);
            }
            self.economy.carry_cargo(db, source.id, new, def);
        }
        self.specials.carry_cloak(db, &mut self.units, source, new);
    }

    /// The source craft's speed and turn rate onto the new craft `new` of class `next`, when the
    /// new craft's engines are online: a craft starts with a system online only when its class
    /// gives that system hit points, so a class without engine hit points starts still (read from
    /// the hooks and the executable, static).
    fn carry_motion(&mut self, source: &Entity, new: EntityId, next: &sta_content::UnitDef) {
        let Some(vessel) = self.units.get_mut(new) else { return };
        if !vessel.flags.contains(UnitFlags::ENGINES_OFF) && next.system_hit_points[0] > Fixed::ZERO {
            vessel.speed = source.speed;
            vessel.omega = source.omega;
        }
    }

    /// Rank promotion replaces one vessel with its authored class, without a
    /// construction admission or a weapon activation. The clean hook passes
    /// the current order, name, relative stats and group to its replacement.
    pub(crate) fn promote_vessel(&mut self, db: &ContentDb, id: EntityId, key: ContentKey) -> Option<EntityId> {
        self.exchange_vessel(db, id, key, false)
    }

    /// A2FOODFVariants uses the ordinary replacement handoff. The captured
    /// vessel retains its personnel and damage and pays no rank cost.
    pub(crate) fn swap_owner_class(&mut self, db: &ContentDb, id: EntityId, key: ContentKey) -> Option<EntityId> {
        self.exchange_vessel(db, id, key, true)
    }

    fn exchange_vessel(&mut self, db: &ContentDb, id: EntityId, key: ContentKey, capture: bool) -> Option<EntityId> {
        let source = self.units.get(id)?.clone();
        let next = db.unit(key)?;
        let kind = EntityKind::of_def(next);
        if kind != source.kind || !matches!(kind, EntityKind::Craft | EntityKind::Station) {
            return None;
        }
        let capacity = db.unit(source.def).and_then(|d| self.specials.pool(id, d)).map_or(Fixed::ZERO, |pool| pool.max);
        let energy = self.specials.energy_of(id).unwrap_or(capacity);
        let new = self.spawn_unqueued_def(key, source.owner, source.pos, source.heading)?;
        self.copy_preserved_weapons(db, &source, new);
        self.copy_replacement_stats(db, &source, new, Some([energy, capacity]));
        self.hand_on_race(db, id, new);
        if let Some(name) = self.handed_on_craft_name(id) {
            self.set_craft_name(new, &name);
            self.events.push(SimEvent::NameHandedOn { old: id, new });
        }
        if let Some(mode) = self.attack_modes.get(id).copied() {
            self.attack_modes.insert(new, mode);
        }
        if kind == EntityKind::Craft {
            let vessel = self.units.get_mut(new).expect("newly promoted vessel");
            vessel.target = source.target;
            vessel.speed = source.speed;
            vessel.omega = source.omega;
            self.movement.transfer_course(id, new);
            self.groups.replace_member(id, new, &self.units);
            self.scripted.replace_actor(id, new);
            self.wormhole_transit.replace_craft(id, new);
        }
        self.replace_follow_goal(id, new);
        let vessel = self.units.get(new).expect("newly promoted vessel");
        self.production.replace_rally_entity(id, vessel, db);
        self.recrew.transfer(id, vessel, db);
        self.weapons.promote_attacker(db, &self.units, id, new, crate::combat::weapons::armed(db, next));
        self.dying.replace_attacker(id, new);
        self.death_rings.replace_attacker(id, new);
        let original = self.replacements.actors.get(id).and_then(|actor| actor.original).unwrap_or(source.def);
        self.link_replacement(new, source.def, original);
        self.fleet_ops4.replace_carrier(id, new);
        if capture {
            self.carry_capture_state(db, &source, new, next);
        }
        self.log_successor(db, &source, new, LogEntry::GoesOn);
        self.retire(id);
        self.events.push(SimEvent::Replaced { old: id, new, select: true });
        self.push_build_items(new);
        Some(new)
    }

    /// The race a replacement gives `new`, which takes the place of `old`.
    ///
    /// Every Fleet Operations hook hands on the race the old object has at that moment, whatever the new one's class
    /// says, and to every new object, hidden helpers included: what a chain of replacements ends in has the race of the
    /// object it began with. Only an old object without a race leaves the new one its own (read from the hooks, static).
    /// Native hands on a race a capture or a script gave, and to vessels alone. No Armada game replaces.
    fn hand_on_race(&mut self, db: &ContentDb, old: EntityId, new: EntityId) {
        use sta_content::Profile;
        let race = match db.profile() {
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => self.unit_race(old).map(str::trim).filter(|race| !race.is_empty()),
            Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => self.attrs.race(old)
                .filter(|_| self.units.get(new).is_some_and(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station))),
        };
        let Some(race) = race.map(str::to_owned) else { return };
        // Spelled as a class spells its own it is no override.
        if self.attrs.race(new).is_some() || self.unit_race(new).is_none_or(|own| !own.trim().eq_ignore_ascii_case(&race)) {
            self.attrs.set_race(new, &race);
        }
    }

    fn carry_capture_state(&mut self, db: &ContentDb, source: &Entity, new: EntityId, next: &sta_content::UnitDef) {
        let old = source.id;
        let before = db.unit(source.def).expect("live vessel");
        let vessel = self.units.get_mut(new).expect("just exchanged");
        if let (Some(crew), Some(now)) = (source.crew, &mut vessel.crew) {
            now[0] = crew[0].min(now[1]);
        }
        vessel.flags.0 |= source.flags.0 & (UnitFlags::WEAPONS_OFF.0 | UnitFlags::ENGINES_OFF.0);
        let key = vessel.def;
        if let Some(label) = self.labels.get(old).cloned() { self.labels.insert(new, label); }
        self.perception.remove(new);
        if let Some(owner) = self.perception.get(old).copied() { self.perception.insert(new, owner); }
        let xp = self.experience(old);
        if xp != Fixed::ZERO { self.ranks.insert(new, xp); }
        self.craft_systems.transfer(old, new);
        if let Some(mut row) = self.subsystems.get(old) {
            for (n, damage) in row.damage.iter_mut().enumerate() {
                let from = before.system_hit_points[n];
                let to = next.system_hit_points[n];
                *damage = scaled([Fixed::from_bits(*damage), from], [Fixed::ZERO, to]).to_bits();
            }
            self.subsystems.edit(new, |state| *state = row);
        }
        self.weapons.ammunition.carry_stores(old, new, before, next);
        self.weapons.retarget_replacement_shots(db, &self.units, old, new);
        if source.kind == EntityKind::Craft {
            self.economy.carry_cargo(db, old, new, key);
            self.specials.carry_cloak(db, &mut self.units, source, new);
        }
    }

    /// `Edit::ScriptReplace`: the Fleet Operations hook's `ReplaceObject` (read from the hook and
    /// the executables, static). The new unit is built where the old one stood, for its owner,
    /// with its race and label, at full health with its class's crew, energy and no orders, and
    /// nothing is selected; the old unit then goes silently. When the new unit is a craft, the hook
    /// also carries over (motion, load and experience only from a craft):
    /// - its motion (speed and turn rate), when the new craft's engines are online: a craft starts
    ///   with a system online only when its class gives that system hit points, so a class
    ///   without engine hit points starts still (read from the executable, static);
    /// - ordnance and beams in flight at the old unit, which go on to the new one;
    /// - the cloaking device's state, when both have one;
    /// - the state of `preserveStatus` weapons, as a rank-up does (`copy_preserved_weapons`);
    /// - a mining freighter's load, capped at the new hold, when the new class mines it;
    /// - on Roots, the old craft's experience less its class's `nextRankXP`, a negative remainder
    ///   included (a plain subtraction, read from the executable, static).
    ///
    /// Only when both are craft does the new one get a replacement link, so other handles of the
    /// old unit follow it ([`SimEvent::Replaced`]); otherwise they see the old unit gone.
    pub(crate) fn script_replace(&mut self, request: u64, old: EntityId, odf: ContentKey) -> bool {
        let Some(db) = self.content.clone().filter(|db| db.profile().has_fo_hook()) else { return false };
        let Some(source) = self.units.get(old).filter(|u| !u.flags.contains(UnitFlags::DYING)).cloned() else { return false };
        let Some(next) = db.unit(odf) else { return false };
        let craft = EntityKind::of_def(next) == EntityKind::Craft;
        let Some(new) = self.spawn_def(odf, source.owner, source.pos, source.heading) else { return false };
        self.hand_on_race(&db, old, new);
        if let Some(label) = self.labels.get(old).cloned() {
            self.labels.insert(new, label);
        }
        // Motion, cargo and experience only from a craft to a craft; ordnance and the cloak to
        // any new craft.
        let linked = craft && source.kind == EntityKind::Craft;
        if linked {
            self.carry_motion(&source, new, next);
            self.economy.carry_cargo(&db, old, new, odf);
            if db.profile() == sta_content::Profile::Fo4 {
                let next_rank = db.unit(source.def).and_then(|d| d.rank.as_ref()).and_then(|r| r.promotion.as_ref()).map_or(Fixed::ZERO, |p| p.required_xp);
                let left = Fixed::from_bits(self.experience(old).to_bits().saturating_sub(next_rank.to_bits()));
                if left != Fixed::ZERO {
                    self.ranks.insert(new, left);
                }
            }
        }
        if craft {
            self.copy_preserved_weapons(&db, &source, new);
            self.weapons.retarget_replacement_shots(&db, &self.units, old, new);
            self.specials.carry_cloak(&db, &mut self.units, &source, new);
        }
        if linked {
            let original = self.replacements.actors.get(old).and_then(|actor| actor.original).unwrap_or(source.def);
            self.link_replacement(new, source.def, original);
            // What it hit last and is still dying is the new craft's kill, as after a promotion (STA64's own rule;
            // not measured).
            self.dying.replace_attacker(old, new);
            self.death_rings.replace_attacker(old, new);
        }
        // Stations are craft in the engine, so their entry goes on as well (read from the hook, static).
        self.log_successor(&db, &source, new, LogEntry::GoesOn);
        self.retire(old);
        if linked {
            self.events.push(SimEvent::Replaced { old, new, select: false });
        } else {
            self.events.push(SimEvent::Departed { id: old, how: crate::event::Departure::Replaced });
        }
        self.events.push(SimEvent::ScriptSpawned { request, id: new });
        true
    }

    /// Roots' production hold on a replacement weapon (read from the hook, static): when the
    /// low byte of the weapon's `requiredCrew` is not zero and its owner has anything in its
    /// build queue, the job in progress included, the weapon does nothing. An order to use it is
    /// dropped, an instant replacement waits, and its shot timer and `replacementInstantCycle`
    /// timer stand still; only the first `replacementInstantDelay` runs on. Other games never
    /// hold. Limit: on an owner that is not a producer the hook reads an unrelated field of the
    /// object in place of the queue; STA64 never holds such a weapon.
    pub(crate) fn queue_holds_replacement(&self, db: &ContentDb, id: EntityId, hardpoint: usize) -> bool {
        // The hook tests one byte of the integer it loads: a value of 256 holds nothing.
        db.profile() == sta_content::Profile::Fo4
            && self.production.has_queue(id)
            && self.replacement_weapon(db, id, hardpoint)
                .and_then(|weapon| weapon.replace.as_ref())
                .is_some_and(|rule| rule.options.required_crew as u8 != 0)
    }

    /// Each tick, before the replacement rows run: the orders to hand on are recorded
    /// ([`orders`]), and the timers Roots' production hold stops
    /// ([`Sim::queue_holds_replacement`]) are put off by the tick, the weapon's shot timer and
    /// its instant cycle alike.
    pub(crate) fn step_replacement_holds(&mut self) {
        let Some(db) = self.content.clone() else { return };
        self.record_carried_orders(&db);
        // The weapons of a paused craft stand still ([`Sim::hold_weapon_waits`]).
        let paused = self.specials.skipped_updates(db.profile(), self.clock);
        for (_, actor) in self.replacements.actors.iter_mut().filter(|(id, _)| paused.binary_search(id).is_ok()) {
            for (_, mount) in actor.mounts.iter_mut().filter(|(_, mount)| mount.ready >= self.clock) {
                mount.ready = mount.ready.saturating_add(1);
            }
        }
        if db.profile() != sta_content::Profile::Fo4 {
            return;
        }
        self.step_pending_replacements(&db);
        let held: Vec<(EntityId, usize)> = self.replacements.actors.iter()
            .flat_map(|(id, actor)| actor.mounts.iter().filter(|(_, mount)| mount.ready > self.clock).map(move |(index, _)| (id, *index)))
            .filter(|&(id, index)| paused.binary_search(&id).is_err() && self.queue_holds_replacement(&db, id, index))
            .collect();
        for (id, index) in held {
            if let Some(mut mount) = self.replacements.mount(id, index).cloned() {
                mount.ready = mount.ready.saturating_add(1);
                self.replacements.set_mount(id, index, mount);
            }
        }
        if !self.start_effects.is_empty() {
            let mut start_effects = std::mem::take(&mut self.start_effects);
            start_effects.hold_cycles(|id, slot| paused.binary_search(&id).is_err() && self.queue_holds_replacement(&db, id, slot));
            self.start_effects = start_effects;
        }
    }

    pub(crate) fn order_replacements(
        &mut self, db: &ContentDb, player: PlayerId, ids: &[EntityId], slot: u8, target: Target,
    ) -> bool {
        // The selection can contain the same entity more than once on the wire.
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let mut accepted = false;
        for id in ids {
            let Some(source) = self.units.get(id).filter(|u| !player.is_player() || u.owner == player) else { continue };
            let Some(def) = db.unit(source.def) else { continue };
            let Some((mount, SpecialKind::Replace, weapon)) = self.ordered_special(db, id, slot) else { continue };
            // A given one keeps its state under its own slot, which it shares with its timers.
            let index = if mount < def.hardpoints.len() { mount } else { granted_slot(weapon.key) };
            if self.replacement_weapon(db, id, index).is_none() { continue; }
            if db.profile().has_fo_hook() && !weapon.fleet_policy.override_subsystem
                && (source.flags.contains(UnitFlags::WEAPONS_OFF)
                    || self.specials.a2_held(id, crate::command::Subsystem::Weapons, self.clock))
            {
                continue;
            }
            self.make_first_waits(db, id);
            accepted |= self.execute_replacement(db, id, index, weapon, target, true);
        }
        accepted
    }

    /// `replacementMode` 3 and 4 under the Fleet Operations hooks (read from the hooks, static,
    /// every hook build alike): one replacement, at the slot origin (no offset), admitted
    /// without any test (no tech, capacity, same-class or empty-entry test). Mode 3 builds the
    /// class its source's object label names: the map's or script's label, else the class
    /// `label`; mode 4 builds its source class's `nextrankClass`, whatever its rank keys say.
    /// The original dereferences a missing class (a label naming no class, an object with only
    /// its generated name, no `nextrankClass`); STA64 builds nothing then.
    fn label_or_rank_choice(&self, db: &ContentDb, id: EntityId, source: ContentKey, mode: i64) -> Option<(ContentKey, [Fixed; 3])> {
        let name = if mode == 3 { self.labels.get(id)?.as_str() } else { db.unit(source)?.next_rank_class.as_deref()? };
        db.key(name).filter(|&key| db.unit(key).is_some()).map(|key| (key, [Fixed::ZERO; 3]))
    }

    /// Which admission tests the slot that chose `key` skips: those its keys skip ([`admission_bypass`]), and both for a
    /// class the tech tree does not name where [`UnknownClass`] admits it.
    fn slot_bypass(&self, db: &ContentDb, id: EntityId, rule: &ReplaceDef, key: ContentKey) -> (bool, bool) {
        let unknown = rule.mode == 0
            && UnknownClass::of(db.profile()) == UnknownClass::AdmittedInModeZero
            && db.tech_tree().zip(db.name(key)).is_some_and(|(tree, name)| !tree.names(name));
        if unknown {
            return (true, true);
        }
        admission_bypass(db.profile(), &rule.options, self.ai_skips_tech(db, id))
    }

    fn replacement_choices(
        &mut self, db: &ContentDb, id: EntityId, source: ContentKey, rule: &ReplaceDef, room: usize,
    ) -> Vec<(ContentKey, [Fixed; 3])> {
        let options = &rule.options;
        if matches!(rule.mode, 3 | 4) && db.profile().has_fo_hook() {
            return self.label_or_rank_choice(db, id, source, rule.mode).into_iter().collect();
        }
        if matches!(rule.mode, 3 | 4) {
            let lineage = self.replacements.actors.get(id);
            let key = if rule.mode == 3 {
                lineage.and_then(|actor| actor.parent)
            } else {
                Some(lineage.and_then(|actor| actor.original).unwrap_or(source))
            };
            return key.filter(|&key| db.unit(key).is_some())
                .filter(|&key| crate::tech::replacement_allowed(db, self,
                    id, key, true, admission_bypass(db.profile(), options, self.ai_skips_tech(db, id)).1, options.keep_owner, false).1)
                .map(|key| (key, [Fixed::ZERO; 3])).into_iter().collect();
        }
        let owner = self.units.get(id).expect("replacement source exists").owner;
        let race = self.attrs.player_race(owner)
            .or_else(|| db.unit(source).map(|def| def.race.as_str())).unwrap_or_default().to_owned();
        let source_name = db.name(source).unwrap_or_default();
        let mut selected = rule.chosen(&race, source_name);
        if rule.mode == 0 {
            selected.truncate(room);
        }
        let mut out = Vec::new();
        for group in selected {
            let Some(option) = weighted(self, &group.classes) else { continue };
            let Some(key) = db.key(&option.odf).filter(|&key| db.unit(key).is_some()) else { continue };
            if options.ignore_same_class && key == source {
                continue;
            }
            let (skip_tech, skip_cap) = self.slot_bypass(db, id, rule, key);
            let reversed = reverses_tech(db.profile(), rule.mode);
            let (available, capacity) = crate::tech::replacement_allowed(
                db, self, id, key, skip_tech, skip_cap, options.keep_owner, reversed,
            );
            // The DLL's mode 1 explicitly reverses the ordinary tech test.
            if !capacity || reversed == available {
                continue;
            }
            let offset = if rule.mode == 2 {
                group.classes.iter().position(|item| std::ptr::eq(item, option))
                    .and_then(|index| rule.entries.first()?.classes.get(index))
                    .map_or(option.offset, |first| first.offset)
            } else {
                option.offset
            };
            out.push((key, offset));
        }
        out
    }

    /// Fire a single mount. Preparation validates all costs before creating
    /// anything and commits energy/resources only if at least one ship spawns.
    pub(crate) fn execute_replacement(
        &mut self, db: &ContentDb, id: EntityId, index: usize, weapon: &WeaponDef,
        target: Target, manual: bool,
    ) -> bool {
        let Some(rule) = weapon.replace.as_ref() else { return false };
        let options = &rule.options;
        // Only a craft or station can have lost its hull: an effect object has none, and the hooks' weapon does not ask
        // (read from the hooks, static).
        let Some(source) = self.units.get(id).filter(|u| (u.hull[0] > Fixed::ZERO || !matches!(u.kind, EntityKind::Craft | EntityKind::Station))
            && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)).cloned() else { return false };
        if manual && weapon.base.need_target == Some(true) && target == Target::None {
            return false;
        }
        // An order at a point sets the weapon's point, one at an object leaves it (read from the
        // executable, static); only `warpIn` reads it (`warp_goal` below).
        let warp_in = options.warp_in && db.profile().has_fo_hook();
        let left_out = if OpenSpotRules::of(db.profile()).source_blocks() { EntityId::NONE } else { id };
        if warp_in && let Target::Point(at) = target {
            let mut mount = self.replacements.mount(id, index).cloned().unwrap_or_default();
            mount.last_point = (at != Vec3::ZERO).then_some(at);
            self.replacements.set_mount(id, index, mount);
        }
        let aim = match target {
            Target::Entity(target) => {
                let Some(unit) = self.units.get(target).filter(|u| u.hull[0] > Fixed::ZERO) else { return false };
                unit.pos
            }
            Target::Point(at) => at,
            Target::None => source.pos,
        };
        let mut mount = self.replacements.mount(id, index).cloned().unwrap_or_default();
        if manual && self.clock < mount.ready {
            return false;
        }
        // Roots: an order given while the owner lacks the weapon's special energy is kept, not
        // dropped, unless `warpInSpeed` is zero (read from the hook, static).
        if manual && db.profile() == sta_content::Profile::Fo4 && options.warp_speed != Fixed::ZERO
            && self.replacement_energy_after(db, id, weapon) < Fixed::ZERO
        {
            mount.pending = Some(target);
            self.replacements.set_mount(id, index, mount);
            return true;
        }
        if manual && mount.pending.is_some() {
            mount.pending = None;
            self.replacements.set_mount(id, index, mount.clone());
        }
        self.free_moved_children(&mut mount, source.owner);
        mount.children.resize(options.concurrent_children, None);
        let room = if options.concurrent_children == 0 { usize::MAX }
            else { mount.children.iter().filter(|slot| slot.is_none()).count() };
        if room == 0 {
            return false;
        }
        let Some(def) = db.unit(source.def) else { return false };
        // A manual activation the team cannot pay says its first lack under the Fleet Operations 4
        // and Roots hooks, and nothing is charged (read from the hooks, static; the 3.x hook is not
        // read). INTERIM: STA64 tests the free children before the costs, the hooks after them.
        let says_refusal = manual && db.profile().is_fleet_ops4_family()
            && !self.queue_holds_replacement(db, id, index);
        let stock = self.economy.stock_of(source.owner);
        let costs = self.economy.weapon_cost(source.owner, &options.cost);
        let crew = self.economy.crew_of(source.owner);
        let crew_short = options.crew_cost > crew.unwrap_or(Fixed::ZERO);
        let energy_capacity = self.specials.pool(id, def).map_or(Fixed::ZERO, |pool| pool.max);
        let current_energy = self.specials.energy_of(id).unwrap_or(energy_capacity);
        // Roots tests and spends the special energy on every activation, instant ones too (read
        // from the hook, static).
        let charged = manual || db.profile() == sta_content::Profile::Fo4;
        let energy = if charged { current_energy - weapon.energy_cost } else { current_energy };
        // Both hooks test the special energy before the resources and refuse a short one silently.
        let says_refusal = says_refusal && energy >= Fixed::ZERO;
        let price = PriceTest::of_weapon(db.profile());
        let first_lack = |officers_short| afford::start_shortfall(price, &stock, &costs, officers_short, crew_short);
        if let Some(n) = rule.required_officers.filter(|&n| n != 0)
            && let Some(cap) = self.officer_limit(source.owner)
        {
            let required = Fixed::from_int(n.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
            let after = self.officer_census(source.owner) + required;
            if (n > 0 && cap > Fixed::ZERO && after > cap) || (n < 0 && after < cap) {
                // A negative requirement (the census must reach the limit) is no officer shortage.
                if says_refusal && n > 0 && let Some(shortage) = first_lack(true) {
                    self.events.push(SimEvent::StartRefused { by: id, shortage });
                }
                return false;
            }
        }
        // `requiredCrew`: the 3.x hook needs the team's crew pool to hold that many and spends
        // none; the Evolution hook reads it and never uses it (read from the hooks, static). Roots
        // holds the weapon while its owner has something queued (`queue_holds_replacement`).
        if self.queue_holds_replacement(db, id, index) {
            return false;
        }
        // Roots: with `warpInSpeed` exactly zero an activation short of special energy is not
        // held back; instead an owner with no live child destroys itself (a real death), and one
        // with a live child does nothing (read from the hook, static).
        if db.profile() == sta_content::Profile::Fo4 && options.warp_speed == Fixed::ZERO && energy < Fixed::ZERO {
            if mount.children.iter().all(Option::is_none) {
                self.kill_by_damage(id);
            }
            return false;
        }
        if db.profile() == sta_content::Profile::Fo3 && options.required_crew > 0
            && let Some(crew) = self.economy.crew_of(source.owner)
            && crew < Fixed::from_int(options.required_crew.min(i64::from(i32::MAX)) as i32)
        {
            return false;
        }
        // `charged` covers every manual activation, so its energy test is the one above.
        if charged && energy < Fixed::ZERO || manual && (afford::first_short(price, &stock, &costs).is_some() || crew_short)
        {
            if says_refusal && let Some(shortage) = first_lack(false) {
                self.events.push(SimEvent::StartRefused { by: id, shortage });
            }
            return false;
        }
        // `required*`: after the cost check the 3.x hook also needs each pool to hold its required
        // amount times the team's cost multiplier, and spends none of it; the Evolution and Roots hooks
        // never gate on them (read from the hooks, static).
        if manual && db.profile() == sta_content::Profile::Fo3 && options.required != [Fixed::ZERO; 4]
            && self.economy.weapon_cost(source.owner, &options.required).iter().zip(&stock)
                .any(|(&required, &balance)| required > balance)
        {
            return false;
        }
        let choices = self.replacement_choices(db, id, source.def, rule, room);
        if choices.is_empty() {
            return false;
        }
        // The hooks hand on one recorded order (`orders`); Native keeps its own rule: the attack
        // target, else the move target with its waypoints.
        let carried = if options.maintain_orders { self.carried_orders(db, &source) } else { None };
        let native_carry = (options.maintain_orders && !db.profile().has_fo_hook())
            .then(|| (self.weapons.attack_of(id).filter(|&target| target != id), self.movement.course(id).cloned()));
        // `replacementKeepName` hands the source's name to every result (`crate::craft_names`). No
        // stock engine has the weapon or the key (read from the executables, static).
        let keeps_name = options.keep_name
            && !db.profile().is_stock_armada();
        let name = if keeps_name { self.handed_on_craft_name(id) } else { None };
        // The first ship or station that takes the name.
        let mut named = None;
        let original = self.replacements.actors.get(id).and_then(|actor| actor.original).unwrap_or(source.def);
        // Fleet Operations `warpIn` (`crate::warp_in`): one start off the map for the activation;
        // the destination is the target object when it is an enemy of the source, else the
        // weapon's last point other than the zero vector (an order at an object leaves the point
        // of an earlier order at a point), else a computer owner's current base site
        // (`crate::base_sites`), else the owner (read from the hooks, static).
        let off_map = if warp_in { self.off_map_pose() } else { None };
        let warp_goal = match target {
            Target::Entity(t) if self.is_enemy_target(&source, t) => aim,
            _ => mount.last_point.or_else(|| self.computer_base_site(source.owner)).unwrap_or(source.pos),
        };
        let mut flights = Vec::new();
        let mut spawned = Vec::new();
        // Whether the first choice (the hooks' slot 0) spawned: only it may join a numbered group.
        let mut first_spawned = false;
        for (slot, (key, [x, y, z])) in choices.into_iter().enumerate() {
            // Each result joins the census before the next one is admitted.
            // Retain this mode's tech test (including mode 1's reversal), so
            // an XML alternative must still satisfy tech and cap together.
            let (skip_tech, skip_cap) = self.slot_bypass(db, id, rule, key);
            let reversed = reverses_tech(db.profile(), rule.mode);
            let (available, capacity) = crate::tech::replacement_allowed(
                db, self, id, key, matches!(rule.mode, 3 | 4) || skip_tech, skip_cap,
                options.keep_owner, reversed,
            );
            if !(matches!(rule.mode, 3 | 4) && db.profile().has_fo_hook()) && (!capacity || reversed == available) {
                continue;
            }
            let mut at = ReplaceClass::place(aim, source.heading, [x, y, z]);
            if warp_in {
                // The offset in world axes, then the open-spot search with nothing left out.
                let goal = Vec3 { x: warp_goal.x + x, y: warp_goal.y + y, z: warp_goal.z + z };
                at = self.open_spot(db, key, EntityId::NONE, goal);
            } else if options.find_open_spot || options.warp_in {
                at = self.open_spot(db, key, left_out, at);
            }
            let craft = db.unit(key).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft);
            // A craft warping in starts off the map, the offset turned with the start's facing. A
            // result that is not a craft, or a map without bounds, has no flight: it is built at
            // its destination (INTERIM: not read).
            let (entry, heading) = match off_map.filter(|_| craft) {
                Some((start, facing)) => {
                    let mut entry = ReplaceClass::place(start, facing, [x, y, z]);
                    if options.find_open_spot {
                        entry = self.open_spot(db, key, left_out, entry);
                    }
                    (entry, facing)
                }
                None if options.warp_in && !warp_in && (at.x != source.pos.x || at.z != source.pos.z) => {
                    (self.open_spot(db, key, left_out, source.pos), source.heading)
                }
                None => (at, source.heading),
            };
            let Some(new) = self.spawn_unqueued_def(key, source.owner, entry, heading) else { continue };
            first_spawned |= slot == 0;
            self.copy_preserved_weapons(db, &source, new);
            if options.transfer_extra_weapons && let Some(def) = db.unit(key) {
                self.specials.copy_fleet_extra_weapons(id, new, def, self.clock);
                let gained: Vec<_> = self.specials.fleet_extra_weapons(new, self.clock).collect();
                for weapon in gained {
                    self.start_granted_wait(db, new, weapon);
                }
            }
            self.link_replacement(new, source.def, original);
            let new_vessel = self.units.get(new).is_some_and(|unit| {
                matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
            });
            self.hand_on_race(db, id, new);
            if options.transfer_stats {
                self.copy_replacement_stats(db, &source, new, (!options.reset_energy).then_some([energy, energy_capacity]));
                self.copy_replacement_systems(db, &source, new);
            }
            if db.profile().has_fo_hook() {
                self.carry_replacement_state(db, &source, new);
            }
            // `replacementResetSpecialEnergy` fills the new craft's pool after its spawn engage
            // (Roots) and the stat transfer, so the engage's cost is not kept (read from the hook,
            // static).
            if options.reset_energy && let Some(max) = self.units.get(new).and_then(|u| db.unit(u.def)).and_then(|def| self.specials.pool(new, def)).map(|pool| pool.max) {
                self.specials.set_energy(&self.units, db, new, max);
            }
            if options.reset_crew && let Some(crew) = self.units.get_mut(new).and_then(|unit| unit.crew.as_mut()) {
                crew[0] = crew[1];
            }
            if new_vessel && let Some(name) = &name {
                self.set_craft_name(new, name);
                named.get_or_insert(new);
            }
            if warp_in && entry != at && craft {
                // The flight takes the craft over; a carried order would be overridden by it.
                flights.push((new, at));
            } else if entry != at && self.units.get(new).is_some_and(|u| u.kind == EntityKind::Craft) {
                self.edit_warp_speed(new, Some(options.warp_speed));
                self.apply_scripted(source.owner, &Order::MoveWarp { units: vec![new], to: at, queue: false, mode: None });
            } else if let Some(carried) = &carried {
                self.carry_orders(source.owner, new, carried);
            } else if let Some((attack, course)) = &native_carry && self.units.get(new).is_some_and(|u| u.kind == EntityKind::Craft) {
                if let Some(target) = *attack {
                    self.weapons.order_attack(db, &self.units, source.owner, &[new], target);
                } else {
                    self.set_target(new, source.target);
                    if let Some(course) = course {
                        self.movement.set_waypoints(new, course.waypoints.clone());
                    }
                    self.groups.hand_on_file(id, new);
                }
            }
            spawned.push(new);
        }
        let Some(&last) = spawned.last() else { return false };
        if db.profile().has_fo_hook() {
            for (i, &new) in spawned.iter().enumerate() {
                // Only the first result (the hooks' slot 0) can go on under the old entry.
                let entry = if i == 0 && first_spawned && weapon.replacement_keeps_log {
                    LogEntry::GoesOn
                } else {
                    LogEntry::New(weapon.replacement_log_creation)
                };
                self.log_successor(db, &source, new, entry);
                // `replacementEnemyOfAll`: every hook marks each new object hostile to every other
                // class (`relations`; read from the hooks, static).
                if options.enemy_of_all {
                    self.enemy_of_all.insert(new);
                }
            }
        }
        if manual {
            for (slot, cost) in costs.into_iter().enumerate() {
                if cost != Fixed::ZERO { self.economy.spend(source.owner, slot as u8, taken(stock.get(slot).copied().unwrap_or(Fixed::ZERO), cost)); }
            }
            // The Fleet Operations hooks give a negative `CrewCost` back through the team crew
            // add, which keeps to the team's crew capacity (read from the hooks, static).
            let hook_refund = options.crew_cost < Fixed::ZERO && db.profile().has_fo_hook()
                && self.edit_team_pool(source.owner, crate::command::TeamOp::CrewAddA2, -options.crew_cost);
            if options.crew_cost > Fixed::ZERO {
                self.economy.withdraw_crew(source.owner, options.crew_cost);
            } else if options.crew_cost < Fixed::ZERO && !hook_refund {
                self.economy.edit_team_crew(source.owner, crew.unwrap_or(Fixed::ZERO) - options.crew_cost);
            }
            self.specials.set_energy(&self.units, db, id, energy);
        } else if charged && weapon.energy_cost != Fixed::ZERO {
            self.specials.set_energy(&self.units, db, id, energy);
        }
        // `replacementEvent` (read from the hooks, static): the hooks say it with the speaker's
        // captain voice on the newest vessel when the source goes (`replacementKeepOwner` 0), or
        // on the source when it stays; when that object is not a vessel the other one speaks,
        // and when neither is, nobody does. An absent or unknown event is silent. After the line they play the
        // weapon's `fireSound` (same evidence); the old and the new object stand at the same spot, so the one that
        // lives on carries it.
        if db.profile().has_fo_hook() {
            let vessel = |id: EntityId| self.units.get(id).is_some_and(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station));
            let (first, second) = if options.keep_owner { (id, last) } else { (last, id) };
            if let Some(speaker) = [first, second].into_iter().find(|&who| options.event.is_some() && vessel(who)) {
                self.events.push(SimEvent::ReplacementSaid { speaker, weapon: weapon.key });
            }
            if weapon.fire_sound.is_some() {
                self.events.push(SimEvent::WeaponFireSound { shooter: first, weapon: weapon.key });
            }
        }
        if options.keep_owner {
            mount.ready = self.clock.saturating_add(weapon.refire);
            if options.concurrent_children > 0 {
                let mut spawned = spawned.iter().copied();
                for slot in mount.children.iter_mut().filter(|slot| slot.is_none()) {
                    *slot = spawned.next();
                }
            }
            self.replacements.set_mount(id, index, mount);
        } else {
            if self.units.get(last).is_some_and(|unit| unit.kind == EntityKind::Craft) {
                self.weapons.retarget_replacement_shots(db, &self.units, id, last);
            }
            self.fleet_ops4.replace_carrier(id, last);
            // What the source hit last and is still dying is its successor's kill, as after a promotion (STA64's own
            // rule; not measured).
            self.dying.replace_attacker(id, last);
            self.death_rings.replace_attacker(id, last);
            let before = self.fleet_ops4.rules.retained_footprints.len();
            self.retire(id);
            if options.clears_footprint && def.is_starbase {
                self.fleet_ops4.rules.retained_footprints.truncate(before);
            }
        }
        if let Some(new) = named {
            self.events.push(SimEvent::NameHandedOn { old: id, new });
        }
        if db.profile().has_fo_hook() {
            // `selectMode` (read from the hooks, static): 1 selects every result, 2 none, any
            // other value each result where the source is selected; the first result joins the
            // source's numbered group unless the value is 2 or the new class sets
            // `ignoreInterface` (4.x and Roots; the 3.x hook's group rule is not traced yet).
            self.events.push(SimEvent::Replaced { old: id, new: spawned[0], select: false });
            if options.select_mode != 2 {
                let group = first_spawned && db.profile().is_fleet_ops4_family()
                    && self.units.get(spawned[0]).and_then(|u| db.unit(u.def)).is_some_and(|def| !def.fleet_policy.ignore_interface);
                self.events.push(SimEvent::ReplacementSelect { old: id, results: spawned.clone(), always: options.select_mode == 1, group });
            }
        } else {
            // Native: mode 0 transfers an existing selection to the first result; mode 2
            // preserves the source selection wherever it survives.
            self.events.push(SimEvent::Replaced { old: id, new: spawned[0], select: options.select_mode != 2 });
        }
        for new in spawned {
            self.push_build_items(new);
        }
        // The flights start once each result is complete, so it is built for its owner first. The
        // 3.x hook tests its fleet cap on arrival, the 4.0 and Roots hooks their tech test, each
        // unless its own bypass key is set. The 4.0 and Roots hooks decide the bypass here, at the
        // launch, and keep it with the flight, so the plan the source's computer player holds now
        // counts, not the one it holds on arrival (read from the hooks, static).
        let tested = if db.profile() == sta_content::Profile::Fo3 {
            !options.ignore_fleet_cap
        } else {
            !(options.ignore_tech_tree || self.ai_owner_skips_tech(db, source.owner))
        };
        for (new, to) in flights {
            self.begin_warp_in(new, to, options.warp_speed, tested);
        }
        // Without `replacementMaintainOrders` the hooks stop the source, not the result (read from
        // the hooks, static).
        if warp_in && !options.maintain_orders && self.units.contains(id) {
            let stop = Order::Stop { units: vec![id] };
            self.apply_command(&crate::command::Command { player: source.owner, seq: 0, kind: crate::command::CommandKind::Order(stop) });
        }
        true
    }

    /// Roots: each tick, the kept orders to use a replacement weapon ([`Mount::pending`]): dropped
    /// while the production hold holds the weapon, kept while the owner still lacks the energy,
    /// else carried out as the order would have been (read from the hook, static).
    fn step_pending_replacements(&mut self, db: &ContentDb) {
        let pending: Vec<(EntityId, usize, Target)> = self.replacements.actors.iter()
            .flat_map(|(id, actor)| actor.mounts.iter().filter_map(move |(index, mount)| mount.pending.map(|target| (id, *index, target))))
            .collect();
        for (id, index, target) in pending {
            if self.specials.update_skipped(db.profile(), id, self.clock) {
                continue;
            }
            let Some(weapon) = self.replacement_weapon(db, id, index) else { continue };
            if self.queue_holds_replacement(db, id, index) {
                if let Some(mut mount) = self.replacements.mount(id, index).cloned() {
                    mount.pending = None;
                    self.replacements.set_mount(id, index, mount);
                }
            } else if self.replacement_energy_after(db, id, weapon) >= Fixed::ZERO {
                let weapon = weapon.clone();
                // An earlier row this tick may have carried out or dropped the request.
                let Some(mut mount) = self.replacements.mount(id, index).cloned().filter(|m| m.pending == Some(target)) else { continue };
                mount.pending = None;
                self.replacements.set_mount(id, index, mount);
                self.execute_replacement(db, id, index, &weapon, target, true);
            }
        }
    }

    /// Whether the unit `target` is an enemy of `source`, by the unit-level relation and the
    /// target's perceived owner.
    fn is_enemy_target(&self, source: &Entity, target: EntityId) -> bool {
        use crate::relations::Side;
        let Some(t) = self.units.get(target) else { return false };
        let perceived = self.perception.get(t.id).copied().unwrap_or(t.owner);
        self.diplomacy().with_unlike(&self.enemy_of_all)
            .units_enemy(Side::of(source, source.owner), Side::of(t, perceived))
    }

    /// The owner's special energy less the weapon's `specialEnergyCost`, as the hooks test it.
    pub(crate) fn replacement_energy_after(&self, db: &ContentDb, id: EntityId, weapon: &WeaponDef) -> Fixed {
        let capacity = self.units.get(id).and_then(|u| db.unit(u.def)).and_then(|def| self.specials.pool(id, def)).map_or(Fixed::ZERO, |pool| pool.max);
        self.specials.energy_of(id).unwrap_or(capacity) - weapon.energy_cost
    }

    /// The open-spot search for an object of class `key` near `origin`: a replacement's result, or a computer craft
    /// falling back to its base ([`Sim::step_ai_retreat`]). `without` is no obstacle. The rule is the game's
    /// ([`OpenSpotRules`]).
    pub(crate) fn open_spot(&self, db: &ContentDb, key: ContentKey, without: EntityId, origin: Vec3) -> Vec3 {
        self.open_spot_among(db, key, without, origin, Vec::new())
    }

    /// [`Sim::open_spot`] with `taken` as further obstacles, for the engine's search.
    pub(crate) fn open_spot_among(&self, db: &ContentDb, key: ContentKey, without: EntityId, origin: Vec3, taken: Vec<site::Obstacle>) -> Vec3 {
        match OpenSpotRules::of(db.profile()) {
            OpenSpotRules::Engine { tries } => self.engine_open_spot(db, key, without, origin, taken, tries),
            OpenSpotRules::Ring => self.ring_open_spot(db, key, without, origin),
        }
    }

    /// The Armada II engine's search: it moves the point into the map shrunk by `MAP_EDGE_BUFFER` plus
    /// [`OPEN_SPOT_EDGE_EXTRA`] (whole units, toward zero), then tries `tries` points on square rings
    /// ([`square_rings`]) and answers the first that lies strictly inside the map shrunk by `MAP_EDGE_BUFFER` and
    /// passes the class's placement test ([`site::spot_candidate`]), or the moved point when none does (read from the
    /// executable and the hooks, static).
    fn engine_open_spot(&self, db: &ContentDb, key: ContentKey, without: EntityId, origin: Vec3, taken: Vec<site::Obstacle>, tries: usize) -> Vec3 {
        // Whole units toward zero (`Fixed` is 32.32; integer division truncates toward zero).
        const UNIT: i64 = 1 << 32;
        let buffer = db.rules().cfg.map_edge_margin();
        let margin = Fixed::from_bits((buffer + Fixed::from_int(OPEN_SPOT_EDGE_EXTRA)).to_bits() / UNIT * UNIT);
        let start = crate::boundary::keep_on_map(origin, self.bounds, margin);
        let mut obstacles = taken;
        obstacles.extend(self.site_obstacles_but(db, without));
        let inside = |at: Vec3| self.bounds.is_none_or(|(lo, hi)| {
            lo.x + buffer < at.x && at.x < hi.x - buffer && lo.z + buffer < at.z && at.z < hi.z - buffer
        });
        square_rings()
            .take(tries)
            .map(|(i, j)| Vec3 { x: start.x + Fixed::from_int(i * OPEN_SPOT_STEP), y: start.y, z: start.z + Fixed::from_int(j * OPEN_SPOT_STEP) })
            .find(|&at| inside(at) && site::check_candidate(self.bounds.as_ref(), site::spot_candidate(db, key, at, self.map_depth), obstacles.iter().copied()).is_ok())
            .unwrap_or(start)
    }

    /// Everything that holds ground against a new object, `without` left out ([`crate::production`]'s `site_obstacles`).
    pub(crate) fn site_obstacles_but(&self, db: &ContentDb, without: EntityId) -> Vec<site::Obstacle> {
        let regions = self.regions.iter().enumerate().filter(|(i, _)| !self.region_states.is_removed(*i as u32)).map(|(_, region)| region);
        self.production.site_obstacles(db, &self.units, |id| id == without, regions, &self.fleet_ops4.rules.retained_footprints, self.map_depth)
    }

    /// STA64's own search: rings of eight points, as far apart as the object is wide.
    fn ring_open_spot(&self, db: &ContentDb, key: ContentKey, without: EntityId, origin: Vec3) -> Vec3 {
        let radius = db.unit(key).map_or(Fixed::ZERO, |def| def.radius).max(Fixed::ONE);
        let step = radius + radius;
        for ring in 0..=16 {
            let distance = Fixed::from_int(ring) * step;
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let at = Vec3 { x: origin.x + Fixed::from_int(dx) * distance, y: origin.y, z: origin.z + Fixed::from_int(dz) * distance };
                if self.units.iter().filter(|u| u.id != without).all(|u| {
                    let other = db.unit(u.def).map_or(Fixed::ZERO, |def| def.radius);
                    let x = (at.x - u.pos.x).abs();
                    let z = (at.z - u.pos.z).abs();
                    x.max(z) >= radius + other
                }) {
                    return at;
                }
            }
        }
        origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorldSource, command::{Command, CommandKind}, setup::{Control, GameOptions, GameSetup, PlayerSetup}};
    use sta_content::{CapacityList, DefRef, Hardpoint, MapDef, TechTree, UnitDef, WeaponKind};
    use sta_core::TeamId;
    use std::sync::Arc;

    const OWNER: PlayerId = PlayerId(1);
    const HEADING: (Fixed, Fixed) = (Fixed::ONE, Fixed::ZERO);

    fn fixture(odf: &str) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_in(None, odf)
    }

    fn fixture_in(profile: Option<sta_content::Profile>, odf: &str) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_class(profile, "craft", odf)
    }

    /// [`fixture_in`] with the source of class `class` (a producer, for a build queue).
    fn fixture_class(profile: Option<sta_content::Profile>, class: &str, odf: &str) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_class_with(profile, class, odf, |_| {})
    }

    /// [`fixture_class`] with `edit` applied to the source and the result class.
    fn fixture_class_with(profile: Option<sta_content::Profile>, class: &str, odf: &str, edit: impl Fn(&mut UnitDef)) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_built(profile, class, odf, edit, |builder| builder)
    }

    /// [`fixture_class_with`] with `extra` content added to the builder.
    fn fixture_built(
        profile: Option<sta_content::Profile>, class: &str, odf: &str, edit: impl Fn(&mut UnitDef),
        extra: impl FnOnce(sta_content::ContentBuilder) -> sta_content::ContentBuilder,
    ) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_armed(profile, class, odf, edit, |weapon| weapon, extra)
    }

    /// [`fixture_in`] with `arm` applied to the replacement weapon.
    fn fixture_sounding(profile: Option<sta_content::Profile>, odf: &str, arm: impl FnOnce(WeaponDef) -> WeaponDef) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        fixture_armed(profile, "craft", odf, |_| {}, arm, |builder| builder)
    }

    /// [`fixture_built`] with `arm` applied to the replacement weapon.
    fn fixture_armed(
        profile: Option<sta_content::Profile>, class: &str, odf: &str, edit: impl Fn(&mut UnitDef), arm: impl FnOnce(WeaponDef) -> WeaponDef,
        extra: impl FnOnce(sta_content::ContentBuilder) -> sta_content::ContentBuilder,
    ) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        let mut base = UnitDef::new("replace_base", class);
        base.hull = Fixed::from_int(100);
        base.special_energy_max = Fixed::from_int(100);
        base.hardpoints.push(Hardpoint { weapon: DefRef::new("replace_test"), node: "hp01".into(), arc: None });
        let mut result = UnitDef::new("replace_result", "craft");
        result.hull = Fixed::from_int(200);
        result.special_energy_max = Fixed::from_int(200);
        // A producer source keeps a queued job long enough to watch.
        result.build.ticks = 1_000;
        edit(&mut base);
        edit(&mut result);
        let mut weapon = WeaponDef::new("replace_test", "replaceweapon", WeaponKind::Beam);
        weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        let raw = sta_odf::resolve("replace_test", &mut |_| Some(format!(
            "classLabel = replaceweapon\nreplacement0Class0 = replace_result\n{odf}"
        ))).unwrap();
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        weapon.energy_cost = Fixed::from_int(20);
        weapon.refire = 60;
        weapon.base.need_target = raw.bool("needTarget");
        let weapon = arm(weapon);
        let mut builder = ContentDb::builder();
        if let Some(profile) = profile {
            builder = builder.profile(profile).features(profile.features());
        }
        let db = Arc::new(extra(builder.unit(base).unit(result).weapon(weapon)).build().unwrap());
        let old = db.key("replace_base").unwrap();
        let new = db.key("replace_result").unwrap();
        let sim = Sim::from_setup(&GameSetup {
            seed: 7, content: db.clone(), map: Arc::new(MapDef::empty()),
            players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        (sim, db, old, new)
    }

    fn use_weapon(id: EntityId, target: Target) -> Command {
        Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![id], slot: 0, target }) }
    }

    fn capped_fixture(odf: &str, source_in_cap: bool) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        capped_fixture_with_tree(odf, source_in_cap, "replace_base 0\nreplace_result 0\n")
    }

    fn capped_fixture_with_tree(odf: &str, source_in_cap: bool, tree_text: &str) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        capped_fixture_in(None, odf, source_in_cap, tree_text)
    }

    fn capped_fixture_in(
        profile: Option<sta_content::Profile>, odf: &str, source_in_cap: bool, tree_text: &str,
    ) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        capped_fixture_with(profile, odf, source_in_cap, tree_text, |_| {})
    }

    /// [`capped_fixture_in`] with `edit` applied to the source class.
    fn capped_fixture_with(
        profile: Option<sta_content::Profile>, odf: &str, source_in_cap: bool, tree_text: &str, edit: impl FnOnce(&mut UnitDef),
    ) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        let mut base = UnitDef::new("replace_base", "craft");
        base.hull = Fixed::from_int(100);
        edit(&mut base);
        base.hardpoints.push(Hardpoint { weapon: DefRef::new("replace_test"), node: "hp01".into(), arc: None });
        let mut result = UnitDef::new("replace_result", "craft");
        result.hull = Fixed::from_int(100);
        result.fleet_cap = Some(Arc::new(CapacityList {
            name: "replace_cap".into(), max: 1,
            members: if source_in_cap { vec![("replace_base".into(), 1), ("replace_result".into(), 1)] }
                else { vec![("replace_result".into(), 1)] },
            ..Default::default()
        }));
        let raw = sta_odf::resolve("replace_test", &mut |_| Some(format!(
            "classLabel = replaceweapon\nreplacement0Class0 = replace_result\n{odf}"
        ))).unwrap();
        let mut weapon = WeaponDef::new("replace_test", "replaceweapon", WeaponKind::Beam);
        weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        let tree_name = if tree_text.trim_start().starts_with('<') { "replace.xml" } else { "replace.tt" };
        let (tree, warnings) = TechTree::parse(tree_name, tree_text);
        assert!(warnings.is_empty());
        let mut builder = ContentDb::builder();
        if let Some(profile) = profile {
            builder = builder.profile(profile).features(profile.features());
        }
        let db = Arc::new(builder.unit(base).unit(result).weapon(weapon).tech_tree(tree).build().unwrap());
        let old = db.key("replace_base").unwrap();
        let new = db.key("replace_result").unwrap();
        let sim = Sim::from_setup(&GameSetup {
            seed: 7, content: db.clone(), map: Arc::new(MapDef::empty()),
            players: vec![
                PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human },
                PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "test".into(), control: Control::Ai("test".into()) },
            ],
            options: GameOptions::default(),
        });
        (sim, db, old, new)
    }

    /// A negative `CrewCost` gives crew back through the team crew add in every Fleet Operations
    /// hook, so it stops at the team's crew capacity (read from the hooks, static); Native keeps
    /// its unclamped refund.
    #[test]
    fn a_negative_crew_cost_refund_keeps_to_the_crew_capacity_under_the_hooks() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Native};
        for (profile, want) in [(Fo3, 100), (FleetOps4, 100), (Fo4, 100), (Native, 120)] {
            let (_, db, old, new) = fixture_in(Some(profile), "replacementKeepOwner = 1
CrewCost = -30
");
            let crew = sta_content::CrewRules { starting_capacity: Some(100), max_crew: None, clamps_stock: false, races: Vec::new() };
            let db = Arc::new((*db).clone().with_rules(db.rules().clone().with_crew(crew)));
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 7, content: db, map: Arc::new(MapDef::empty()),
                players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
                options: GameOptions::default(),
            });
            sim.economy.set_personnel(OWNER, Some(Fixed::from_int(90)), None);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
            sim.step(&[use_weapon(source, Target::None)]);
            assert!(sim.units.iter().any(|u| u.def == new), "{profile:?}");
            assert_eq!(sim.economy.crew_of(OWNER), Some(Fixed::from_int(want)), "{profile:?}");
        }
    }

    /// A replacement costs its team the authored resources times the team's cost factor, not truncated, and the 3.x
    /// hook's required amounts take it too (read from the hooks, static).
    #[test]
    fn a_replacement_costs_its_team_the_cost_factor() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, odf, have, left) in [
            (Fo3, "DilithiumCost = 25\n", 13, Some(0.5)),
            (FleetOps4, "DilithiumCost = 25\n", 13, Some(0.5)),
            (Fo4, "DilithiumCost = 25\n", 13, Some(0.5)),
            // Half a unit of dilithium may miss in the 4.x hooks ([`crate::production::rules::PriceTest::of_weapon`]).
            (Fo4, "DilithiumCost = 25\n", 12, Some(0.0)),
            (Fo4, "DilithiumCost = 25\n", 11, None),
            (Fo3, "requiredDilithium = 25\n", 13, Some(13.0)),
            (Fo3, "requiredDilithium = 25\n", 12, None),
        ] {
            let (mut sim, _, old, new) = fixture_in(Some(profile), &format!("replacementKeepOwner = 1\n{odf}"));
            sim.economy.set_ai_cost(vec![(OWNER, 0.5f32.to_bits())]);
            sim.economy.set_stock(OWNER, [Fixed::from_int(have), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
            sim.step(&[use_weapon(source, Target::None)]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), left.is_some(), "{profile:?} {odf} {have}");
            assert_eq!(sim.economy.stock_of(OWNER)[0], left.map_or(Fixed::from_int(have), Fixed::from_f64), "{profile:?} {odf} {have}");
        }
    }

    #[test]
    fn required_crew_is_a_crew_check_in_the_three_x_hook_only() {
        use sta_content::Profile::{FleetOps4, Fo3};
        for (profile, crew, fires) in [(Fo3, 4, false), (Fo3, 5, true), (FleetOps4, 4, true)] {
            let (mut sim, _, old, new) = fixture_in(Some(profile), "replacementKeepOwner = 1\nrequiredCrew = 5\n");
            sim.economy.set_personnel(OWNER, Some(Fixed::from_int(crew)), None);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
            sim.step(&[use_weapon(source, Target::None)]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{profile:?} with {crew} crew");
            assert_eq!(sim.economy.crew_of(OWNER), Some(Fixed::from_int(crew)), "{profile:?}: no crew is spent");
        }
    }

    #[test]
    fn replacement_projects_retired_source_but_counts_kept_parent_against_cap() {
        let (mut sim, db, old, new) = capped_fixture("", true);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(!sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap().digest(), sim.digest());

        let (mut sim, _, old, new) = capped_fixture("replacementKeepOwner = 1\n", true);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(sim.units.contains(source));
        assert!(!sim.units.iter().any(|u| u.def == new));
    }

    #[test]
    fn replacement_ignore_fleet_cap_only_bypasses_capacity() {
        let (mut sim, db, old, new) = capped_fixture("replacementKeepOwner = 1\nreplacementIgnoreFleetCap = 1\n", true);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap().digest(), sim.digest());

        let (mut sim, _, old, new) = capped_fixture("replacementKeepOwner = 1\nignoreTechTree = 1\n", true);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(sim.units.contains(source));
        assert!(!sim.units.iter().any(|u| u.def == new));

        let (mut sim, _, old, new) = capped_fixture_with_tree(
            "replacementIgnoreFleetCap = 1\n", false,
            "replace_base 0\nreplace_result 1 missing_prerequisite\n",
        );
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(sim.units.contains(source));
        assert!(!sim.units.iter().any(|u| u.def == new), "the cap flag does not bypass tech");
    }

    /// Whether one replacement fires when the result's capacity list is already full.
    fn fires_over_full_cap(profile: sta_content::Profile, odf: &str) -> bool {
        let (mut sim, _, old, new) = capped_fixture_in(Some(profile), odf, true, "replace_base 0\nreplace_result 0\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        sim.units.iter().any(|u| u.def == new)
    }

    #[test]
    fn each_hook_reads_only_its_own_admission_bypass_key() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        let keep = "replacementKeepOwner = 1\n";
        for (profile, key, fires) in [
            (Fo3, "replacementIgnoreFleetCap = 1\n", true),
            (Fo3, "ignoreTechTree = 1\n", false),
            (FleetOps4, "replacementIgnoreFleetCap = 1\n", false),
            (Fo4, "replacementIgnoreFleetCap = 1\n", false),
            // The 4.x tech test includes the capacity requirements, so its bypass skips both.
            (FleetOps4, "ignoreTechTree = 1\n", true),
            (Fo4, "ignoreTechTree = 1\n", true),
            (Fo3, "warpIn = 1\n", true),
            (FleetOps4, "warpIn = 1\n", true),
            (Fo3, "", false),
            (FleetOps4, "", false),
        ] {
            assert_eq!(fires_over_full_cap(profile, &format!("{keep}{key}")), fires, "{profile:?} {key:?}");
        }
    }

    /// The 3.x hook has no tech test at all, so a class whose prerequisite is missing is admitted with or
    /// without `ignoreTechTree` (before: Fo3 applied the tree's test); the 4.x hooks need the key.
    #[test]
    fn three_x_hook_has_no_tech_test() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, key, fires) in [
            (Fo3, "ignoreTechTree = 1\n", true), (Fo3, "", true),
            (FleetOps4, "ignoreTechTree = 1\n", true), (FleetOps4, "", false), (Fo4, "", false),
        ] {
            let (mut sim, _, old, new) = capped_fixture_in(
                Some(profile), key, false, "replace_base 0\nreplace_result 1 missing_prerequisite\n",
            );
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[use_weapon(source, Target::None)]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{profile:?} {key:?}");
        }
    }

    /// A class the tech tree names nowhere is admitted in mode 0 by the 4.x and Roots hooks, over a full fleet cap too,
    /// whoever owns the source; one the tree lists or only mentions keeps its test, and so does mode 2.
    #[test]
    fn a_class_the_tree_does_not_name_replaces_in_mode_zero() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Native};
        let named = "replacementMode = 2\nreplacement0Condition = replace_base\n";
        let mentioned = "<techtree><object ODF=\"replace_base.odf\"/><object ODF=\"other.odf\"><requirement>\
            <obj>replace_result.odf</obj></requirement></object></techtree>";
        for (profile, odf, tree, cap_full, fires) in [
            (FleetOps4, "", "replace_base 0\n", false, true),
            (Fo4, "", "replace_base 0\n", false, true),
            (FleetOps4, "", "<techtree><object ODF=\"replace_base.odf\"/></techtree>", false, true),
            (Fo4, "", "<techtree><object ODF=\"replace_base.odf\"/></techtree>", false, true),
            (Fo4, "replacementKeepOwner = 1\n", "replace_base 0\n", true, true),
            // Listed: withheld, or its prerequisite is missing.
            (Fo4, "", "replace_base 0\nreplace_result -1\n", false, false),
            (Fo4, "", "replace_base 0\nreplace_result 1 missing_prerequisite\n", false, false),
            // Only mentioned.
            (FleetOps4, "", mentioned, false, false),
            (Fo4, "", mentioned, false, false),
            // Mode 2 asks whether the class is available.
            (Fo4, named, "replace_base 0\n", false, false),
            (Fo4, named, "replace_base 0\nreplace_result 0\n", false, true),
            // The 3.x hook has no tech test; STA64's own profile keeps its rule.
            (Fo3, "", "replace_base 0\n", false, true),
            (Native, "", "replace_base 0\n", false, false),
        ] {
            for owner in [OWNER, PlayerId(2)] {
                let (mut sim, _, old, new) = capped_fixture_in(Some(profile), odf, cap_full, tree);
                let source = sim.spawn_def(old, owner, Vec3::ZERO, HEADING).unwrap();
                sim.step(&[Command { player: owner, ..use_weapon(source, Target::None) }]);
                assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{profile:?} {odf:?} {tree:?} {owner:?}");
            }
        }
    }

    /// Mode 1 reverses the tech test in the 4.x hooks only; the 3.x hook has none to reverse.
    #[test]
    fn only_the_four_x_hooks_reverse_mode_one() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Native};
        for (profile, reversed) in [(Fo3, false), (FleetOps4, true), (Fo4, true), (Native, true)] {
            assert_eq!(reverses_tech(profile, 1), reversed, "{profile:?}");
            assert!(!reverses_tech(profile, 0), "{profile:?}");
        }
    }

    /// The 4.0 hook admits a computer player's replacement without the tech test while the plan the
    /// seat holds now skips it, as its computer player reports; Roots' hook does not ask the plan.
    /// Only a computer seat's report counts, and a later report replaces an earlier one (before:
    /// both hooks took the seat race's Instant Action plan for the whole match).
    #[test]
    fn the_computer_players_current_plan_decides_the_four_zero_admission_test() {
        use sta_content::Profile::{FleetOps4, Fo4};
        const AI: PlayerId = PlayerId(2);
        let plan = |player, skips| Command { player, seq: 1, kind: CommandKind::PlanSkipsTech(skips) };
        // The reports given before the activation, in order; who owns the source; whether it fires.
        for (profile, reports, owner, fires) in [
            (FleetOps4, vec![plan(AI, true)], AI, true),
            (FleetOps4, vec![], AI, false),
            (FleetOps4, vec![plan(AI, false)], AI, false),
            // A plan loaded later: skipping, then checking again, and the reverse.
            (FleetOps4, vec![plan(AI, true), plan(AI, false)], AI, false),
            (FleetOps4, vec![plan(AI, false), plan(AI, true)], AI, true),
            // A human seat has no computer player: its report is refused.
            (FleetOps4, vec![plan(OWNER, true)], OWNER, false),
            (Fo4, vec![plan(AI, true)], AI, false),
        ] {
            let (_, db, old, new) = capped_fixture_in(
                Some(profile), "replacementKeepOwner = 1\n", false, "replace_base 0\nreplace_result 1 missing_prerequisite\n",
            );
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 7, content: db, map: Arc::new(MapDef::empty()),
                players: vec![
                    PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human },
                    PlayerSetup { id: AI, team: TeamId(2), race: "test".into(), control: Control::Ai("test".into()) },
                ],
                options: GameOptions::default(),
            });
            let source = sim.spawn_def(old, owner, Vec3::ZERO, HEADING).unwrap();
            for report in &reports {
                sim.step(std::slice::from_ref(report));
            }
            sim.step(&[Command { player: owner, seq: 0,
                kind: CommandKind::Order(Order::Special { units: vec![source], slot: 0, target: Target::None }) }]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{profile:?} {reports:?} owner {owner:?}");
        }
    }

    /// A scripted mission's own computer seats are idle seats (no human drives them): their
    /// computer player's report counts as an AI seat's does. The base plan leaving the key out
    /// skips the test from the first report; a loaded plan setting it to 1 stops that; a human
    /// seat's report is refused. The idle seat's state survives a save and load.
    #[test]
    fn a_mission_computer_seats_plan_report_counts() {
        const MISSION_AI: PlayerId = PlayerId(2);
        let plan = |player, skips| Command { player, seq: 1, kind: CommandKind::PlanSkipsTech(skips) };
        for (reports, owner, fires) in [
            (vec![plan(MISSION_AI, true)], MISSION_AI, true),
            (vec![plan(MISSION_AI, true), plan(MISSION_AI, false)], MISSION_AI, false),
            (vec![plan(OWNER, true)], OWNER, false),
        ] {
            let (_, db, old, new) = capped_fixture_in(
                Some(sta_content::Profile::FleetOps4), "replacementKeepOwner = 1\n", false, "replace_base 0\nreplace_result 1 missing_prerequisite\n",
            );
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 7, content: db, map: Arc::new(MapDef::empty()),
                players: vec![
                    PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human },
                    PlayerSetup { id: MISSION_AI, team: TeamId(2), race: "test".into(), control: Control::Idle },
                ],
                options: GameOptions::default(),
            });
            let source = sim.spawn_def(old, owner, Vec3::ZERO, HEADING).unwrap();
            for report in &reports {
                sim.step(std::slice::from_ref(report));
            }
            let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("an idle seat's plan state loads");
            assert_eq!(back.digest(), sim.digest());
            sim.step(&[Command { player: owner, seq: 0,
                kind: CommandKind::Order(Order::Special { units: vec![source], slot: 0, target: Target::None }) }]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{reports:?} owner {owner:?}");
        }
    }

    /// The seats whose plan skips the test survive a save and load and are in the digest.
    #[test]
    fn the_plans_tech_skip_is_saved_and_hashed() {
        const AI: PlayerId = PlayerId(2);
        let (_, db, _, _) = capped_fixture_in(Some(sta_content::Profile::FleetOps4), "replacementKeepOwner = 1\n", false, "replace_base 0\n");
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 7, content: db, map: Arc::new(MapDef::empty()),
            players: vec![
                PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human },
                PlayerSetup { id: AI, team: TeamId(2), race: "test".into(), control: Control::Ai("test".into()) },
            ],
            options: GameOptions::default(),
        });
        let before = sim.digest();
        sim.step(&[]);
        let mut plain = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        sim.step(&[Command { player: AI, seq: 1, kind: CommandKind::PlanSkipsTech(true) }]);
        plain.step(&[]);
        assert_ne!(sim.digest(), plain.digest(), "the report is in the digest");
        assert_ne!(before, sim.digest());
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
        assert_eq!(back.plan_skips_tech, [AI]);
        assert_eq!((back.digest(), back.snapshot()), (sim.digest(), sim.snapshot()));
    }

    /// `required*` gate a 3.x replacement on each pool holding the amount, spending none; the 4.x hooks show
    /// them in the tooltip only (before: not read).
    #[test]
    fn required_resources_gate_only_the_three_x_hook_and_spend_nothing() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, metal, fires) in [(Fo3, 40, false), (Fo3, 50, true), (FleetOps4, 40, true), (Fo4, 40, true)] {
            let (mut sim, _, old, new) = fixture_in(Some(profile), "replacementKeepOwner = 1\nrequiredMetal = 50\n");
            let stock = [Fixed::from_int(100), Fixed::from_int(100), Fixed::from_int(metal), Fixed::from_int(100)];
            sim.economy.set_stock(OWNER, stock);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
            sim.step(&[use_weapon(source, Target::None)]);
            assert_eq!(sim.units.iter().any(|u| u.def == new), fires, "{profile:?} with {metal} metal");
            assert_eq!(sim.economy.stock_of(OWNER), stock.to_vec(), "{profile:?}: nothing is spent");
        }
    }

    /// #2319: a manual activation the team cannot pay reports its first lack under the Fleet Operations 4 and Roots
    /// hooks (dilithium, then officers, crew, latinum, metal, biomatter); the 3.x hook is not read and reports none.
    #[test]
    fn a_refused_activation_reports_its_first_lack_under_the_four_x_hooks() {
        use crate::production::afford::Shortfall as S;
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        let refusal_at = |profile, odf: &str, stock: [i32; 4], officers: Option<i32>, energy: Option<i32>| {
            let (mut sim, _, old, _) = fixture_in(Some(profile), &format!("replacementKeepOwner = 1\n{odf}"));
            sim.economy.set_stock(OWNER, stock.map(Fixed::from_int));
            sim.economy.set_personnel(OWNER, Some(Fixed::from_int(10)), officers.map(Fixed::from_int));
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
            if let Some(energy) = energy {
                let db = sim.content.clone().unwrap();
                sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(energy));
            }
            sim.step(&[use_weapon(source, Target::None)]).events.into_iter().filter_map(|e| match e {
                SimEvent::StartRefused { by, shortage } => Some((by == source, shortage)),
                _ => None,
            }).collect::<Vec<_>>()
        };
        let refusal = |profile, odf: &str, stock, officers| refusal_at(profile, odf, stock, officers, None);
        let full = [100, 100, 100, 100];
        for profile in [FleetOps4, Fo4] {
            // The hooks test the special energy first and refuse a short one silently.
            assert!(refusal_at(profile, "requiredOfficers = 5\n", full, Some(2), Some(5)).is_empty(), "energy short");
            assert!(refusal_at(profile, "MetalCost = 200\n", full, None, Some(5)).is_empty(), "energy short");
            // A negative officer requirement is no shortage.
            assert!(refusal(profile, "requiredOfficers = -5\n", full, Some(20)).is_empty(), "negative requirement");
            assert_eq!(refusal(profile, "requiredOfficers = 5\n", full, Some(2)), vec![(true, S::Officers)], "{profile:?}");
            assert_eq!(refusal(profile, "requiredOfficers = 5\nDilithiumCost = 200\n", full, Some(2)), vec![(true, S::Resource(0))]);
            assert_eq!(refusal(profile, "MetalCost = 200\nCrewCost = 20\n", full, None), vec![(true, S::Crew)]);
            assert_eq!(refusal(profile, "LatinumCost = 200\nBiomatterCost = 200\n", full, None), vec![(true, S::Resource(1))]);
            assert_eq!(refusal(profile, "BiomatterCost = 200\n", full, None), vec![(true, S::Resource(3))]);
            assert!(refusal(profile, "MetalCost = 50\n", full, None).is_empty(), "paid: no report");
        }
        assert!(refusal(Fo3, "requiredOfficers = 5\n", full, Some(2)).is_empty(), "the 3.x hook is not read");
    }

    #[test]
    fn replacement_cap_counts_only_own_results_and_flag_changes_content_digest() {
        let (mut sim, _, old, new) = capped_fixture("", false);
        sim.spawn_def(new, PlayerId(2), Vec3::ZERO, HEADING).unwrap();
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert_eq!(sim.units.iter().filter(|u| u.def == new && u.owner == OWNER).count(), 1);

        let (mut full, _, old, new) = capped_fixture("", false);
        full.spawn_def(new, OWNER, Vec3::ZERO, HEADING).unwrap();
        let source = full.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        full.step(&[use_weapon(source, Target::None)]);
        assert!(full.units.contains(source));
        assert_eq!(full.units.iter().filter(|u| u.def == new && u.owner == OWNER).count(), 1);

        let (_, ordinary, _, _) = capped_fixture("", false);
        let (_, explicit_false, _, _) = capped_fixture("replacementIgnoreFleetCap = 0\n", false);
        let (_, bypass, _, _) = capped_fixture("replacementIgnoreFleetCap = 1\n", false);
        assert_eq!(ordinary.hash(), explicit_false.hash());
        assert_ne!(ordinary.hash(), bypass.hash());
    }

    #[test]
    fn multi_result_replacement_rechecks_capacity_after_each_spawn() {
        let (mut sim, _, old, new) = capped_fixture("replacement1Class0 = replace_result\n", false);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
    }

    #[test]
    fn multi_result_replacement_keeps_xml_group_tech_and_cap_together() {
        let xml = r#"<techtree>
            <capacitylist name="replace_cap" maxCapValue="1"><obj>replace_result</obj></capacitylist>
            <capacitylist name="spare_cap" maxCapValue="1"><obj>other</obj></capacitylist>
            <object ODF="replace_base"/>
            <object ODF="replace_result">
                <requirement logicGroups="1"><obj>replace_base</obj><capList>replace_cap</capList></requirement>
                <requirement logicGroups="2"><obj>missing</obj><capList>spare_cap</capList></requirement>
            </object>
        </techtree>"#;
        let (mut sim, _, old, new) = capped_fixture_with_tree("replacement1Class0 = replace_result\n", false, xml);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(!sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
    }

    #[test]
    fn return_to_original_keeps_its_tech_bypass() {
        let (mut sim, _, old, _) = capped_fixture_with_tree(
            "replacementMode = 4\n", false, "replace_base -1\nreplace_result 0\n",
        );
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(!sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == old).count(), 1);
    }

    /// Modes 3 and 4 under the hooks: the class the source's label names, or its class's
    /// `nextrankClass`, at the slot origin, admitted with the cap full; nothing when the name
    /// resolves to no class. Native keeps its lineage rule.
    #[test]
    fn modes_three_and_four_build_the_label_or_next_rank_class_without_admission() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Native};
        let odf = "replacement0Class0Position = \"50,0,0\"\n";
        for profile in [Fo3, FleetOps4, Fo4] {
            // (mode, map label, class `label`, nextrankClass)
            for (mode, label, class_label, next) in [
                (3, Some("replace_result"), None, None), (3, None, Some("replace_result"), None), (4, None, None, Some("replace_result")),
            ] {
                let (mut sim, _, old, new) = capped_fixture_with(Some(profile), &format!("replacementMode = {mode}\n{odf}"), false,
                    "replace_base 0\nreplace_result 0\n", |base| {
                        base.next_rank_class = next.map(str::to_owned);
                        base.stats.label = class_label.map(str::to_owned);
                    });
                sim.spawn_def(new, OWNER, Vec3::ZERO, HEADING).unwrap();
                let source = sim.spawn_def(old, OWNER, Vec3 { x: Fixed::from_int(500), ..Vec3::ZERO }, HEADING).unwrap();
                if let Some(label) = label { sim.labels.insert(source, label.into()); }
                sim.step(&[use_weapon(source, Target::None)]);
                assert!(!sim.units.contains(source), "{profile:?} mode {mode}");
                let built: Vec<_> = sim.units.iter().filter(|u| u.def == new && u.pos.x != Fixed::ZERO).map(|u| u.pos).collect();
                assert_eq!(built, vec![Vec3 { x: Fixed::from_int(500), ..Vec3::ZERO }], "{profile:?} mode {mode}: one result, no offset");
            }
            for (mode, label) in [(3, Some("no_such_class")), (3, None), (4, None)] {
                let (mut sim, _, old, _) = capped_fixture_with(Some(profile), &format!("replacementMode = {mode}\n"), true,
                    "replace_base 0\nreplace_result 0\n", |_| {});
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                if let Some(label) = label { sim.labels.insert(source, label.into()); }
                sim.step(&[use_weapon(source, Target::None)]);
                assert!(sim.units.contains(source), "{profile:?} mode {mode} {label:?}: nothing to build");
            }
        }
        // Native: mode 4 still returns to the class the lineage began as (here the source's own).
        let (mut sim, _, old, _) = capped_fixture_with(Some(Native), "replacementMode = 4\n", false,
            "replace_base -1\nreplace_result 0\n", |base| base.next_rank_class = Some("replace_result".into()));
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(!sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == old).count(), 1);
    }

    /// An effect object has no hull and is no wreck: its instant replacement weapon acts. A craft at zero hull does nothing.
    #[test]
    fn an_effect_object_without_hull_replaces_itself() {
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            for class in [sta_content::lifecycle::U_BALL_CLASS, "craft"] {
                let odf = "replacementInstantPlayer = 1\nreplacementInstantDelay = 0.1\nreplacementInstantCycle = 10\n";
                let (mut sim, _, old, new) = fixture_class_with(Some(profile), class, odf, |def| {
                    if def.odf == "replace_base" {
                        (def.hull, def.life) = (Fixed::ZERO, Some(60));
                    }
                });
                sim.spawn_def(old, OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
                for _ in 0..10 {
                    sim.step(&[]);
                }
                let result: Vec<_> = sim.units.iter().filter(|unit| unit.def == new).collect();
                assert_eq!(result.len(), usize::from(class != "craft"), "{profile:?} {class}");
                assert!(result.iter().all(|unit| unit.owner == OWNER && unit.hull[0] == unit.hull[1]), "{profile:?} {class}: whole and the owner's");
            }
        }
    }

    /// An instant replacement weapon runs on an object however it was made: from a yard, by a construction rig (from
    /// the end of its weld) and as a research pod, whose result can be what the next upgrade requires.
    #[test]
    fn a_built_objects_instant_replacement_fires() {
        use crate::command::Edit;
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            for (maker_class, class, at) in [("shipyard", "craft", None), ("shipyard", "pod", None),
                ("constructionrig", "station", Some(Vec3 { x: Fixed::from_int(300), ..Vec3::ZERO }))]
            {
                let (mut sim, db, old, new) = fixture_built(Some(profile), class, "replacementInstantPlayer = 1\nreplacementInstantDelay = 0.1\n",
                    |def| def.build.ticks = 30,
                    |builder| {
                        let mut maker = UnitDef::new("maker", maker_class);
                        maker.hull = Fixed::from_int(100);
                        if at.is_some() {
                            maker.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
                        }
                        maker.build.list = vec![DefRef::new("replace_base")];
                        builder.unit(maker)
                    });
                let maker = sim.spawn_def(db.key("maker").unwrap(), OWNER, Vec3::ZERO, HEADING).unwrap();
                sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(OWNER, 0, Fixed::from_int(100))) }]);
                sim.step(&[Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: maker, what: old, at }) }]);
                let (mut built, mut replaced) = (None, None);
                for tick in 0..2_000 {
                    for event in &sim.step(&[]).events {
                        match *event {
                            SimEvent::Built { builder, .. } if builder == maker => built = Some(tick),
                            SimEvent::Replaced { new: id, .. } => {
                                assert_eq!(sim.units.get(id).map(|u| u.def), Some(new));
                                replaced = Some(tick);
                            }
                            _ => {}
                        }
                    }
                    if replaced.is_some() { break }
                }
                let built = built.unwrap_or_else(|| panic!("{profile:?} {class}: never built"));
                let replaced = replaced.unwrap_or_else(|| panic!("{profile:?} {class}: built, but its weapon never fired"));
                assert!((1..=10).contains(&(replaced - built)), "{profile:?} {class}: {} ticks after it was built", replaced - built);
            }
        }
    }

    /// Without `replacementKeepOwner` the 3.x hook retries a failed instant replacement every tick;
    /// the 4.x and Roots hooks wait for the next cycle (none here).
    #[test]
    fn a_failed_instant_replacement_retries_each_tick_only_in_the_three_x_hook() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, retries) in [(Fo3, true), (FleetOps4, false), (Fo4, false)] {
            let (mut sim, _, old, new) = capped_fixture_in(Some(profile), "replacementInstantPlayer = 1\n", false,
                "replace_base 0\nreplace_result 0\n");
            let blocker = sim.spawn_def(new, OWNER, Vec3::ZERO, HEADING).unwrap();
            let source = sim.spawn_def(old, OWNER, Vec3 { x: Fixed::from_int(500), ..Vec3::ZERO }, HEADING).unwrap();
            for _ in 0..3 { sim.step(&[]); }
            assert!(sim.units.contains(source), "{profile:?}: the cap is full");
            sim.retire(blocker);
            for _ in 0..3 { sim.step(&[]); }
            assert_eq!(!sim.units.contains(source), retries, "{profile:?}");
        }
    }

    const AI: PlayerId = PlayerId(2);
    const HOOKS: [sta_content::Profile; 3] = [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

    /// The hooks test the instant triggers every tick against the current owner: a player's unit
    /// with a computer-only instant weapon fires once a computer player owns it.
    #[test]
    fn an_instant_trigger_follows_the_current_owner() {
        for profile in HOOKS {
            let (mut sim, _, old, new) = capped_fixture_in(Some(profile), "replacementInstantAI = 1\n", false, "replace_base 0\nreplace_result 0\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            for _ in 0..5 { sim.step(&[]); }
            assert!(sim.units.contains(source), "{profile:?}: a player's unit");
            sim.units.get_mut(source).unwrap().owner = AI;
            for _ in 0..3 { sim.step(&[]); }
            assert!(!sim.units.contains(source) && sim.units.iter().any(|u| u.def == new && u.owner == AI), "{profile:?}: fired for the computer");
        }
    }

    /// `replacementInstantDelay` runs only on ticks where the trigger holds.
    #[test]
    fn the_instant_delay_runs_only_while_the_trigger_holds() {
        use crate::start_effects::Act;
        for profile in HOOKS {
            let (mut sim, db, old, _) = capped_fixture_in(Some(profile), "replacementInstantAI = 1\nreplacementInstantDelay = 1\n", false, "replace_base 0\nreplace_result 0\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let [(due, Act::Replace(0))] = sim.start_effects.rows_of(source)[..] else { panic!("{profile:?}: one first row") };
            for _ in 0..4 { sim.step(&[]); }
            assert_eq!(sim.start_effects.rows_of(source), vec![(due + 4, Act::Replace(0))], "{profile:?}: put off by each idle tick");
            sim.units.get_mut(source).unwrap().owner = AI;
            sim.step(&[]);
            assert_eq!(sim.start_effects.rows_of(source), vec![(due + 4, Act::Replace(0))], "{profile:?}: running");
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
            assert_eq!(restored.digest(), sim.digest());
        }
    }

    /// The player and computer triggers stay off while the owner is a crewless derelict craft.
    #[test]
    fn a_crewless_derelict_craft_keeps_its_instant_weapon_off() {
        for profile in HOOKS {
            let (mut sim, _, old, _) = capped_fixture_in(Some(profile), "replacementInstantPlayer = 1\n", false, "replace_base 0\nreplace_result 0\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.subsystems.edit(source, |row| row.derelict = true);
            for _ in 0..5 { sim.step(&[]); }
            assert!(sim.units.contains(source), "{profile:?}");
            sim.subsystems.edit(source, |row| row.derelict = false);
            for _ in 0..3 { sim.step(&[]); }
            assert!(!sim.units.contains(source), "{profile:?}: fires once crewed");
        }
    }

    /// Roots tests and spends the weapon's special energy on instant activations too; the other
    /// hooks fire without it.
    #[test]
    fn roots_instant_activations_wait_for_and_spend_special_energy() {
        use sta_content::Profile::{FleetOps4, Fo4};
        for (profile, waits) in [(FleetOps4, false), (Fo4, true)] {
            let (mut sim, db, old, new) = fixture_in(Some(profile), "replacementInstantPlayer = 1\nreplacementKeepOwner = 1\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
            for _ in 0..3 { sim.step(&[]); }
            assert_eq!(!sim.units.iter().any(|u| u.def == new), waits, "{profile:?}");
            if waits {
                sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(50));
                for _ in 0..3 { sim.step(&[]); }
                assert!(sim.units.iter().any(|u| u.def == new), "{profile:?}: fires with the energy");
                assert_eq!(sim.specials.energy_of(source), Some(Fixed::from_int(30)), "{profile:?}: the cost is spent");
            } else {
                assert_eq!(sim.specials.energy_of(source), Some(Fixed::from_int(10)), "{profile:?}: nothing spent");
            }
        }
    }

    /// The Fleet Operations hooks' open-spot search first moves its point inside the map edge by
    /// `MAP_EDGE_BUFFER` plus the search's extra margin, in whole units toward zero; the height is
    /// kept and a point already inside is not moved. A header without the entry leaves the
    /// engine's own margin. Native has no such rule. Before: no profile
    /// moved the point.
    #[test]
    fn the_open_spot_search_starts_inside_the_map_edge() {
        let half = 8192; // `MapDef::empty`
        let at = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(7), z: Fixed::from_int(z) };
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4, sta_content::Profile::Native] {
            for (buffer, margin) in [(None, 120), (Some(0.0), 20), (Some(55.5), 75)] {
                // Small enough to stand at the moved point.
                let (sim, db, _, new) = fixture_class_with(Some(profile), "craft", "", |def| def.launch = Some(clearance(10)));
                let mut rules = db.rules().clone();
                rules.cfg.map_edge_buffer = buffer.map(Fixed::from_f64);
                let db = (*db).clone().with_rules(rules);
                let fo = profile.has_fo_hook();
                let edge = half - margin;
                for (origin, moved) in [
                    (at(half + 400, 300), at(edge, 300)),
                    (at(-half - 500, -half - 1), at(-edge, -edge)),
                    (at(300, -half + 10), at(300, -edge)),
                    (at(300, 400), at(300, 400)),
                ] {
                    let found = sim.open_spot(&db, new, EntityId::NONE, origin);
                    assert_eq!(found, if fo { moved } else { origin }, "{profile:?} {buffer:?} {origin:?}");
                }
            }
        }
    }

    /// `replacementDontRemoveFootprint`: the ground an `is_starbase` source with `destroyFootprint` would keep blocked is
    /// free again once its successor stands. Without the key, and for another class, it stays blocked.
    #[test]
    fn a_replaced_starbase_leaves_no_footprint_behind_with_the_key() {
        for profile in HOOKS {
            for (key, starbase, left) in [("", true, 1), ("replacementDontRemoveFootprint = 1\n", true, 0), ("replacementDontRemoveFootprint = 1\n", false, 1)] {
                let (mut sim, _, old, _) = fixture_class_with(Some(profile), "starbase", key, |def| {
                    def.fleet_policy.keep_footprint = def.odf == "replace_base";
                    def.is_starbase = starbase && def.odf == "replace_base";
                });
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                sim.step(&[use_weapon(source, Target::None)]);
                assert!(sim.unit(source).is_none(), "{profile:?}: replaced");
                assert_eq!(sim.view().retained_footprints.len(), left, "{profile:?} {key:?} starbase {starbase}");
            }
        }
    }

    /// A launch point that only gives the class its footprint: three quarters of `clear` to each side.
    fn clearance(clear: i32) -> sta_content::LaunchPoint {
        sta_content::LaunchPoint { offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO, dir: (Fixed::ZERO, Fixed::ONE), clear: Fixed::from_int(clear), node: None }
    }

    fn spot(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    /// Ships that take one spot after the other fill square rings from the inside out, row by row. Before: nine points
    /// a ring, twice the ship's radius apart.
    #[test]
    fn the_open_spot_search_fills_square_rings_row_by_row() {
        let steps = [
            (0, 0),
            (-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1),
            (-2, -2), (-1, -2), (0, -2), (1, -2), (2, -2), (-2, -1), (2, -1), (-2, 0), (2, 0), (-2, 1), (2, 1),
            (-2, 2), (-1, 2), (0, 2), (1, 2), (2, 2),
            (-3, -3),
        ];
        for profile in HOOKS {
            let (mut sim, db, _, new) = fixture_in(Some(profile), "");
            for (i, j) in steps {
                let found = sim.open_spot(&db, new, EntityId::NONE, spot(300, 400));
                assert_eq!(found, spot(300 + 75 * i, 400 + 75 * j), "{profile:?}");
                sim.spawn_def(new, OWNER, found, HEADING).unwrap();
            }
        }
    }

    /// The hooks try 2048 points, stock Armada II 225; with none free the answer is the start point. Before: every game
    /// gave up after 17 rings of nine points.
    #[test]
    fn the_open_spot_search_gives_up_after_the_games_number_of_points() {
        // The source covers rings 0 to 22 of a result's spots, and no more.
        let wide = |def: &mut UnitDef| if def.odf == "replace_base" { def.launch = Some(clearance(2250)) };
        let (mut stock, db, old, new) = fixture_class_with(Some(sta_content::Profile::Sta2Classic), "craft", "", wide);
        stock.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        assert_eq!(stock.open_spot(&db, new, EntityId::NONE, Vec3::ZERO), Vec3::ZERO, "stock ends with ring 7");
        for profile in HOOKS {
            let (mut sim, db, old, new) = fixture_class_with(Some(profile), "craft", "", wide);
            sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            // 2025 points in rings 0 to 22, then 23 of ring 23's first row.
            for i in -23..0 {
                let found = sim.open_spot(&db, new, EntityId::NONE, Vec3::ZERO);
                assert_eq!(found, spot(75 * i, -75 * 23), "{profile:?}");
                sim.spawn_def(new, OWNER, found, HEADING).unwrap();
            }
            assert_eq!(sim.open_spot(&db, new, EntityId::NONE, Vec3::ZERO), Vec3::ZERO, "{profile:?}: no more tries");
        }
    }

    /// The whole ship must stand inside the edge margin, not only its centre, and a craft with a model takes the room of
    /// its model box.
    #[test]
    fn the_open_spot_search_tests_the_whole_ship() {
        for profile in HOOKS {
            let (sim, db, _, new) = fixture_in(Some(profile), "");
            // The engine's own `MAP_EDGE_BUFFER` counts without an entry (read from the executable, static).
            let edge = 8192 - 120;
            let found = sim.open_spot(&db, new, EntityId::NONE, spot(9000, 300));
            assert_eq!(found, spot(edge - 75, 225), "{profile:?}: too wide for the moved point itself");

            let boxed = |def: &mut UnitDef| if def.odf == "replace_result" {
                def.repair_bounds = Some(sta_content::repair_geometry::RepairBounds { min: spot(-100, -100), max: spot(100, 100) });
            };
            let (mut sim, db, old, new) = fixture_class_with(Some(profile), "craft", "", boxed);
            sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            assert_eq!(sim.open_spot(&db, new, EntityId::NONE, Vec3::ZERO), spot(-150, -150), "{profile:?}: the first ring is too near");
        }
    }

    /// `replacementFindOpenSpot`: the hooks' search leaves nothing out, so the ship being replaced blocks its own spot.
    /// Native places the result on it. Before: every game did.
    #[test]
    fn a_replaced_ship_blocks_its_own_spot_under_the_hooks() {
        let expected = HOOKS.map(|profile| (profile, spot(-75, -75)));
        for (profile, place) in expected.into_iter().chain([(sta_content::Profile::Native, Vec3::ZERO)]) {
            let (mut sim, _, old, new) = fixture_in(Some(profile), "replacementFindOpenSpot = 1\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[use_weapon(source, Target::Entity(source))]);
            let result = sim.units.iter().find(|u| u.def == new).unwrap_or_else(|| panic!("{profile:?}: a result"));
            assert_eq!(result.pos, place, "{profile:?}");
        }
    }

    /// Roots: with `warpInSpeed` 0, an owner short of the energy with no live child destroys
    /// itself (a real death).
    #[test]
    fn roots_zero_warp_in_speed_destroys_an_owner_short_of_energy() {
        use sta_content::Profile::{FleetOps4, Fo4};
        for (profile, dies) in [(FleetOps4, false), (Fo4, true)] {
            let (mut sim, db, old, new) = fixture_in(Some(profile), "replacementInstantPlayer = 1\nreplacementKeepOwner = 1\nwarpInSpeed = 0\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
            let mut died = false;
            for _ in 0..3 {
                died |= sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Dying { id, .. } | SimEvent::Destroyed { id, .. } if *id == source));
            }
            assert_eq!(died, dies, "{profile:?}");
            assert_eq!(sim.units.iter().any(|u| u.def == new), !dies, "{profile:?}");
        }
    }

    /// The 4.x and Roots cycle timer is built with the weapon and runs on through a Roots energy
    /// wait, so the activation after a long wait comes on the next tick.
    #[test]
    fn a_roots_energy_wait_runs_the_cycle_timer() {
        use crate::start_effects::Act;
        let (mut sim, db, old, new) = fixture_in(Some(sta_content::Profile::Fo4),
            "replacementInstantPlayer = 1\nreplacementKeepOwner = 1\nreplacementInstantCycle = 0.1\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.specials.set_energy(&sim.units, &db, source, Fixed::ZERO);
        let cycle_due = |sim: &Sim| sim.start_effects.rows_of(source).into_iter().find_map(|(at, act)| matches!(act, Act::ReplaceCycle(0)).then_some(at));
        let due = cycle_due(&sim).expect("a cycle row from the spawn");
        while sim.clock <= due + 2 { sim.step(&[]); }
        assert!(!sim.units.iter().any(|u| u.def == new), "no energy");
        sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(100));
        sim.step(&[]);
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1, "the first activation");
        sim.step(&[]);
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 2, "the overdue cycle on the next tick");
    }

    fn mobile(def: &mut UnitDef) {
        def.movement.max_speed = Fixed::from_int(10);
    }

    /// `replacementMaintainOrders` hands on the one current command: a move to the last of its
    /// waypoints, a guard order.
    #[test]
    fn maintained_orders_carry_one_command() {
        for profile in HOOKS {
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "replacementMaintainOrders = 1\n", mobile);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let goal = Vec3 { x: Fixed::from_int(800), ..Vec3::ZERO };
            sim.set_target(source, Some(goal));
            let last = Vec3 { z: Fixed::from_int(800), ..Vec3::ZERO };
            sim.movement.set_waypoints(source, vec![Vec3 { x: Fixed::from_int(900), ..Vec3::ZERO }, last]);
            sim.step(&[use_weapon(source, Target::None)]);
            let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert_eq!(sim.units.get(result).unwrap().target, Some(last), "{profile:?}");
            assert!(sim.movement.course(result).is_none_or(|c| c.waypoints.is_empty()), "{profile:?}: no queued waypoint");

            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "replacementMaintainOrders = 1\n", mobile);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let ward = sim.spawn_def(old, OWNER, Vec3 { x: Fixed::from_int(300), ..Vec3::ZERO }, HEADING).unwrap();
            assert!(sim.apply_scripted(OWNER, &Order::Guard { units: vec![source], ward }));
            sim.step(&[use_weapon(source, Target::None)]);
            let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert!(matches!(sim.scripted.job(result), Some(&crate::orders::Job::Guard { ward: w, .. }) if w == ward), "{profile:?}");

            // A source with no order hands nothing on.
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "replacementMaintainOrders = 1\n", mobile);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[use_weapon(source, Target::None)]);
            let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert!(sim.units.get(result).unwrap().target.is_none() && sim.scripted.job(result).is_none(), "{profile:?}: nothing for a stop");
        }
    }

    /// Native keeps its own `replacementMaintainOrders`: the move target with its waypoints.
    #[test]
    fn native_maintained_orders_keep_the_move_with_its_waypoints() {
        let (mut sim, _, old, new) = fixture_class_with(Some(sta_content::Profile::Native), "craft", "replacementMaintainOrders = 1\n", mobile);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        let goal = Vec3 { x: Fixed::from_int(800), ..Vec3::ZERO };
        let queued = Vec3 { z: Fixed::from_int(800), ..Vec3::ZERO };
        sim.set_target(source, Some(goal));
        sim.movement.set_waypoints(source, vec![queued]);
        sim.groups.restore_filed(vec![(source, vec![goal])], &sim.units).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
        assert_eq!(sim.units.get(result).unwrap().target, Some(goal));
        assert_eq!(sim.movement.course(result).map(|c| c.waypoints.clone()), Some(vec![queued]), "the queued waypoint");
        assert_eq!(sim.groups.filed().collect::<Vec<_>>(), [(result, &[goal][..])], "the point in a file, which it can leave");
    }

    /// The 4.x and Roots hooks start the source's running transport again on the new craft; the
    /// 3.x hook does not. In 4.x and Roots the move before the transport stays on record; for 3.x
    /// STA64 records nothing during one (#2300).
    #[test]
    fn maintained_orders_restart_the_transport_in_the_four_x_hooks() {
        for (profile, restarts) in [(sta_content::Profile::Fo3, false), (sta_content::Profile::FleetOps4, true), (sta_content::Profile::Fo4, true)] {
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "replacementMaintainOrders = 1\nreplacementInstantPlayer = 1\nreplacementInstantDelay = 0.5\n", |def| {
                mobile(def);
                def.crew = Fixed::from_int(500);
                def.maximum_crew = Some(Fixed::from_int(500));
            });
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let target = sim.spawn_def(old, crate::world::NEUTRAL, Vec3 { x: Fixed::from_int(100), ..Vec3::ZERO }, HEADING).unwrap();
            // A target in reach, short of crew and with its shields down, keeps the transport running.
            let t = sim.units.get_mut(target).unwrap();
            t.crew = Some([Fixed::from_int(10), Fixed::from_int(100_000)]);
            t.shields.now = [Fixed::ZERO; 4];
            let goal = Vec3 { x: Fixed::from_int(800), ..Vec3::ZERO };
            sim.set_target(source, Some(goal));
            sim.step(&[]);
            assert!(sim.apply_transport(OWNER, &[source], target, false), "{profile:?}: transport ordered");
            sim.step(&[]);
            let kept = if restarts { vec![(source, orders::CarriedOrder::Move(goal))] } else { Vec::new() };
            assert_eq!(sim.replacements.orders.rows(), kept, "{profile:?}: recorded");
            assert_eq!(sim.transports.target_of(source), Some(target), "{profile:?}: still transporting");
            // The instant weapon goes off while the transport runs: an order to use it would end it.
            for _ in 0..crate::TICK_HZ { sim.step(&[]); }
            let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert_eq!(sim.transports.target_of(result) == Some(target), restarts, "{profile:?}");
        }
    }

    /// Roots: with `warpInSpeed` 0 and a live child, an activation short of energy does nothing.
    #[test]
    fn roots_zero_warp_in_speed_with_a_live_child_does_nothing() {
        let (mut sim, db, old, new) = fixture_in(Some(sta_content::Profile::Fo4),
            "replacementInstantPlayer = 1\nreplacementKeepOwner = 1\nwarpInSpeed = 0\nreplacementInstantCycle = 0.1\nconcurrentChilds = 2\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        for _ in 0..2 { sim.step(&[]); }
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1, "the first child");
        sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
        for _ in 0..10 { sim.step(&[]); }
        assert!(sim.units.get(source).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)), "alive");
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1, "no second child");
    }

    /// Roots keeps an order to use the weapon given short of special energy and carries it out
    /// once the energy is there; the kept order survives a snapshot. The other hooks refuse it.
    #[test]
    fn roots_keeps_a_manual_order_until_the_energy_is_there() {
        use sta_content::Profile::{FleetOps4, Fo4};
        for (profile, kept) in [(FleetOps4, false), (Fo4, true)] {
            let (mut sim, db, old, new) = fixture_in(Some(profile), "replacementKeepOwner = 1\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
            sim.step(&[use_weapon(source, Target::None)]);
            assert!(!sim.units.iter().any(|u| u.def == new), "{profile:?}: short of energy");
            assert_eq!(sim.replacements.mount(source, 0).and_then(|m| m.pending), kept.then_some(Target::None), "{profile:?}");
            let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
            assert_eq!(restored.digest(), sim.digest(), "{profile:?}");
            for sim in [&mut sim, &mut restored] {
                sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(50));
                sim.step(&[]);
                assert_eq!(sim.units.iter().any(|u| u.def == new), kept, "{profile:?}: carried out with the energy");
            }
            assert_eq!(restored.digest(), sim.digest(), "{profile:?}");
            if kept {
                assert_eq!(sim.specials.energy_of(source), Some(Fixed::from_int(30)), "spent once");
                assert!(sim.replacements.mount(source, 0).is_some_and(|m| m.pending.is_none()));
            }
        }
    }

    /// A snapshot refuses kept orders outside Roots or aimed at an unknown object.
    #[test]
    fn kept_roots_orders_are_checked_on_load() {
        let (mut sim, db, old, _) = fixture_in(Some(sta_content::Profile::Fo4), "replacementKeepOwner = 1\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
        sim.step(&[use_weapon(source, Target::None)]);
        let rows = sim.replacements.pending_rows();
        assert_eq!(rows, [(source, 0, Target::None)]);
        let restore = |rows, db: Option<&ContentDb>| crate::replacement::Replacements::restore(sim.replacements.record(), &sim.units, db)
            .and_then(|mut r| r.restore_pending(rows, &sim.units, db));
        assert!(restore(rows.clone(), Some(&*db)).is_some());
        assert!(restore(vec![(source, 0, Target::Entity(EntityId(999)))], Some(&*db)).is_none(), "unknown target");
        assert!(restore(vec![(source, 1, Target::None)], Some(&*db)).is_none(), "no such mount");
        assert!(restore(vec![(source, 0, Target::None); 2], Some(&*db)).is_none(), "repeated");
        let (_, fo4x, _, _) = fixture_in(Some(sta_content::Profile::FleetOps4), "");
        assert!(restore(rows, Some(&*fo4x)).is_none(), "outside Roots");
    }

    /// A kept order is dropped by Roots' production hold, and with its target.
    #[test]
    fn a_kept_roots_order_goes_with_the_hold_and_with_its_target() {
        let (mut sim, db, old, new) = fixture_class(Some(sta_content::Profile::Fo4), "shipyard", "requiredCrew = 1\nreplacementKeepOwner = 1\n");
        sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        let target = sim.spawn_def(old, OWNER, Vec3 { x: Fixed::from_int(300), ..Vec3::ZERO }, HEADING).unwrap();
        sim.specials.set_energy(&sim.units, &db, source, Fixed::from_int(10));
        sim.step(&[use_weapon(source, Target::Entity(target))]);
        assert_eq!(sim.replacements.mount(source, 0).and_then(|m| m.pending), Some(Target::Entity(target)));
        assert!(sim.despawn(target, None));
        assert_eq!(sim.replacements.mount(source, 0).and_then(|m| m.pending), None, "gone with its target");
        sim.step(&[use_weapon(source, Target::None)]);
        let build = Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: source, what: new, at: None }) };
        sim.step(&[build]);
        sim.step(&[]);
        assert_eq!(sim.replacements.mount(source, 0).and_then(|m| m.pending), None, "dropped by the hold");
    }

    /// `selectMode` under the hooks: value 0 (the default) selects the results where the source
    /// was selected and puts the first in its group (4.x and Roots), unless the new class sets
    /// `ignoreInterface`; 2 sends nothing; Native keeps its own swap.
    #[test]
    fn select_mode_reaches_the_client_per_result() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Native};
        for (profile, odf, expect) in [
            (Fo4, "", Some((false, true))), (FleetOps4, "selectMode = 1\n", Some((true, true))), (Fo3, "", Some((false, false))),
            (Fo4, "selectMode = 2\n", None), (Native, "", None),
        ] {
            let (mut sim, _, old, new) = fixture_in(Some(profile), odf);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let events = sim.step(&[use_weapon(source, Target::None)]).events;
            let select = events.iter().find_map(|e| match e {
                SimEvent::ReplacementSelect { old, results, always, group } => Some((*old, results.clone(), *always, *group)),
                _ => None,
            });
            let result = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert_eq!(select.as_ref().map(|(_, _, always, group)| (*always, *group)), expect, "{profile:?} {odf:?}");
            if let Some((was, results, ..)) = select {
                assert_eq!((was, results), (source, vec![result]));
            }
            let swap = events.iter().any(|e| matches!(e, SimEvent::Replaced { select: true, .. }));
            assert_eq!(swap, profile == Native, "{profile:?}: only Native swaps on the old event");
        }
        let (mut sim, _, old, _) = fixture_class_with(Some(Fo4), "craft", "", |def| def.fleet_policy.ignore_interface = def.odf == "replace_result");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        let events = sim.step(&[use_weapon(source, Target::None)]).events;
        assert!(events.iter().any(|e| matches!(e, SimEvent::ReplacementSelect { group: false, .. })), "ignoreInterface keeps it out of the group");
    }

    #[test]
    fn delayed_instant_replacement_rechecks_capacity_when_it_fires() {
        let odf = "replacementInstantPlayer = 1\nreplacementInstantDelay = 0.1\nDilithiumCost = 5\n";
        let (mut sim, _, old, new) = capped_fixture(odf, false);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.spawn_def(new, OWNER, Vec3::ZERO, HEADING).unwrap();
        let stock = sim.economy.stock_of(OWNER);
        for _ in 0..5 { sim.step(&[]); }
        assert!(sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
        assert_eq!(sim.economy.stock_of(OWNER), stock);

        let (mut sim, _, old, new) = capped_fixture(&format!("{odf}replacementIgnoreFleetCap = 1\n"), false);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.spawn_def(new, OWNER, Vec3::ZERO, HEADING).unwrap();
        for _ in 0..5 { sim.step(&[]); }
        assert!(!sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 2);
    }

    #[test]
    fn manual_targeted_replacement_is_atomic_and_transfers_relative_stats() {
        let (mut sim, db, old, new) = fixture("needTarget = 1\nDilithiumCost = 25\nreplacement0Class0Position = 0, 0, 5\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.units.get_mut(source).unwrap().hull[0] = Fixed::from_int(50);
        sim.economy.set_stock(OWNER, [Fixed::ZERO; 4]);
        sim.step(&[use_weapon(source, Target::Point(Vec3::ZERO))]);
        assert!(sim.units.contains(source));
        assert!(!sim.units.iter().any(|u| u.def == new));
        sim.economy.set_stock(OWNER, [Fixed::from_int(30); 4]);
        sim.step(&[use_weapon(source, Target::None)]);
        assert_eq!(sim.economy.stock_of(OWNER)[0], Fixed::from_int(30));
        let aim = Vec3 { x: Fixed::from_int(80), y: Fixed::ZERO, z: Fixed::from_int(100) };
        let next = sim.step(&[use_weapon(source, Target::Point(aim))]);
        assert!(!sim.units.contains(source));
        let output = sim.units.iter().find(|u| u.def == new).unwrap();
        assert_eq!(output.pos.x, aim.x + Fixed::from_int(5));
        assert_eq!(output.hull[0], Fixed::from_int(100));
        let energy = sim.specials.energy_of(output.id).unwrap();
        assert!((energy - Fixed::from_int(160)).abs() < Fixed::from_f64(0.000_001));
        assert_eq!(sim.economy.stock_of(OWNER)[0], Fixed::from_int(5));
        assert!(next.events.iter().any(|e| matches!(e, SimEvent::Replaced { old, new, .. } if *old == source && *new == output.id)));
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap().digest(), sim.digest());
    }

    /// `transferExtraWeapons` (default on) carries the extra-weapon effects to the new craft with the
    /// time they have left; 0 drops them. Every Fleet Operations hook.
    #[test]
    fn extra_weapon_effects_follow_the_replacement_unless_transfer_is_off() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for profile in [Fo3, FleetOps4, Fo4] {
            for (odf, carried) in [("", true), ("transferExtraWeapons = 0\n", false)] {
                let (mut sim, db, old, new) = fixture_in(Some(profile), odf);
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                let extra = db.key("replace_test").unwrap();
                let until = sim.clock + 300;
                sim.specials.add_fleet_extra_weapon(source, extra, until);
                sim.step(&[use_weapon(source, Target::None)]);
                let output = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
                let on_new: Vec<_> = sim.specials.fleet_extra_weapons(output, sim.clock).collect();
                assert_eq!(on_new, if carried { vec![extra] } else { vec![] }, "{profile:?} {odf:?}");
                if carried {
                    assert_eq!(sim.specials.fleet_extra_weapons(output, until - 1).count(), 1, "{profile:?}: the time left goes along");
                    assert_eq!(sim.specials.fleet_extra_weapons(output, until).count(), 0, "{profile:?}: and no more");
                }
            }
        }
    }

    /// A weapon the replacement takes over from a grant is a new one: it starts on its first wait.
    #[test]
    fn a_granted_weapon_waits_again_on_the_replacement() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for profile in [Fo3, FleetOps4, Fo4] {
            let mut gun = WeaponDef::new("granted_gun", "phaser", WeaponKind::Beam);
            gun.damage = Fixed::ONE;
            gun.refire = 100;
            gun.initial_shot_delay_modifier = Some(Fixed::ONE);
            let (mut sim, db, old, new) = fixture_built(Some(profile), "craft", "", |_| {}, |builder| builder.weapon(gun));
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let gun = db.key("granted_gun").unwrap();
            sim.specials.add_fleet_extra_weapon(source, gun, sim.clock + 3000);
            assert!(sim.specials.fleet_extra_ready(source, gun, sim.clock));
            sim.step(&[use_weapon(source, Target::None)]);
            let output = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert!(!sim.specials.fleet_extra_ready(output, gun, sim.clock + 90), "{profile:?}");
            assert!(sim.specials.fleet_extra_ready(output, gun, sim.clock + 100), "{profile:?}");
        }
    }

    /// A given weapon the replacement is built with is not given to it a second time.
    #[test]
    fn a_granted_weapon_the_replacement_is_built_with_is_not_carried_over() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for profile in [Fo3, FleetOps4, Fo4] {
            let guns = |builder: sta_content::ContentBuilder| ["granted_gun", "other_gun"].into_iter()
                .fold(builder, |builder, name| builder.weapon(WeaponDef::new(name, "phaser", WeaponKind::Beam)));
            let built_in = |unit: &mut UnitDef| if unit.odf == "replace_result" {
                unit.hardpoints.push(Hardpoint { weapon: DefRef::new("granted_gun"), node: "hp01".into(), arc: None });
            };
            let (mut sim, db, old, new) = fixture_built(Some(profile), "craft", "", built_in, guns);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let [gun, other] = ["granted_gun", "other_gun"].map(|name| db.key(name).unwrap());
            for weapon in [gun, other] {
                sim.specials.add_fleet_extra_weapon(source, weapon, sim.clock + 300);
            }
            sim.step(&[use_weapon(source, Target::None)]);
            let output = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert_eq!(sim.specials.fleet_extra_weapons(output, sim.clock).collect::<Vec<_>>(), [other], "{profile:?}");
        }
    }

    fn said(events: &[SimEvent]) -> Vec<(EntityId, ContentKey)> {
        events.iter().filter_map(|e| match e {
            SimEvent::ReplacementSaid { speaker, weapon } => Some((*speaker, *weapon)),
            _ => None,
        }).collect()
    }

    /// `replacementEvent`: the new vessel says it when the source goes, the source when it stays
    /// (Fleet Operations hooks); Native says nothing.
    #[test]
    fn the_replacement_event_is_said_by_the_new_vessel_or_the_kept_source() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for profile in [Some(Fo3), Some(FleetOps4), Some(Fo4), None] {
            for keep in [false, true] {
                let odf = format!("replacementEvent = \"MadeUpLine\"\nreplacementKeepOwner = {}\n", u8::from(keep));
                let (mut sim, db, old, new) = fixture_in(profile, &odf);
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                sim.step(&[]);
                let out = sim.step(&[use_weapon(source, Target::None)]);
                let made = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
                let expected = if profile.is_none() { vec![] }
                    else { vec![(if keep { source } else { made }, db.key("replace_test").unwrap())] };
                assert_eq!(said(&out.events), expected, "{profile:?}, keep owner {keep}");
            }
        }
        let (mut sim, _, old, _) = fixture_in(Some(Fo4), "");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[]);
        assert!(said(&sim.step(&[use_weapon(source, Target::None)]).events).is_empty(), "no event, no line");
    }

    /// The weapon's `fireSound` plays with the replacement, a line or not (Fleet Operations hooks); elsewhere none does.
    #[test]
    fn a_replacement_plays_the_weapons_fire_sound_where_it_stands() {
        for profile in sta_content::Profile::ALL {
            for keep in [false, true] {
                for sound in [None, Some("change.wav".to_owned())] {
                    let odf = format!("replacementKeepOwner = {}\n", u8::from(keep));
                    let with_sound = |mut weapon: WeaponDef| { weapon.fire_sound = sound.clone(); weapon };
                    let (mut sim, db, old, new) = fixture_sounding(Some(profile), &odf, with_sound);
                    let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                    sim.step(&[]);
                    let out = sim.step(&[use_weapon(source, Target::None)]);
                    let played: Vec<_> = out.events.iter().filter_map(|e| match e {
                        SimEvent::WeaponFireSound { shooter, weapon } => Some((*shooter, *weapon)),
                        _ => None,
                    }).collect();
                    let expected = if profile.has_fo_hook() && sound.is_some() {
                        let made = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
                        vec![(if keep { source } else { made }, db.key("replace_test").unwrap())]
                    } else {
                        vec![]
                    };
                    assert_eq!(played, expected, "{profile:?}, keep owner {keep}, {sound:?}");
                }
            }
        }
    }

    /// A Roots producer with something queued.
    fn queued_producer(odf: &str, profile: sta_content::Profile) -> (Sim, Arc<ContentDb>, EntityId, ContentKey) {
        let (mut sim, db, old, new) = fixture_class(Some(profile), "shipyard", odf);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
        sim.step(&[]);
        let build = Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: source, what: new, at: None }) };
        sim.step(&[build]);
        assert!(sim.production.has_queue(source), "the yard queued the job");
        (sim, db, source, new)
    }

    /// `requiredCrew` in Roots: a flag in its low byte that holds the weapon while its owner has
    /// anything queued. Fleet Operations 4.0 ignores the key.
    #[test]
    fn roots_holds_a_flagged_replacement_while_its_owner_builds() {
        use sta_content::Profile::{FleetOps4, Fo4};
        for (profile, odf, fires) in [
            (Fo4, "requiredCrew = 1\n", false),
            (Fo4, "requiredCrew = -1\n", false),
            (Fo4, "requiredCrew = 256\n", true),
            (Fo4, "", true),
            (FleetOps4, "requiredCrew = 1\n", true),
        ] {
            let (mut sim, _, source, new) = queued_producer(odf, profile);
            let before = sim.units.iter().filter(|u| u.def == new).count();
            let out = sim.step(&[use_weapon(source, Target::None)]);
            let fired = sim.units.iter().filter(|u| u.def == new).count() > before;
            assert_eq!(fired, fires, "{profile:?} {odf:?}");
            assert_eq!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), !fires, "{profile:?} {odf:?}");
        }
        // With the queue empty the weapon works.
        let (mut sim, _, old, new) = fixture_class(Some(Fo4), "shipyard", "requiredCrew = 1\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[]);
        sim.step(&[use_weapon(source, Target::None)]);
        assert!(sim.units.iter().any(|u| u.def == new), "an idle producer is not held");
    }

    /// Roots' hold: a first delay that runs out while held (a zero one on the first held tick)
    /// marks the first activation done without firing it. Without a cycle the weapon then never
    /// fires; with one it fires a whole cycle after the release.
    #[test]
    fn roots_hold_spends_a_first_delay_that_runs_out_while_held() {
        for (timers, fires_after) in [
            ("replacementInstantDelay = 0.5\n", None), ("replacementInstantDelay = 0.5\nreplacementInstantCycle = 1\n", Some(true)),
            ("", None), ("replacementInstantCycle = 1\n", Some(true)),
        ] {
            let odf = format!("requiredCrew = 1\nreplacementInstantPlayer = 1\n{timers}");
            let (mut sim, db, old, new) = fixture_class(Some(sta_content::Profile::Fo4), "shipyard", &odf);
            sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let build = Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: source, what: new, at: None }) };
            sim.step(&[build]);
            for _ in 0..40 { sim.step(&[]); }
            let fired = |sim: &Sim| !sim.units.contains(source);
            assert!(sim.units.contains(source), "{timers:?}: held");
            let (production, units, economy) = (&mut sim.production, &sim.units, &mut sim.economy);
            production.cancel(&db, units, economy, OWNER, &[source]);
            sim.step(&[]);
            match fires_after {
                Some(_) => {
                    assert!(sim.units.contains(source), "{timers:?}: waits for the cycle");
                    for _ in 0..40 { sim.step(&[]); }
                    assert!(fired(&sim), "{timers:?}: fires a cycle after the release");
                }
                None => {
                    for _ in 0..200 { sim.step(&[]); }
                    assert!(sim.units.contains(source), "{timers:?}: never fires");
                }
            }
        }
    }

    /// The hold stops the instant cycle's timer: a held cycle row is put off by each held tick.
    #[test]
    fn roots_hold_stops_the_instant_cycle() {
        use crate::start_effects::Act;
        let odf = "requiredCrew = 1\nreplacementInstantPlayer = 1\nreplacementInstantDelay = 0.1\nreplacementInstantCycle = 5\nreplacementKeepOwner = 1\n";
        let (mut sim, db, old, new) = fixture_class(Some(sta_content::Profile::Fo4), "shipyard", odf);
        sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        for _ in 0..300 {
            if sim.units.iter().any(|u| u.def == new) { break; }
            sim.step(&[]);
        }
        assert!(sim.units.iter().any(|u| u.def == new), "the first instant replacement fired");
        let [(due, Act::ReplaceCycle(0))] = sim.start_effects.rows_of(source)[..] else { panic!("one cycle row") };
        let build = Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: source, what: new, at: None }) };
        sim.step(&[build]);
        let mut held = 0;
        for _ in 0..4 {
            held += u64::from(sim.production.has_queue(source));
            sim.step(&[]);
        }
        assert_eq!(held, 4);
        let [(later, Act::ReplaceCycle(0))] = sim.start_effects.rows_of(source)[..] else { panic!("one cycle row") };
        assert!(later >= due + held && later <= due + held + 1, "{due} + {held} held ticks -> {later}");
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.start_effects.rows_of(source), sim.start_effects.rows_of(source));
        assert_eq!(restored.digest(), sim.digest());
    }

    /// The hold stops the weapon's shot timer: a kept source waits the held ticks on top of its refire.
    #[test]
    fn roots_hold_stops_the_shot_timer() {
        let (mut sim, db, old, new) = fixture_class(Some(sta_content::Profile::Fo4), "shipyard", "requiredCrew = 1\nreplacementKeepOwner = 1\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
        sim.step(&[]);
        sim.step(&[use_weapon(source, Target::None)]);
        let ready = sim.replacements.mount(source, 0).expect("the mount fired").ready;
        let build = Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::Build { builder: source, what: new, at: None }) };
        sim.step(&[build]);
        let ready_now = |sim: &Sim| sim.replacements.mount(source, 0).unwrap().ready;
        let mut held = 0;
        for _ in 0..5 {
            let (queued, before) = (sim.production.has_queue(source), ready_now(&sim));
            sim.step(&[]);
            assert_eq!(ready_now(&sim), before + u64::from(queued), "put off by every held tick");
            held += u64::from(queued);
        }
        assert_eq!(held, 5, "the job stayed queued");
        assert!(ready_now(&sim) > ready + 4);
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap().digest(), sim.digest());
    }


    /// `replacementEnemyOfAll`: each Fleet Operations hook marks the new objects; the flag is saved,
    /// goes with its unit, and a snapshot outside the Armada II family or of an unknown unit is refused.
    #[test]
    fn enemy_of_all_marks_each_new_object_under_the_hooks_only() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4, Sta2Classic};
        for (profile, marked) in [(Some(Fo3), true), (Some(FleetOps4), true), (Some(Fo4), true), (Some(Sta2Classic), false), (None, false)] {
            let (mut sim, db, old, new) = fixture_in(profile, "replacementEnemyOfAll = 1\n");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[use_weapon(source, Target::None)]);
            let output = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
            assert_eq!(sim.enemy_of_all.contains(output), marked, "{profile:?}");
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
            assert_eq!(restored.enemy_of_all, sim.enemy_of_all, "{profile:?}");
            assert_eq!(restored.digest(), sim.digest(), "{profile:?}");
            sim.retire(output);
            assert!(sim.enemy_of_all.is_empty(), "{profile:?}: the flag goes with its unit");
        }
        let (mut sim, db, old, new) = fixture_in(Some(Fo4), "");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(source, Target::None)]);
        let output = sim.units.iter().find(|u| u.def == new).expect("replaced").id;
        assert!(sim.enemy_of_all.is_empty(), "the key is off by default");
        let digest = sim.digest();
        sim.enemy_of_all.insert(output);
        assert_ne!(sim.digest(), digest, "the flag is in the digest");
        sim.enemy_of_all.insert(EntityId(output.0 + 1000));
        assert!(Sim::from_snapshot(&sim.snapshot(), Some(db)).is_err(), "a flag of an unknown unit");
        let (mut sim, db, old, _) = fixture_in(None, "");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.enemy_of_all.insert(source);
        assert!(Sim::from_snapshot(&sim.snapshot(), Some(db)).is_err(), "a flag outside the Armada II family");
    }

    #[test]
    fn autonomous_keep_owner_cycles_but_respects_live_child_capacity_after_load() {
        let (mut sim, db, old, new) = fixture(
            "replacementInstantPlayer = 1\nreplacementInstantCycle = 0.1\nreplacementKeepOwner = 1\nconcurrentChilds = 1\n"
        );
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        for _ in 0..8 {
            sim.step(&[]);
        }
        let child = sim.units.iter().find(|u| u.def == new).expect("instant cycle created a child").id;
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert!(sim.despawn(child, None) && restored.despawn(child, None));
        for _ in 0..6 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(restored.digest(), sim.digest());
        }
        assert!(sim.units.contains(source));
        assert_eq!(sim.units.iter().filter(|u| u.def == new).count(), 1);
    }

    #[test]
    fn fo4_nebula_retrofit_runs_pushbuild_then_replacement_when_installed() {
        let Ok(root) = std::env::var("STA64_REPLACE_FO4_INSTALL") else { return };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some("FO4")).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let first = db.key("fed_nebula_engP").unwrap();
        let pushed = db.key("fed_nebula_engPC").unwrap();
        let result = db.key("fed_nebula_engPM").unwrap();
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 8, content: Arc::new(db), map: Arc::new(MapDef::empty()),
            players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "federation".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        sim.economy.set_stock(OWNER, [Fixed::from_int(90_000); 4]);
        sim.economy.edit_team_crew(OWNER, Fixed::from_int(9_000));
        let source = sim.spawn_def(first, OWNER, Vec3::ZERO, HEADING).unwrap();
        assert_eq!(sim.production.queue(source).first(), Some(&(pushed, 0)));
        let mut pushed_finished = false;
        let mut replaced = false;
        for _ in 0..2_200 {
            let out = sim.step(&[]);
            for event in &out.events {
                match *event {
                    SimEvent::Built { builder, .. } if builder == source => pushed_finished = true,
                    SimEvent::Replaced { old, new, .. } if old == source => {
                        assert_eq!(sim.units.get(new).map(|u| u.def), Some(result));
                        replaced = true;
                    }
                    _ => {}
                }
            }
            if replaced { break; }
        }
        assert!(pushed_finished, "the pushed build never completed");
        assert!(replaced, "the installed retrofit weapon never fired");
    }

    /// Owner PlayerId(1) holds a pod raising shield capacity by `factor` (Fo3 redirects every
    /// shield pod to capacity). Returns the sim, content and the base and result keys.
    fn upgraded_fixture(factor: f64, with_pod: bool) -> (Sim, Arc<ContentDb>, ContentKey, ContentKey) {
        use sta_content::{Profile, SystemUpgrade, UpgradeSystem};
        let n = Fixed::from_int;
        let mut base = UnitDef::new("swap_base", "craft");
        base.hull = n(100);
        base.shields.max = n(100);
        base.hardpoints.push(Hardpoint { weapon: DefRef::new("swap_test"), node: "hp01".into(), arc: None });
        let mut result = UnitDef::new("swap_result", "craft");
        result.hull = n(100);
        result.shields.max = n(100);
        result.hardpoints.push(Hardpoint { weapon: DefRef::new("swap_test"), node: "hp01".into(), arc: None });
        let mut pod = UnitDef::new("swap_pod", "pod");
        pod.hull = n(10);
        pod.system_upgrade = Some(SystemUpgrade { system: UpgradeSystem::Shields, tier: 3, multiplier: Fixed::from_f64(factor) });
        let raw = sta_odf::resolve("swap_test", &mut |_| Some(
            "classLabel = replaceweapon\nreplacement0Class0 = swap_result\nreplacement0Class0Weight = 1\n".to_owned()
        )).unwrap();
        let mut weapon = WeaponDef::new("swap_test", "replaceweapon", WeaponKind::Beam);
        weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        weapon.refire = 60;
        let db = Arc::new(ContentDb::builder().profile(Profile::Fo3)
            .unit(base).unit(result).unit(pod).weapon(weapon).build().unwrap());
        let (old, new) = (db.key("swap_base").unwrap(), db.key("swap_result").unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 7, content: db.clone(), map: Arc::new(MapDef::empty()),
            players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        if with_pod {
            sim.spawn_def(db.key("swap_pod").unwrap(), OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.step(&[]);
        }
        (sim, db, old, new)
    }

    fn shield_of(sim: &Sim, def: ContentKey) -> (Fixed, Fixed) {
        let unit = sim.units.iter().find(|u| u.def == def && u.hull[0] > Fixed::ZERO).expect("unit exists");
        (unit.shields.now[0], unit.shields.max)
    }

    #[test]
    fn swap_keeps_the_shield_fraction_of_the_upgraded_maximum_without_cumulative_loss() {
        let n = Fixed::from_int;
        let (mut sim, _db, old, new) = upgraded_fixture(1.5, true);
        let ship = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[]);
        assert_eq!(shield_of(&sim, old), (n(150), n(150)));
        sim.units.get_mut(ship).unwrap().shields.now[0] = n(75);
        sim.step(&[use_weapon(ship, Target::None)]);
        assert!(!sim.units.contains(ship));
        assert_eq!(shield_of(&sim, new), (n(75), n(150)));
        // A second and third swap (the result swaps to itself) lose nothing more.
        for _ in 0..2 {
            let id = sim.units.iter().find(|u| u.def == new).unwrap().id;
            sim.step(&[use_weapon(id, Target::None)]);
            assert_eq!(shield_of(&sim, new), (n(75), n(150)));
        }
    }

    #[test]
    fn swap_leaves_full_shields_full_and_an_unupgraded_owner_unchanged() {
        let n = Fixed::from_int;
        let (mut sim, _db, old, new) = upgraded_fixture(1.5, true);
        let ship = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[use_weapon(ship, Target::None)]);
        assert_eq!(shield_of(&sim, new), (n(150), n(150)));
        let (mut sim, _db, old, new) = upgraded_fixture(1.5, false);
        let ship = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.units.get_mut(ship).unwrap().shields.now[0] = n(40);
        sim.step(&[use_weapon(ship, Target::None)]);
        let (now, max) = shield_of(&sim, new);
        assert!((now - n(40)).abs() < Fixed::from_f64(0.000_001) && max == n(100));
    }

    #[test]
    fn promotion_keeps_the_shield_fraction_of_the_upgraded_maximum() {
        let n = Fixed::from_int;
        let (mut sim, db, old, new) = upgraded_fixture(1.5, true);
        let ship = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[]);
        sim.units.get_mut(ship).unwrap().shields.now[0] = n(30);
        sim.promote_vessel(&db, ship, new).unwrap();
        for _ in 0..2 {
            let (now, max) = shield_of(&sim, new);
            assert!((now - n(30)).abs() < Fixed::from_f64(0.000_001) && max == n(150), "{now:?}");
            sim.step(&[]);
        }
    }
    /// #2028 S1: `entity:replace(odf)` on the Fleet Operations hook profiles: the new unit takes the
    /// old one's place, owner, race and label and a replacement link; nothing else carries over.
    #[test]
    fn a_script_replace_follows_the_fleet_operations_hook() {
        let script = |edit| Command { player: PlayerId::SCRIPT, seq: 3, kind: CommandKind::Edit(edit) };
        for (profile, hooked) in [(sta_content::Profile::Fo4, true), (sta_content::Profile::Fo3, true), (sta_content::Profile::Sta2Classic, false)] {
            let (mut sim, _, old_def, new_def) = fixture_in(Some(profile), "");
            let old = sim.spawn_def(old_def, OWNER, Vec3::from_f32([120.0, 0.0, -40.0]), HEADING).unwrap();
            sim.attrs.set_race(old, "made_up");
            sim.labels.insert(old, "anchor".into());
            sim.units.get_mut(old).unwrap().hull[0] = Fixed::from_int(10);
            use crate::command::Edit;
            let out = sim.step(&[script(Edit::ScriptReplace { request: 5, old, odf: new_def })]);
            if !hooked {
                assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}");
                assert!(sim.units.contains(old));
                continue;
            }
            let new = out.events.iter().find_map(|e| match *e {
                SimEvent::ScriptSpawned { request: 5, id } => Some(id),
                _ => None,
            }).expect("a receipt");
            assert!(out.events.contains(&SimEvent::Replaced { old, new, select: false }), "{profile:?}");
            assert!(!sim.units.contains(old), "gone silently");
            assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Departed { .. })), "it has a successor");
            // Something that is no craft takes no link: the old unit departs.
            let plain = sim.spawn_def(old_def, OWNER, Vec3::from_f32([-120.0, 0.0, 40.0]), HEADING).unwrap();
            sim.units.get_mut(plain).unwrap().kind = EntityKind::Prop;
            let unlinked = sim.step(&[script(Edit::ScriptReplace { request: 7, old: plain, odf: new_def })]);
            assert!(unlinked.events.contains(&SimEvent::Departed { id: plain, how: crate::event::Departure::Replaced }), "{profile:?}");
            assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Destroyed { .. })));
            let unit = sim.units.get(new).unwrap();
            assert_eq!((unit.def, unit.owner, unit.pos), (new_def, OWNER, Vec3::from_f32([120.0, 0.0, -40.0])));
            assert_eq!(unit.hull[0], Fixed::from_int(200), "its own stats, not the old one's");
            assert_eq!((sim.attrs.race(new), sim.labels.get(new).map(String::as_str)), (Some("made_up"), Some("anchor")));
            assert_eq!(sim.replacements.actors.get(new).and_then(|a| a.parent), Some(old_def), "the replacement link");
            // A unit gone or dying, or a key that is no unit, is refused.
            assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 6, old, odf: new_def }));
            assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 6, old: new, odf: ContentKey(9_999) }));
            assert!(!sim.apply_edit(PlayerId::BENCH, &Edit::ScriptReplace { request: 6, old: new, odf: old_def }), "scripts only");
        }
    }

    /// A craft that goes on as another keeps the kill it made while its victim still dies: through its replace
    /// weapon and through a script's replace as through a promotion (STA64's own rule; not measured). Before: only
    /// the promotion handed it on, and the kill was nobody's.
    #[test]
    fn the_successor_takes_the_kill_its_source_made() {
        use crate::command::Edit;
        for profile in HOOKS {
            for way in 0..3 {
                let (mut sim, db, old, new) = fixture_in(Some(profile), "replacementKeepOwner = 0\n");
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                let victim = sim.spawn_def(old, OWNER, Vec3::from_f32([400.0, 0.0, 0.0]), HEADING).unwrap();
                assert!(sim.start_dying(&db, vec![(victim, Some(source))]).is_empty(), "{profile:?}: it has a dying phase");
                let made = match way {
                    0 => replace_now(&mut sim, source, new).expect("replaced"),
                    1 => {
                        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 5, old: source, odf: new }));
                        sim.units.iter().find(|u| u.def == new).expect("replaced").id
                    }
                    _ => sim.promote_vessel(&db, source, new).expect("promoted"),
                };
                assert!(!sim.units.contains(source), "{profile:?}, way {way}: the source is gone");
                assert!(sim.dying.contains(victim), "{profile:?}, way {way}: still dying");
                assert!(sim.dying.killed_by(made) && !sim.dying.killed_by(source), "{profile:?}, way {way}");
            }
        }
    }

    /// A manual activation of `source`'s replace weapon, stepped until the result exists.
    fn replace_now(sim: &mut Sim, source: EntityId, new_def: ContentKey) -> Option<EntityId> {
        sim.step(&[use_weapon(source, Target::None)]);
        for _ in 0..200 {
            if let Some(unit) = sim.units.iter().find(|u| u.def == new_def) {
                return Some(unit.id);
            }
            sim.step(&[]);
        }
        None
    }

    /// Systems for the source (100 points each) and the result (40 each).
    fn with_systems(def: &mut UnitDef) {
        let points = if def.odf == "replace_base" { 100 } else { 40 };
        def.system_hit_points = [Fixed::from_int(points); 5];
    }

    /// `transferStats` under every Fleet Operations hook: each system takes the source's health
    /// as a share of the source's maximum (read from the hooks, static). Native, and the key off,
    /// leave the new craft's systems whole.
    #[test]
    fn transfer_stats_carries_each_systems_health_share_under_the_hooks() {
        let cases = HOOKS.into_iter().map(|p| (Some(p), "", 20)).chain([
            (None, "", 0),
            (Some(sta_content::Profile::Fo4), "transferStats = 0\n", 0),
        ]);
        for (profile, odf, want) in cases {
            let (mut sim, _, old, new) = fixture_class_with(profile, "craft", odf, with_systems);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.subsystems.edit(source, |r| r.damage[0] = Fixed::from_int(50).to_bits());
            let made = replace_now(&mut sim, source, new).expect("replaced");
            // Passive repair mends a little of the source's damage before the activation.
            let damage = Fixed::from_bits(sim.subsystems.get(made).map_or(0, |r| r.damage[0]));
            let want = Fixed::from_int(want);
            assert!(damage <= want && damage + Fixed::ONE > want, "{profile:?} {odf}: {damage:?}");
        }
    }

    /// `transferStats` under the hooks: a system's online state, its permanent-disable flag, a
    /// hit's destroyed latch and its timed disable carry over; a system switched off without the
    /// flag comes back under the step rule (read from the hooks, static). Native carries none.
    #[test]
    fn transfer_stats_carries_system_states_and_timed_disables_under_the_hooks() {
        use crate::command::Subsystem;
        for profile in HOOKS.into_iter().map(Some).chain([None]) {
            let hooked = profile.is_some();
            let (mut sim, _, old, new) = fixture_class_with(profile, "craft", "", with_systems);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let until = sim.clock + 600;
            // Engines destroyed by a hit (latched, half its points gone); shields permanently
            // disabled; sensors switched off raw; life support under a timed disable.
            sim.subsystems.edit(source, |r| { r.damage[0] = Fixed::from_int(50).to_bits(); r.set_destroyed(0, true); });
            sim.set_system_switch(source, 0, true);
            sim.set_system_switch(source, 2, true);
            sim.craft_systems.edit(source, |r| r.permanent |= 1 << 2);
            sim.set_system_switch(source, 4, true);
            sim.specials.hold_a2_for_test(source, Subsystem::LifeSupport, until);
            let made = replace_now(&mut sim, source, new).expect("replaced");
            let row = sim.subsystems.get(made).unwrap_or_default();
            let flags = sim.craft_systems.get(made);
            assert_eq!(row.destroyed(0) && sim.system_switched_off(made, 0), hooked, "{profile:?}: engines destroyed");
            assert_eq!(flags.permanent & (1 << 2) != 0 && sim.system_switched_off(made, 2), hooked, "{profile:?}: shields held");
            assert_eq!(flags.returning & (1 << 4) != 0, hooked, "{profile:?}: sensors come back under the step rule");
            assert_eq!(sim.specials.a2_held(made, Subsystem::LifeSupport, sim.clock), hooked, "{profile:?}: timed disable");
            sim.step(&[]);
            assert!(!sim.system_switched_off(made, 4), "{profile:?}: sensors back on");
        }
    }

    /// A craft whose shields a transfer took down hands its replacement the recorded points, in proportion to the two
    /// maximums, which it has from its first step on, and the rest of the disable timer; a generator a
    /// script switched off has none on record (`repair::downed_shields`).
    #[test]
    fn a_replacement_takes_the_recorded_shield_points_under_the_hooks() {
        use crate::command::{Edit, Subsystem};
        for profile in HOOKS {
            let with_shields = |def: &mut UnitDef| {
                with_systems(def);
                def.shields.max = Fixed::from_int(if def.odf == "replace_base" { 120 } else { 400 });
                def.transport.shield_delay = Some(Fixed::from_int(2));
            };
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "", with_shields);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let max = sim.unit(source).unwrap().shields.max;
            sim.unit_mut(source).unwrap().shields.now[0] = max / Fixed::from_int(4);
            sim.take_shields_down(&sim.content.clone().unwrap(), source);
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert_eq!(sim.unit(made).unwrap().shields.now[0], Fixed::from_int(100), "{profile:?}: a quarter of the new maximum, on its first step");
            assert_eq!(sim.downed_shield_measure(made), Some(-Fixed::ONE), "{profile:?}: the shields are back, the generator is not");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(source, Subsystem::Shields, false)));
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert_eq!(sim.downed_shield_measure(made), Some(-Fixed::ONE), "{profile:?}: a script records nothing");
            // A weapon's timed disable runs on, on both kinds of record, and so does what it reads.
            for armada_one in [false, true] {
                let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
                sim.unit_mut(source).unwrap().shields.now[0] = max / Fixed::from_int(4);
                let until = sim.clock + 600;
                if armada_one {
                    sim.specials.hold_a1_shields_for_test(source, until);
                } else {
                    sim.specials.hold_a2_for_test(source, Subsystem::Shields, until);
                }
                let known: Vec<_> = sim.units.iter().map(|u| u.id).collect();
                sim.step(&[use_weapon(source, Target::None)]);
                while sim.units.iter().all(|u| known.contains(&u.id)) {
                    assert!(sim.clock < until, "{profile:?}: replaced");
                    sim.step(&[]);
                }
                let made = sim.units.iter().map(|u| u.id).find(|id| !known.contains(id)).unwrap();
                sim.step(&[]);
                assert!(sim.specials.shields_held(made, until - 1) && !sim.specials.shields_held(made, until), "{profile:?}: the time left");
                assert_eq!(sim.downed_shield_measure(made), Some(Fixed::from_int(100)), "{profile:?}: a timed effect");
            }
        }
    }

    /// A shield generator lost to damage is not disabled, on the source or on its replacement: the retreat test keeps
    /// the usual measure.
    #[test]
    fn a_destroyed_shield_generator_leaves_the_replacement_its_usual_retreat_measure() {
        for profile in HOOKS {
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "craft", "", with_systems);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.subsystems.edit(source, |r| { r.damage[2] = Fixed::from_int(50).to_bits(); r.set_destroyed(2, true); });
            sim.set_system_switch(source, 2, true);
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert!(sim.system_switched_off(made, 2), "{profile:?}: carried over");
            assert_eq!([source, made].map(|id| sim.downed_shield_measure(id)), [None; 2], "{profile:?}");
        }
    }

    /// A field weapon's hold on its own caster's engines while the cloud grows names the caster as
    /// its source; the copy on a replacement names the new craft, so the effect stays valid and a
    /// snapshot taken during the growth loads (the hold stays the new craft's own).
    #[test]
    fn a_replaced_casters_own_engine_hold_survives_a_snapshot() {
        use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
        use sta_content::{A2Effect, A2SpecialDef, A2Target};
        let mut raise = WeaponDef::new("raise_gas", "raise_gas", WeaponKind::Beam);
        raise.base.special = Some(true);
        raise.range = Fixed::from_int(200);
        raise.energy_cost = Fixed::from_int(10);
        raise.refire = 4;
        raise.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        raise.a2_special = Some(A2SpecialDef {
            effect: A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Nebula, growth: 300, shrink: 0, scale: Fixed::ONE }),
            target: A2Target::Immediate, duration: 7, flight: 100, max_targets: 1, hit_condition: 0, projectile: false,
        });
        raise.stock_object = Some("gas_fixture".into());
        let mut gas = crate::nebula::tests::nebula("gas_fixture", "");
        gas.special_hazard = Some(Hazard { radius: Fixed::from_int(75), damage: Fixed::ZERO, lifetime: 400, storm: None });
        for profile in HOOKS {
            let (mut sim, db, old, new) = fixture_built(Some(profile), "craft", "", |d| {
                // The hooks copy a timed disable onto a system the new craft has.
                with_systems(d);
                if d.odf == "replace_base" {
                    d.hardpoints.push(Hardpoint { weapon: DefRef::new("raise_gas"), node: "hp01".into(), arc: None });
                }
            }, |b| b.weapon(raise.clone()).unit(gas.clone()));
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            // The field weapon is special 0; replace weapons count after the other specials.
            let order = |slot| Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![source], slot, target: Target::None }) };
            sim.step(&[order(0)]);
            assert!(sim.specials.engines_held(source, sim.clock), "{profile:?}: the cast holds its caster");
            sim.step(&[order(1)]);
            let made = (0..200).find_map(|_| {
                let found = sim.units.iter().find(|u| u.def == new).map(|u| u.id);
                if found.is_none() { sim.step(&[]); }
                found
            }).expect("replaced");
            assert!(!sim.units.contains(source), "{profile:?}: the source is gone");
            assert!(sim.specials.engines_held(made, sim.clock), "{profile:?}: the hold carries over");
            let loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).expect("the snapshot loads");
            assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
        }
    }

    /// `transferStats` under the hooks: a slow on the source is copied onto a new craft, the same
    /// share of the new class's speed (read from the hooks, static). Native copies none.
    #[test]
    fn transfer_stats_copies_a_slow_onto_the_new_craft_under_the_hooks() {
        let half = Fixed::from_f64(0.5);
        for profile in HOOKS.into_iter().map(Some).chain([None]) {
            let (mut sim, _, old, new) = fixture_in(profile, "");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.specials.slow_for_test(source, half);
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert_eq!(sim.specials.gravity_slow(made, sim.clock), profile.map(|_| half), "{profile:?}");
        }
    }

    /// `transferStats` under the hooks: each other timed effect on the source (a drain, a chant,
    /// an invulnerability, a shared sight, a spy, a cloak-detection reveal, a stasis hold) runs on
    /// the new craft unscaled for the time it had left. Native copies none (read from the hooks,
    /// static).
    #[test]
    fn transfer_stats_carries_timed_effects_unscaled_under_the_hooks() {
        const KINDS: [&str; 7] = ["drain", "remodulate", "chant", "intel", "fleet_drain", "spy", "reveal"];
        for profile in HOOKS.into_iter().map(Some).chain([None]) {
            let hooked = profile.is_some();
            let (mut sim, _, old, new) = fixture_in(profile, "");
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            let until = sim.clock + 900;
            // The hold keeps the other effects of its craft from running out.
            for kind in KINDS {
                sim.specials.hold_effect_for_test(source, kind, until);
            }
            sim.specials.hold_stasis_for_test(source, until);
            let made = replace_now(&mut sim, source, new).expect("replaced");
            let now = sim.clock;
            for kind in KINDS {
                let left = sim.specials.effect_left_for_test(made, kind, now);
                assert_eq!(left, hooked.then_some(900), "{profile:?} {kind}: remaining time kept, unscaled");
            }
            assert_eq!(sim.specials.stasis(made, now), hooked, "{profile:?}: stasis");
            assert_eq!(sim.specials.a2_invulnerable(made, now), hooked, "{profile:?}: invulnerable");
        }
    }

    /// The hooks recreate only their listed kinds: a speed boost, a boarding party on its way
    /// aboard (either kind), the hooks' repair effect and a starbase capture view end with the
    /// source (read from the hooks, static). The sim's step drops these test effects for want of their weapons, so the
    /// carry is checked on the specials alone; it is the same call in every hook profile.
    #[test]
    fn transfer_stats_does_not_carry_a_speed_boost_boarding_party_repair_or_capture_view() {
        for kind in ["boost", "boarding", "fleet_boarding", "repair", "view"] {
            let mut specials = crate::specials::Specials::default();
            specials.hold_effect_for_test(EntityId(1), kind, 900);
            specials.hold_effect_for_test(EntityId(1), "reveal", 900);
            specials.copy_timed_effects(EntityId(1), EntityId(2), 100);
            assert_eq!(specials.effect_left_for_test(EntityId(2), kind, 100), None, "{kind}");
            assert_eq!(specials.effect_left_for_test(EntityId(2), "reveal", 100), Some(800), "{kind}: the reveal goes on");
        }
    }

    /// An effect that has run out is not carried, and the key off carries none.
    #[test]
    fn transfer_stats_leaves_expired_timed_effects_and_honours_the_key() {
        let (mut sim, _, old, new) = fixture_in(Some(sta_content::Profile::Fo3), "");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.specials.hold_effect_for_test(source, "drain", sim.clock);
        let made = replace_now(&mut sim, source, new).expect("replaced");
        assert!(sim.specials.effect_left_for_test(made, "drain", 0).is_none());
        let (mut sim, _, old, new) = fixture_in(Some(sta_content::Profile::Fo3), "transferStats = 0\n");
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.specials.hold_effect_for_test(source, "remodulate", sim.clock + 900);
        let made = replace_now(&mut sim, source, new).expect("replaced");
        assert!(!sim.specials.a2_invulnerable(made, sim.clock));
    }

    /// `transferStats` copies no colony state in any hook: what was read as a planet block is a
    /// shipyard block (read from the hooks, static). A planet replaced by a planet keeps its new
    /// class's state.
    #[test]
    fn transfer_stats_copies_no_colony_state_between_planets() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        let planet = |d: &mut UnitDef| d.planet_role = Some(sta_content::PlanetRole::Producer);
        for profile in [Fo4, FleetOps4, Fo3] {
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "planet", "", planet);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.colonies.set_row_for_test(source, Fixed::from_int(321));
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert_eq!(sim.planet_population(made), None, "{profile:?}");
        }
    }

    /// Rally test for `copy_rally`: the source and the result take class labels `from` and `to`
    /// and a build list; the source is given a rally and replaced. Answers the result's rally.
    fn rally_after_replace(profile: sta_content::Profile, odf: &str, from: &str, to: &str) -> Option<Target> {
        let at = Target::Point(Vec3::from_f32([500.0, 0.0, 250.0]));
        let (mut sim, _, old, new) = fixture_class_with(Some(profile), from, odf, |d| {
            d.build.list = vec![DefRef::new("replace_result")];
            if d.odf == "replace_result" {
                d.class = sta_content::ClassLabel::new(to);
            }
        });
        let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
        sim.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Rally { builders: vec![source], at }) }]);
        assert_eq!(sim.production.rally_for_test(source), Some(at), "{profile:?} {from}: the source's rally");
        let made = replace_now(&mut sim, source, new).expect("replaced");
        sim.production.rally_for_test(made)
    }

    /// Roots `transferStats`: when both objects are yards (class label `shipyard` or `starbase`)
    /// the new one takes the source's rally point; the other hooks, and Roots with the key off,
    /// leave it without one (read from the hooks and the executable, static).
    #[test]
    fn roots_transfer_stats_copies_a_yard_rally_point() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        let at = Target::Point(Vec3::from_f32([500.0, 0.0, 250.0]));
        for (profile, odf, from, to, kept) in [
            (Fo4, "", "starbase", "starbase", true),
            (Fo4, "", "shipyard", "starbase", true),
            (Fo4, "", "starbase", "shipyard", true),
            (Fo4, "transferStats = 0\n", "starbase", "starbase", false),
            (FleetOps4, "", "starbase", "starbase", false),
            (Fo3, "", "shipyard", "shipyard", false),
        ] {
            assert_eq!(rally_after_replace(profile, odf, from, to), kept.then_some(at), "{profile:?} {odf:?} {from} -> {to}");
        }
    }

    /// Roots `transferStats`: a trading station is not a yard, so it hands on no rally, even to
    /// another trading station or to a starbase (read from the executable, static).
    #[test]
    fn roots_transfer_stats_copies_no_rally_from_a_trading_station() {
        for to in ["trading_station", "starbase"] {
            assert_eq!(rally_after_replace(sta_content::Profile::Fo4, "", "trading_station", to), None, "-> {to}");
        }
    }

    /// Roots `transferStats`: a craft with a build list is not a yard (read from the
    /// executable, static).
    #[test]
    fn roots_transfer_stats_copies_no_rally_from_a_craft_builder() {
        for to in ["craft", "starbase"] {
            assert_eq!(rally_after_replace(sta_content::Profile::Fo4, "", "craft", to), None, "-> {to}");
        }
    }

    /// Roots `transferStats`: a yard replaced by a unit that is not a yard (a research station,
    /// a rig) gives it no rally (read from the executable, static).
    #[test]
    fn roots_transfer_stats_copies_no_rally_to_a_non_yard() {
        for to in ["research", "constructionrig"] {
            assert_eq!(rally_after_replace(sta_content::Profile::Fo4, "", "starbase", to), None, "-> {to}");
        }
    }

    /// Roots `transferStats`: a recrew the source has pending is pending on the new unit; the
    /// other hooks drop it (read from the hooks, static).
    #[test]
    fn roots_transfer_stats_keeps_a_pending_recrew() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, kept) in [(Fo4, true), (FleetOps4, false), (Fo3, false)] {
            let (mut sim, _, old, new) = fixture_class_with(Some(profile), "starbase", "", |d| {
                d.facility = Some(true);
                d.has_crew = Some(true);
                d.crew = Fixed::from_int(100);
                d.maximum_crew = Some(Fixed::from_int(100));
            });
            sim.economy.set_personnel(OWNER, Some(Fixed::from_int(1_000)), None);
            let source = sim.spawn_def(old, OWNER, Vec3::ZERO, HEADING).unwrap();
            sim.units.get_mut(source).unwrap().crew = Some([Fixed::from_int(50), Fixed::from_int(100)]);
            assert!(sim.order_recrew(OWNER, &[source], Some(true)), "{profile:?}: recrew ordered");
            let made = replace_now(&mut sim, source, new).expect("replaced");
            assert_eq!(sim.is_recrewing(made), kept, "{profile:?}");
        }
    }
}

#[cfg(test)]
#[path = "script_replace_tests.rs"]
mod script_replace_tests;

#[cfg(test)]
#[path = "preserve_status_tests.rs"]
mod preserve_status_tests;

#[cfg(test)]
#[path = "replace_carry_tests.rs"]
mod replace_carry_tests;

#[cfg(test)]
#[path = "replace_race_tests.rs"]
mod replace_race_tests;
