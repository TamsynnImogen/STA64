//! Nebula effects (SIM-75): what a nebula does to the craft inside it.
//!
//! Every rule here is read from the executable, static, and the same for
//! every profile, unless marked otherwise. The keys are the nebula definition's
//! ([`NebulaEffects`]), so a mod declares its own kinds of nebula (ADR 0004).
//!
//! **Who is inside.** The map is cut into square cells of [`CELL`] units in
//! the XZ plane, counted from the map's minimum corner. A craft is in a nebula
//! when the centre of its cell, at height 0, lies within the nebula's
//! `effectRadius` of the nebula's position (its height counts, the craft's
//! does not). A craft off the map is in none. Membership is taken once per
//! tick from the positions at the start of the tick.
//!
//! **Several nebulae.** Each kind (definition) that covers a craft acts once,
//! however many of its nebulae overlap there; different kinds all act, in
//! ascending content-key order. A nebula a mission moved keeps acting at its map
//! position; one it removed takes its effect away at its drawn position, which can
//! leave a kind acting where nothing is drawn (`regions::state`): a kind covers a
//! craft where the signed count of its covering nebulae is not zero. A nebula a script
//! built acts like one of the map ([`rules::a_built_nebula_acts`]). **Interim:** its effect
//! follows it when a script moves it, and routes do not reckon with it.
//!
//! **Effects, per tick, scaled by the tick's length.** Live craft and
//! stations:
//! - `damageValue`: a hit of `damageValue x dt` on the first shield pool. Under
//!   the casualty model (`crew_loss_on_hit`) it is the weapon hit path with the
//!   nebula's `damageThreshold`, `damageCrewModifier` and `damageHullModifier`
//!   as the crew law; otherwise shields, then hull. Each tick's hit is
//!   `(damageValue + damageVariance x U[-1, 1]) x dt`, one draw per kind and
//!   craft from the sim generator (`damageVariance` 2 when absent). Every
//!   profile: the Armada I and Armada II nebula routines run in the same order
//!   and draw from the same uniform generator. **Interim:** the hit is floored
//!   at 0 as a weapon hit's is; the originals pass a negative sum on unfloored
//!   (what it does there is not traced; only `damageVariance` above
//!   `damageValue` reaches it).
//! - `regenValue`: shield points per second, up to the maximum, not on a
//!   derelict.
//! - `repairValue`: system hit points per second on every damaged system, not
//!   on a derelict; per game also on a destroyed one
//!   ([`rules::repair_reaches_destroyed_systems`]).
//! - `disableShields`: the pools are held at 0. `disableWeapons`: the craft
//!   holds fire. `disableCrew`: life support is off (the casualty model's
//!   drain). `disableCloak`: an engaging or engaged cloak drops.
//!   Weapons, life support and sensors stay off for a second after the craft has left, where the
//!   game times them ([`rules::starts_disable_timer`]), and in the Armada II family a damaged one
//!   until it is whole; elsewhere they are on again the tick the craft is out. The shields come
//!   back at the strength they had on entry, after a delay, in the Armada II family ([`shields`]);
//!   Armada I recharges from 0. Freighters, and colony ships where the game has them, keep
//!   their weapons ([`rules::weapons_stay_on`]).
//! - Speed (craft only): a throttle fraction that starts at 1 and a cap that
//!   starts at the larger of impulse and warp speed. Each kind lowers the
//!   fraction to `craft_max_speed_fraction` and the cap to that fraction of
//!   impulse speed, for a kind with the key above 0 (measured on stock
//!   Armada II, single runs: impulse speed is that fraction of its value).
//!   Armada II family (every profile but Armada I): a kind without the
//!   fraction does not change speed, whatever `craft_speed_coefficient` and
//!   `craft_speed_limit` say. Grade: measured on stock Armada II 1.1, single
//!   runs (a coefficient far below the measured ones is not). Fleet
//!   Operations 3 and 4 and the Roots lineage take it by engine family (not
//!   measured); the Native profile follows it by STA64's own choice. **Interim, not measured:** warp speed under a fraction is
//!   scaled by it and bounded by the cap. **Interim, not measured:** Armada I
//!   (`Sta1Classic`) keeps the older coefficient rule: a kind without the
//!   fraction lowers the fraction to `craft_speed_coefficient` (0.5 when the
//!   key is absent) and the cap to `craft_speed_limit` when that is 0 or more.
//!   **Interim:** how the original's steering applies these is not
//!   established; here impulse and warp speed are both scaled by the fraction
//!   and bounded by the cap.
//!
//! **Hidden contents** (`hideContents`; read from the executable, static, on both
//! engines; measured on Armada I): a unit inside a hiding kind cannot be fired at
//! by a unit that is not itself inside a hiding kind. It is not picked
//! automatically and an ordered attack on it fires nothing (the order stays).
//! It is still seen: target choice, orders and the view keep it (measured: the
//! original's visibility mask keeps it). A unit inside fires out as usual when
//! its own weapons are on. A stock torpedo loses its target when the target
//! enters cover from an active shooter. Whether the original draws a hidden unit
//! for outside players is not measured; the client draws it.
//!
//! Shields after leaving, Armada II family: see [`shields`] (snapshot format 39).
//!
//! While `disableSensors` has the sensors off, the craft sees as far as its damaged scan radius.
//!
//! **`nebulaType` and the warnings** (Armada II family: every profile but Armada I, which has no
//! key and selects by name; read from the executable, static; not measured; Roots' engine runs
//! the same routines): a craft of a player entering a type 1 or 2 nebula gets the computer's entry
//! voice ([`SimEvent::NebulaEntered`]), once per entry. The craft's entry latch is set by a type 1
//! or 2 kind covering it and stays set while any kind covers it; it clears the tick no kind does.
//! So a craft that crosses from a nebula of another type straight into a type 1 or 2 one hears
//! it, and one that crosses from a type 1 or 2 nebula into a neighbouring one of any type without
//! leaving nebula cover does not. Membership is the craft's own cell, as for every other effect
//! here. A type 3 nebula ends the drones' damage over time on every craft in it, every tick. A
//! craft below its `percentNebulaWarn` (the engine's default when the class has none, per craft)
//! gets the warning voice ([`SimEvent::NebulaWarning`]) on every tick that its crew fraction is
//! under it (crew above 0) inside a nebula with `disableCrew`, and after each tick's hit of the
//! nebula's damage that is not zero when its shield fraction and its hull fraction are both under
//! it, also on the tick that hit destroys it. The client says both for the local player's own
//! craft only: neither event is `Global` in the stock events table. Type 4, the AI's refuge, is
//! read by the AI, not here (TODO.md).
//!
//! Not yet: `clearEffects`. A map without nebula effects takes
//! the early return: no draws, no change to its digests.

use std::sync::Arc;

use sta_content::{ContentDb, ContentKey, NebulaEffects, NebulaKind, Profile, Region};
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use crate::command::Subsystem;
use crate::event::SimEvent;
use crate::system_holds::SYSTEMS;
use crate::world::{Entity, EntityKind, NEUTRAL};
use crate::Sim;
use crate::regions::state::RegionStates;

pub(crate) mod rules;
pub(crate) mod shields;
pub(crate) use shields::{NebulaShields, NebulaShieldsRec};

/// Width of a containment cell, world units (read from the executable, static).
pub const CELL: i32 = 50;

/// One nebula of the map that has effects.
struct Field {
    key: ContentKey,
    centre: Vec3,
    radius: Fixed,
    /// +1, or -1 where a removed nebula left its drawn position (`regions::state`).
    sign: i32,
}

/// The kinds of `covering` (key and sign) whose signs do not sum to zero, ascending and unique.
fn signed_kinds(mut covering: Vec<(ContentKey, i32)>) -> Vec<ContentKey> {
    covering.sort_by_key(|c| c.0);
    covering.chunk_by(|a, b| a.0 == b.0).filter(|g| g.iter().map(|c| c.1).sum::<i32>() != 0).map(|g| g[0].0).collect()
}

/// The kinds of nebula each craft is in this tick: ascending ids, each with
/// its kinds' keys ascending and unique. Craft in none have no row.
#[derive(Debug, Default)]
pub(crate) struct Inside {
    rows: Vec<(EntityId, Vec<ContentKey>)>,
}

impl Inside {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.rows.binary_search_by_key(&id, |row| row.0).is_ok()
    }

    /// How many kinds (definitions) of nebula cover `id`.
    pub(crate) fn kinds(&self, id: EntityId) -> usize {
        self.rows.binary_search_by_key(&id, |row| row.0).map_or(0, |i| self.rows[i].1.len())
    }
}

/// Whether the cell of `p` is covered by a nebula at `centre` of `radius`.
/// `origin` is the map's minimum corner, `end` its maximum (none: unbounded).
pub(crate) fn covers(p: Vec3, origin: Vec3, end: Option<Vec3>, centre: Vec3, radius: Fixed) -> bool {
    cell_centre(p, origin, end).is_some_and(|(cx, cz)| covers_centre(cx, cz, centre, radius))
}

/// The centre (X, Z) of the cell of `p`, `None` off the map.
fn cell_centre(p: Vec3, origin: Vec3, end: Option<Vec3>) -> Option<(Fixed, Fixed)> {
    let cell = i64::from(CELL) << 32;
    let mid = |v: Fixed, lo: Fixed, hi: Option<Fixed>| -> Option<Fixed> {
        let off = (v - lo).to_bits();
        if hi.is_some() && off < 0 {
            return None;
        }
        let i = off.div_euclid(cell);
        if let Some(hi) = hi {
            // Cells start at the corner; the last may stick out past the far edge.
            let span = (hi - lo).to_bits();
            if span <= 0 || i * cell >= span {
                return None;
            }
        }
        Some(lo + Fixed::from_bits(i * cell + cell / 2))
    };
    Some((mid(p.x, origin.x, end.map(|e| e.x))?, mid(p.z, origin.z, end.map(|e| e.z))?))
}

/// Whether a cell centred on `(cx, cz)` at height 0 is covered by a nebula at `centre` of `radius`.
fn covers_centre(cx: Fixed, cz: Fixed, centre: Vec3, radius: Fixed) -> bool {
    let (dx, dy, dz) = (cx - centre.x, centre.y, cz - centre.z);
    if dx.abs() > radius || dy.abs() > radius || dz.abs() > radius {
        return false;
    }
    dx * dx + dy * dy + dz * dz <= radius * radius
}

/// The map's nebula regions that have effects, as moved and removed by a mission (`states`).
fn region_fields<'a>(db: &'a ContentDb, regions: &'a [Region], states: &'a RegionStates) -> impl Iterator<Item = Field> + 'a {
    states.contributions(regions).filter_map(move |(i, centre, radius, sign)| {
        let key = db.key(&regions[i as usize].odf)?;
        effects(db, key)?;
        Some(Field { key, centre, radius, sign })
    })
}

/// The [`FieldIndex`] of a map, kept from tick to tick (outside the digest and snapshots) while
/// the content, the map bounds and the regions it was built from stay the same.
pub(crate) struct FieldMemo {
    /// Held so that its address, which identifies it, cannot be reused by other content.
    content: Arc<ContentDb>,
    bounds: Option<(Vec3, Vec3)>,
    /// The nebula regions it was built from.
    regions: Vec<Region>,
    states: RegionStates,
    index: FieldIndex,
}

impl FieldMemo {
    fn new(db: Arc<ContentDb>, bounds: Option<(Vec3, Vec3)>, regions: &[Region], states: &RegionStates) -> FieldMemo {
        let fields = region_fields(&db, regions, states).collect();
        FieldMemo { index: FieldIndex::new(fields), content: db, bounds, regions: nebulae(regions).cloned().collect(), states: states.clone() }
    }

    /// Only the nebulae count: an asteroid field moving along a belt (#1482) changes the regions every tick.
    fn holds(&self, db: &Arc<ContentDb>, bounds: Option<(Vec3, Vec3)>, regions: &[Region], states: &RegionStates) -> bool {
        Arc::ptr_eq(&self.content, db) && self.bounds == bounds && nebulae(regions).eq(self.regions.iter()) && self.states == *states
    }
}

/// The nebula regions of `regions`, in map order.
fn nebulae(regions: &[Region]) -> impl Iterator<Item = &Region> {
    regions.iter().filter(|r| r.kind == sta_content::RegionKind::Nebula)
}

/// The nebulae with effects, bucketed in squares (XZ) by the square each one's bounds
/// `centre ± radius` touch, so a cell centre is tested only against the nebulae whose
/// bounds can hold it. [`covers_centre`] is the test either way: the buckets only skip
/// nebulae it would refuse. Coordinates beyond [`FieldIndex::SAFE`] (where the test's
/// differences could wrap) are tested against every nebula.
struct FieldIndex {
    fields: Vec<Field>,
    /// Fixed bits of the lower corner (X, Z) and the bucket side.
    origin: (i128, i128),
    side: i128,
    width: i128,
    height: i128,
    /// Per bucket, row-major, the indices into `fields` (ascending).
    buckets: Vec<Vec<u32>>,
    /// Some nebula lies beyond the safe range: every lookup tests them all.
    all: bool,
}

impl FieldIndex {
    /// Bits a coordinate or radius may reach for the buckets to be used.
    const SAFE: i128 = 1 << 60;
    /// The most buckets a side has.
    const SIDE: i128 = 64;

    fn new(fields: Vec<Field>) -> FieldIndex {
        let bounds = |f: &Field| {
            let (x, z, r) = (f.centre.x.to_bits() as i128, f.centre.z.to_bits() as i128, f.radius.to_bits() as i128);
            (x - r, z - r, x + r, z + r)
        };
        let all = fields.iter().any(|f| {
            let (x0, z0, x1, z1) = bounds(f);
            [x0, z0, x1, z1].iter().any(|v| v.abs() > Self::SAFE)
        });
        let mut index = FieldIndex { fields, origin: (0, 0), side: 1, width: 0, height: 0, buckets: Vec::new(), all };
        let spans: Vec<_> = index.fields.iter().map(bounds).filter(|(x0, z0, x1, z1)| x0 <= x1 && z0 <= z1).collect();
        if all || spans.is_empty() {
            return index;
        }
        let lo = spans.iter().fold((i128::MAX, i128::MAX), |a, s| (a.0.min(s.0), a.1.min(s.1)));
        let hi = spans.iter().fold((i128::MIN, i128::MIN), |a, s| (a.0.max(s.2), a.1.max(s.3)));
        let side = ((hi.0 - lo.0).max(hi.1 - lo.1) / Self::SIDE + 1).max(1);
        index.origin = lo;
        index.side = side;
        index.width = (hi.0 - lo.0) / side + 1;
        index.height = (hi.1 - lo.1) / side + 1;
        index.buckets = vec![Vec::new(); (index.width * index.height) as usize];
        for (n, f) in index.fields.iter().enumerate() {
            let (x0, z0, x1, z1) = bounds(f);
            if x0 > x1 || z0 > z1 {
                continue;
            }
            for j in (z0 - lo.1) / side..=(z1 - lo.1) / side {
                for i in (x0 - lo.0) / side..=(x1 - lo.0) / side {
                    index.buckets[(j * index.width + i) as usize].push(n as u32);
                }
            }
        }
        index
    }

    /// The keys and signs of the nebulae covering the cell centred on `(cx, cz)`, in field order.
    fn covering(&self, cx: Fixed, cz: Fixed, out: &mut Vec<(ContentKey, i32)>) {
        let (x, z) = (cx.to_bits() as i128, cz.to_bits() as i128);
        if self.all || x.abs() > Self::SAFE || z.abs() > Self::SAFE {
            out.extend(self.fields.iter().filter(|f| covers_centre(cx, cz, f.centre, f.radius)).map(|f| (f.key, f.sign)));
            return;
        }
        let (i, j) = ((x - self.origin.0).div_euclid(self.side), (z - self.origin.1).div_euclid(self.side));
        if i < 0 || j < 0 || i >= self.width || j >= self.height {
            return;
        }
        for &n in &self.buckets[(j * self.width + i) as usize] {
            let f = &self.fields[n as usize];
            if covers_centre(cx, cz, f.centre, f.radius) {
                out.push((f.key, f.sign));
            }
        }
    }
}

/// Tick length in seconds.
fn dt() -> Fixed {
    Fixed::ONE / Fixed::from_int(TICK_HZ as i32)
}

/// Speed caps of a craft: `(impulse, warp)` under the kinds `keys`, or `None`
/// when they leave it as it is.
fn speed_caps(db: &ContentDb, u: &Entity, keys: &[ContentKey]) -> Option<(Fixed, Fixed)> {
    let (impulse, warp) = (u.stats.max_speed, u.stats.warp_speed);
    let (new_impulse, new_warp) = capped_speeds(db.profile(), impulse, warp, keys.iter().filter_map(|k| effects(db, *k)));
    (new_impulse < impulse || new_warp < warp).then_some((new_impulse.min(impulse), new_warp.min(warp)))
}

/// A craft's `(impulse, warp)` speeds inside the nebula kinds `kinds`, from its own `impulse` and
/// `warp`: what [`Sim::nebula_speed_caps`] flies, and what the route planner costs a nebula by
/// (`nav`). Never above the craft's own speeds.
pub(crate) fn capped_speeds<'a>(profile: Profile, impulse: Fixed, warp: Fixed, kinds: impl Iterator<Item = &'a NebulaEffects>) -> (Fixed, Fixed) {
    let mut fraction = Fixed::ONE;
    let mut cap = impulse.max(warp);
    // Interim, not measured: Armada I keeps the coefficient rule; the Armada
    // II family ignores the coefficient and the limit (measured on stock
    // Armada II 1.1 only; the other family profiles by engine family, Native by choice).
    let coefficient_rule = profile == Profile::Sta1Classic;
    for e in kinds {
        match e.max_speed_fraction {
            Some(f) => {
                cap = cap.min(impulse * f);
                fraction = fraction.min(f);
            }
            None if coefficient_rule => {
                fraction = fraction.min(e.speed_coefficient);
                if let Some(limit) = e.speed_limit {
                    cap = cap.min(limit);
                }
            }
            None => {}
        }
    }
    let floor = crate::speed_override::HELD_SPEED;
    let new_impulse = (impulse * fraction).min(cap).max(floor);
    let new_warp = (warp * fraction).min(cap).max(Fixed::ZERO);
    (new_impulse.min(impulse), new_warp.min(warp))
}

fn effects(db: &ContentDb, key: ContentKey) -> Option<&NebulaEffects> {
    db.unit(key)?.nebula_effects.as_ref()
}

/// `percentNebulaWarn` when the class has none (read from the executable, static).
fn default_warn() -> Fixed {
    Fixed::from_f64(0.3f32 as f64)
}

/// `now / max`, 0 for a maximum under 0.01 (the original's `GetShields` and health ratio).
fn fraction(now: Fixed, max: Fixed) -> Fixed {
    if max < Fixed::from_f64(0.01) { Fixed::ZERO } else { now / max }
}

/// Craft and finished stations alive: the units a nebula acts on.
fn affected(u: &Entity) -> bool {
    matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO && !u.is_unfinished()
}

/// What the tick's mid-step effects leave for later steps.
#[derive(Debug, Default)]
pub(crate) struct Holds {
    /// Craft that hold fire this tick, ascending.
    pub held: Vec<EntityId>,
    /// Units whose life support is off this tick, ascending.
    pub life_support_off: Vec<EntityId>,
}

impl Sim {
    fn nebula_fields<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = Field> + 'a {
        region_fields(db, &self.regions, &self.region_states).chain(self.unit_fields(db))
    }

    /// The nebulae that are units: a special weapon's and those a script or a replacement made.
    fn unit_fields<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = Field> + 'a {
        self.generated_fields(db).chain(self.standing_fields(db))
    }

    /// The nebula units no special weapon made ([`rules::a_built_nebula_acts`]), at their class's `effectRadius`.
    fn standing_fields<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = Field> + 'a {
        let acts = rules::a_built_nebula_acts(db.profile());
        self.units.iter().filter(move |u| acts && u.kind == EntityKind::Prop).filter_map(move |u| {
            effects(db, u.def)?;
            let radius = db.unit(u.def)?.special_hazard?.radius;
            (!self.specials.made_by_field_weapon(u.id)).then_some(Field { key: u.def, centre: u.pos, radius, sign: 1 })
        })
    }

    /// The nebulae special weapons have raised this tick.
    fn generated_fields<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = Field> + 'a {
        self.specials.generated_nebulae(db, &self.units, self.clock).filter_map(move |(key, centre, radius)| {
            effects(db, key)?;
            (radius > Fixed::ZERO).then_some(Field { key, centre, radius, sign: 1 })
        })
    }

    pub(crate) fn in_nebula_at(&self, at: Vec3) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        let (origin, end) = self.bounds.map_or((Vec3::ZERO, None), |(lo, hi)| (lo, Some(hi)));
        let covering = self.nebula_fields(db).filter(|f| covers(at, origin, end, f.centre, f.radius)).map(|f| (f.key, f.sign)).collect();
        !signed_kinds(covering).is_empty()
    }

    /// Whether a nebula over `at` does damage or switches shields off.
    pub(crate) fn harmful_nebula_at(&self, at: Vec3) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        let (origin, end) = self.bounds.map_or((Vec3::ZERO, None), |(lo, hi)| (lo, Some(hi)));
        let covering = self.nebula_fields(db).filter(|f| covers(at, origin, end, f.centre, f.radius)).map(|f| (f.key, f.sign)).collect();
        signed_kinds(covering).into_iter().filter_map(|key| effects(db, key)).any(|e| e.damage != Fixed::ZERO || e.disable_shields)
    }

    /// Who is in which kind of nebula, from the current positions.
    pub(crate) fn nebula_contents(&mut self) -> Inside {
        let Some(db) = self.content.clone() else { return Inside::default() };
        let memo = self.nebula_field_memo(&db);
        self.nav.nebula_fields = Some(Arc::clone(&memo));
        self.contents_of(&db, &memo)
    }

    /// The units inside a hiding nebula, from the current positions: for the view, which a loaded
    /// game must show as the saved one did.
    pub(crate) fn nebula_hidden_now(&self) -> Vec<EntityId> {
        let Some(db) = self.content.as_ref() else { return Vec::new() };
        self.nebula_hidden(&self.contents_of(db, &self.nebula_field_memo(db)))
    }

    /// The map's nebula fields, the kept ones while they still hold.
    fn nebula_field_memo(&self, db: &Arc<ContentDb>) -> Arc<FieldMemo> {
        match &self.nav.nebula_fields {
            Some(m) if m.holds(db, self.bounds, &self.regions, &self.region_states) => Arc::clone(m),
            _ => Arc::new(FieldMemo::new(Arc::clone(db), self.bounds, &self.regions, &self.region_states)),
        }
    }

    fn contents_of(&self, db: &ContentDb, memo: &FieldMemo) -> Inside {
        let index = &memo.index;
        let generated: Vec<Field> = self.unit_fields(db).collect();
        if index.fields.is_empty() && generated.is_empty() {
            return Inside::default();
        }
        let (origin, end) = match self.bounds {
            Some((lo, hi)) => (lo, Some(hi)),
            None => (Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO }, None),
        };
        let mut rows = Vec::new();
        for u in self.units.iter().filter(|u| affected(u)) {
            let Some((cx, cz)) = cell_centre(u.pos, origin, end) else { continue };
            let mut covering = Vec::new();
            index.covering(cx, cz, &mut covering);
            covering.extend(generated.iter().filter(|f| covers_centre(cx, cz, f.centre, f.radius)).map(|f| (f.key, f.sign)));
            let keys = signed_kinds(covering);
            if !keys.is_empty() {
                rows.push((u.id, keys));
            }
        }
        Inside { rows }
    }

    /// The Armada II family's nebula effect routine returns at once for a phased craft (a phase
    /// device, or a Fleet Operations cloak with `phaseCloak`, only while fully cloaked): it takes
    /// no system disable, `disableCloak`, damage, regeneration, repair, speed cap or voice (read
    /// from the executables and the hook DLLs, static; unchanged in Roots). What the nebula hides
    /// is the sensors' rule, not the effect routine's, and stays.
    pub(crate) fn nebula_effects_skip_phased(&self, mut inside: Inside) -> Inside {
        let Some(db) = self.content.as_deref() else { return inside };
        let passes_over_phased = match db.profile() {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
            // Not traced.
            Profile::Sta1Classic => false,
            // Ours, not chosen.
            Profile::Native => false,
        };
        if !passes_over_phased || self.specials.cloak_is_empty() {
            return inside;
        }
        inside.rows.retain(|(id, _)| !self.units.get(*id).is_some_and(|u| self.specials.phased(db, u)));
        inside
    }

    /// Before the movement: start or renew the disable timers of the systems this tick's nebulae
    /// switch off, and keep every damaged system under such a timer off until it is whole.
    pub(crate) fn hold_nebula_systems(&mut self, inside: &Inside) {
        let Some(db) = self.content.clone() else { return };
        for (id, kinds) in &inside.rows {
            let Some(def) = self.units.get(*id).and_then(|u| db.unit(u.def)) else { continue };
            for &kind in kinds {
                let Some(e) = effects(&db, kind) else { continue };
                for sub in SYSTEMS {
                    let spared = sub == Subsystem::Weapons && rules::weapons_stay_on(db.profile(), def);
                    if !spared && rules::starts_disable_timer(&db, e, sub) {
                        self.specials.hold_nebula_system(*id, sub, kind, self.clock);
                    }
                }
            }
        }
        if !rules::back_only_when_whole(db.profile()) {
            return;
        }
        let timed: Vec<(EntityId, Subsystem)> = self.specials.nebula_disables(&db, self.clock).collect();
        for (id, sub) in timed {
            let n = crate::combat::damage::system(sub);
            // Whole is the maximum a script may have written, not the class's points: a craft with nothing damaged may be
            // short of one written past them. A system its class gives no points could never be mended and stays on.
            let row = self.subsystems.get(id).unwrap_or_default();
            let has_points = self.system_points(id, n).is_some_and(|[_, _, full]| full > Fixed::ZERO);
            if has_points && self.unmended(id, n, &row) && !self.system_switched_off(id, n) {
                self.set_system_switch(id, n, true);
                self.mark_returning(id, n);
            }
        }
    }

    /// The units inside a kind with `hideContents` this tick, ascending.
    pub(crate) fn nebula_hidden(&self, inside: &Inside) -> Vec<EntityId> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        inside
            .rows
            .iter()
            .filter(|(_, keys)| keys.iter().filter_map(|k| effects(db, *k)).any(|e| e.hide_contents))
            .map(|(id, _)| *id)
            .collect()
    }

    /// `(craft, impulse cap, warp cap)` ascending, for the movement step.
    pub(crate) fn nebula_speed_caps(&self, inside: &Inside) -> Vec<(EntityId, (Fixed, Fixed))> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        inside
            .rows
            .iter()
            .filter_map(|(id, keys)| {
                let u = self.units.get(*id).filter(|u| u.kind == EntityKind::Craft)?;
                speed_caps(db, u, keys).map(|c| (*id, c))
            })
            .collect()
    }

    /// Whether the Armada II family's nebula rules (`nebulaType`, `percentNebulaWarn`) apply.
    fn nebula_types_read(db: &ContentDb) -> bool {
        db.profile() != Profile::Sta1Classic
    }

    /// The Armada II family's rules of `nebulaType` and the entry and crew warnings, once per
    /// tick before the nebula's damage (see the module docs).
    pub(crate) fn nebula_voices(&mut self, db: &ContentDb, inside: &Inside) {
        if !Self::nebula_types_read(db) {
            return;
        }
        let latched = std::mem::take(&mut self.nav.nebula_latch);
        let mut latch = Vec::new();
        for (id, keys) in &inside.rows {
            let kinds: Vec<&NebulaEffects> = keys.iter().filter_map(|k| effects(db, *k)).collect();
            if kinds.iter().any(|e| e.role() == NebulaKind::Hiding) {
                self.specials.a2.end_timed_damage(*id);
            }
            // Set by a dangerous kind, kept by any kind: rows are in id order, so `latch` is too.
            let was = latched.binary_search(id).is_ok();
            let danger = kinds.iter().any(|e| e.role() == NebulaKind::Danger);
            if was || danger {
                latch.push(*id);
            }
            let Some(u) = self.units.get(*id).filter(|u| affected(u)) else { continue };
            if u.owner == NEUTRAL {
                continue;
            }
            if !was && danger {
                self.events.push(SimEvent::NebulaEntered { id: *id });
            }
            let warn = db.unit(u.def).and_then(|d| d.stats.percent_nebula_warn).unwrap_or_else(default_warn);
            let low_crew = u.crew.is_some_and(|[now, max]| now > Fixed::ZERO && now < warn * max);
            if low_crew && kinds.iter().any(|e| e.disable_crew) {
                self.events.push(SimEvent::NebulaWarning { id: *id });
            }
        }
        self.nav.nebula_latch = latch;
    }

    /// After shield recharge, before the weapons: regeneration, repair, held
    /// shields and dropped cloaks; returns the holds for the later steps.
    pub(crate) fn nebula_systems(&mut self, db: &ContentDb, inside: &Inside) -> Holds {
        let mut holds = Holds::default();
        let mut decloak = Vec::new();
        for (id, keys) in &inside.rows {
            let id = *id;
            let Some(def) = self.units.get(id).filter(|u| affected(u)).and_then(|u| db.unit(u.def)) else { continue };
            let derelict = self.subsystems.get(id).is_some_and(|r| r.derelict);
            let mut shields_off = false;
            for e in keys.iter().filter_map(|k| effects(db, *k)) {
                if e.regen > Fixed::ZERO && !derelict
                    && let Some(u) = self.units.get_mut(id)
                {
                    let gain = e.regen * dt();
                    let caps = u.shields.caps();
                    let pools = if u.shields.directional { 4 } else { 1 };
                    for (pool, (now, cap)) in u.shields.now[..pools].iter_mut().zip(caps).enumerate() {
                        if *now < cap && (self.zero_shield_holds.until(id, pool) <= self.clock || *now > Fixed::ZERO) {
                            *now = (*now + gain).min(cap);
                        }
                    }
                }
                if e.repair > Fixed::ZERO && !derelict {
                    let row = self.subsystems.get(id).unwrap_or_default();
                    let mends_destroyed = rules::repair_reaches_destroyed_systems(db.profile());
                    for n in 0..5 {
                        let hp = def.system_hit_points[n].to_bits();
                        if self.unmended(id, n, &row) && (mends_destroyed || row.damage[n] < hp) && !self.repair_waits(db, id, n) {
                            self.yard_repair_system(id, n, e.repair * dt());
                        }
                    }
                }
                if e.clear_effects {
                    self.clear_special_effects(db, id);
                }
                shields_off |= e.disable_shields;
                if e.disable_weapons && !rules::weapons_stay_on(db.profile(), def) {
                    holds.held.push(id);
                }
                if e.disable_crew {
                    holds.life_support_off.push(id);
                }
                if e.disable_cloak {
                    decloak.push(id);
                }
            }
            if shields_off && let Some(u) = self.units.get_mut(id) {
                u.shields.now = [Fixed::ZERO; 4];
                // Armada I's single pool (held in the hull) reads zero inside (measured).
                if crate::combat::damage::a1_health(u, def, db) {
                    u.hull[0] = crate::combat::casualty::A1_HEALTH_ZERO;
                }
            }
        }
        holds.held.dedup();
        holds.life_support_off.dedup();
        self.specials.force_decloak(&mut self.units, db, &mut self.events, decloak);
        holds
    }

    /// With the tick's hits: the damage of damaging nebulae. Returns the units
    /// it killed, in id order (no killer).
    pub(crate) fn nebula_damage(&mut self, db: &ContentDb, inside: &Inside) -> Vec<(EntityId, Option<EntityId>)> {
        let upgrades = crate::ship_upgrades::ShipUpgrades::collect(db, &self.units);
        let warns = Self::nebula_types_read(db);
        let mut killed = Vec::new();
        for (id, keys) in &inside.rows {
            for e in keys.iter().filter_map(|k| effects(db, *k)) {
                // Any non-zero value deals damage, a negative one too (read from the executable,
                // static); each draw is floored at zero here (with no variance
                // [`varied`](crate::combat::casualty::varied) returns the value as it is).
                if e.damage == Fixed::ZERO {
                    continue;
                }
                // An invincible object takes none of it (the damage allocation it would go through
                // returns at once; inferred, the nebula's own call was not traced).
                let Some(t) = self.units.get_mut(*id)
                    .filter(|t| affected(t) && !self.specials.invincible(Some(db), t, self.clock)) else { break };
                let Some(def) = db.unit(t.def) else { break };
                let d = crate::combat::casualty::varied(e.damage, e.damage_variance, &mut self.rng).max(Fixed::ZERO) * dt();
                let d = self.subsystems.difficulty_scaled(t.owner, t.kind, d);
                let wanted = if db.unit_features(def).crew_loss_on_hit {
                    let mut ctx = crate::combat::casualty::Ctx { upgrades: &upgrades, subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
                    crate::combat::casualty::after_variance(t, def, db, &mut ctx, 0, d, e.crew_loss).1
                } else {
                    let taken = d.min(t.shields.now[0]);
                    t.shields.now[0] = t.shields.now[0] - taken;
                    d - taken
                };
                crate::combat::damage::lose_hull(t, wanted, crate::combat::rules::CannotDieRules::of(db.profile()));
                if t.hull[0] <= Fixed::ZERO {
                    killed.push((*id, None));
                }
                // The original tests the hit's own amount (not what got through), and also on the
                // tick it destroys the craft. `d` is floored at 0 by the draw, so not zero is above zero.
                if warns && t.owner != NEUTRAL && d > Fixed::ZERO {
                    let warn = def.stats.percent_nebula_warn.unwrap_or_else(default_warn);
                    if fraction(t.shields.now[0], t.shields.caps()[0]) < warn && fraction(t.hull[0], t.hull[1]) < warn {
                        self.events.push(SimEvent::NebulaWarning { id: *id });
                    }
                }
            }
        }
        killed
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub(crate) mod shield_tests;

#[cfg(test)]
mod region_state_tests;

#[cfg(test)]
mod voice_tests;
