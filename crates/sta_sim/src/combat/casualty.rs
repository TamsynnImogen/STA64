//! Crew casualties as the original computes them (SIM-39).
//!
//! Only for weapons whose resolved features have `crew_loss_on_hit` (stock
//! Armada II rules, every Armada II family profile). Evidence grades: **S** read
//! from the executable (static), **M** measured on stock Armada II, **D** read
//! from data, **N** not measured. The Armada II routines are the same code in
//! every Armada II family executable (S), and `FleetOpsHook.dll` (FO 3.2.7,
//! Roots, FO 4.0, Classic inside Roots) patches nothing on this path (S), so
//! the profiles differ only by the data keys read here: FO and Roots data
//! carry no `shieldProtection` and set `SHIELD_DAMAGE_PROTECTION` to 1, so no
//! damage bleeds through the shields and the shield crew law never fires (D);
//! `hullCrewModifier` is 0 on almost all their ordnance, but a crew-location
//! roll still kills `min(H, 1)` crew, and system hit points, system-death crew
//! loss, `damageVariance` and the life-support drain act as in every profile.
//! Not run: that Classic inside Roots hits like stock (N). Armada I's single
//! health pool uses its own bounded hit path below.
//!
//! One hit, in the order the engine does it (S, with M where noted):
//!
//! 1. `D = damageBase +- damageVariance` (uniform; one draw from the sim's
//!    stream when the ordnance has a variance).
//! 2. `abs = shieldProtection` (unit key, else `SHIELD_DAMAGE_PROTECTION`,
//!    else 1), adjusted by the team shield absorption upgrade
//!    (`abs = 1 - (1 - p) / upgrade`). `S = D x abs` is the shield
//!    part, `H = D - S` bleeds through to the location roll (M: 20 percent).
//! 3. Shield crew law, only while the struck pool holds shields, the ordnance
//!    has `damageThreshold > 0` and `abs < 1`, with `e = S - threshold > 0`:
//!    `loss = shieldCrewModifier x crew x e / 100 + min(e, 1)` on the unit's
//!    **current** crew, or with `saneCrewLossMethod` and crew above 100
//!    `shieldCrewModifier x e + min(e, 1)`; capped at `e` (M, both branches).
//! 4. Shields lose `S`; what they could not hold is added to `H` (M).
//! 5. `H` goes to one rolled location (S): hull, crew or one of five systems.
//!    Hull: damage. Crew: `hullCrewModifier x crew x H / 100 + min(H, 1)` and
//!    no hull damage (M). A system: its hit points fall by `H` and the hull
//!    takes nothing until it dies; on death the overflow goes to the hull and
//!    the crew loses `<system>CrewLoss x crew / 100 + 1` (M).
//!
//! Location roll (S, [`locate_with`]): weights from the unit's `*HitPercent`,
//! `crewHitPercent` and `hullHitPercent` (absent: a full share), in the order
//! engines, life support, weapons, shield generator, sensors, crew, else hull.
//! Without the facing blend a destroyed or switched-off system weighs 0 (in the
//! Armada II family a system a script switched on at zero hit points weighs), the crew
//! weighs while the unit has a crew maximum, and the weights are scaled to the
//! whole roll (the crew's cut to a whole number). A system under a timed
//! switch-off that still has hit points keeps its weight. A unit with no system
//! or crew weight has only hull and draws nothing. A system with no hit points is
//! not a target. The roll is a whole-number percentile.
//!
//! When the location is rolled (S): when the ordnance is made, not when it lands
//! ([`roll_at_fire`]). A craft's shot at a craft or station carries the location
//! to its hit, and the shot is aimed at that location's `*TargetHardpoints`
//! node (`sta_content::target_hardpoints`). Ordnance with no shooting craft
//! (and every hit that carries no location) rolls when it lands.
//!
//! Facing blend (S, [`facing_shares`]): with `cfgFACING_WEIGHT` above 0 and a
//! shooting craft, each aim node n of the five system lists (and, in the Fleet
//! Operations profiles, of the hull location's list, `criticalTargetHardpoints`;
//! never the crew location's list, an engine bug every Armada II family game
//! keeps) weighs `1 / (cfgFACING_CONSTANT + d_n - d_min)`, where `d_n` is the
//! distance from the shooter's firing node to n cut to a whole number and `d_min`
//! the smallest distance (not cut). A location's share is its nodes' weight over
//! all; its weight becomes `cfgFACING_WEIGHT x share x 100 + (1 -
//! cfgFACING_WEIGHT) x percentage`, from the authored percentages with no rescale.
//! Then each system out of action hands its whole blended weight in equal parts to
//! the hull, every working system and the crew (when the unit has crew now), and
//! on a unit with no crew now the crew's blended weight goes the same way over the
//! hull and the working systems. With no aim nodes at all the facing part is the
//! hull's (it is what the roll leaves).
//!
//! The model is on per weapon (`apply`) and per unit (`step`) by the same
//! feature bit; per-definition overrides that disagree are not supported.
//! Systems killed in combat stay off until the unit is derelict-and-recrewed
//! (a bench `Heal` mends the points, not the switches).
//!
//! A shockwave blast's frame (S, both engine families) goes through the same steps with the
//! shockwave ODF's own crew keys and a location rolled when it lands ([`blast_hit`]; Armada I:
//! [`armada_one_hit`]); its damage is already varied by the blast.
//!
//! Per tick, while life support is switched off or dead: `lifeSupportLoss x
//! team modifier x crew x dt / 100 + dt` crew, when the adjusted rate is
//! positive. The flat loss of one per second is independent of research.
//!
//! Derelict latch (S): after every crew change a unit with max crew above 0
//! and crew under 1 either gains 10 (flagged immortal by script and not
//! `ButItCanBeDerelicted`) or latches: crew 0, every system off, shields 0,
//! and no further crew loss. Crew at 1 or more clears the latch. Timed
//! takeover (destroyed) and the derelict owner/boarding rules are not here.
//! Armada I runs the same latch on a crew write and on a boarding loss (its
//! `CheckDerelict`, S; M on the original), with its single health pool emptied
//! in place of the shields ([`a1_empty_health`]).

use sta_content::{ContentDb, Profile, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, TICK_HZ};

use super::damage::{SubsystemRow, Subsystems};
use crate::command::Subsystem;
use crate::switches::SwitchTable;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity};
use crate::Rng;

/// What a hit may change besides the entities.
pub(crate) struct Ctx<'a> {
    pub upgrades: &'a crate::ship_upgrades::ShipUpgrades,
    pub subsystems: &'a mut Subsystems,
    pub rng: &'a mut Rng,
    pub switches: &'a SwitchTable,
    /// Planet population rows (SIM-30): a hit's hull damage on one costs people.
    pub colonies: &'a mut crate::colony::Colonies,
    /// The special weapons' timed disables and the clock they run on (`None` in tests that
    /// set none).
    pub timed: Option<(&'a crate::specials::Specials, sta_core::Tick)>,
}

/// The Armada II family: bit `n` set when system `n` of `id`, switched on at zero hit points,
/// weighs in the location roll. A timed disable takes a system offline in the original, so a
/// system it holds weighs nothing at zero hit points (read from the executable, static); with
/// `timed` `None` no hold is looked at (a mine's aim roll, see
/// `docs/todo/mission-roots-engines-final.md`). Other profiles: none weighs.
pub(crate) fn zero_weighs(db: &ContentDb, timed: Option<(&crate::specials::Specials, sta_core::Tick)>, id: EntityId) -> u8 {
    let one_at_zero_weighs = match db.profile() {
        // Read from the executables, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // It rolls its own locations (`a1_locate`).
        Profile::Sta1Classic => false,
        // Ours.
        Profile::Native => false,
    };
    if !one_at_zero_weighs {
        return 0;
    }
    (0..5).filter(|&n| !timed.is_some_and(|(s, now)| match n {
        ENGINES => s.engines_held(id, now),
        2 => s.shields_held(id, now),
        _ => s.a2_held(id, [Subsystem::Engines, Subsystem::Weapons, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors][n], now),
    })).fold(0, |bits, n| bits | 1 << n)
}

/// System indices follow `UnitDef::system_hit_points`.
const ENGINES: usize = 0;
const WEAPONS: usize = 1;
const LIFE_SUPPORT: usize = 3;
/// The engine's roll order: engines, life support, weapons, shield generator, sensors.
const ROLL_ORDER: [usize; 5] = [ENGINES, LIFE_SUPPORT, WEAPONS, 2, 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    System(usize),
    Crew,
    Hull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum A1Location {
    System(usize),
    Hull,
    Critical,
}

/// Saturating `a x b` for non-negative quantities.
fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(0, i128::from(i64::MAX)) as i64)
}

/// `rate x base / 100`.
fn percent_of(rate: Fixed, base: Fixed) -> Fixed {
    Fixed::from_bits(mul(rate, base).to_bits() / 100)
}

/// No hit points left, or (Armada I) destroyed and not whole again yet. A system the class gives
/// no hit points in the Armada II family ([`UnitDef::systems_absent`]) is dead for good: no
/// re-enable brings back a system whose maximum is zero (read from the executable, static).
fn system_dead(def: &UnitDef, row: &SubsystemRow, n: usize) -> bool {
    let hp = def.system_hit_points[n];
    def.systems_absent & (1 << n) != 0 || hp > Fixed::ZERO && (row.damage[n] >= hp.to_bits() || row.destroyed(n))
}

/// The Armada II family: system `n` is on at zero hit points (a script switched on a system a
/// hit destroyed). It still weighs in the location roll and its next hit takes it out again with
/// its crew loss, as the engine weighs every online system whatever its hit points (read from the
/// executable, static), unless a timed disable holds it ([`zero_weighs`]). Elsewhere such a
/// system counts as dead.
fn online_at_zero(t: &Entity, def: &UnitDef, row: &SubsystemRow, n: usize, weighs: u8) -> bool {
    weighs & (1 << n) != 0 && def.system_hit_points[n] > Fixed::ZERO && !row.destroyed(n) && !system_off(t, row, n) && row.damage[n] >= def.system_hit_points[n].to_bits()
}

fn system_off(t: &Entity, row: &SubsystemRow, n: usize) -> bool {
    match n {
        ENGINES => t.flags.contains(UnitFlags::ENGINES_OFF),
        WEAPONS => t.flags.contains(UnitFlags::WEAPONS_OFF),
        _ => row.off & (1 << n) != 0,
    }
}

fn set_off(t: &mut Entity, ctx: &mut Ctx, n: usize) {
    match n {
        ENGINES => t.flags = t.flags.with(UnitFlags::ENGINES_OFF, true),
        WEAPONS => t.flags = t.flags.with(UnitFlags::WEAPONS_OFF, true),
        _ => ctx.subsystems.edit(t.id, |r| r.off |= 1 << n),
    }
}

/// `D +- variance`, uniform, never below 0. No draw without a variance.
pub(crate) fn varied(damage: Fixed, variance: Fixed, rng: &mut Rng) -> Fixed {
    if variance <= Fixed::ZERO {
        return damage;
    }
    let r = (rng.next_u64() % 2001) as i64 - 1000;
    let frac = Fixed::from_bits((r << 32) / 1000);
    (damage + variance * frac).max(Fixed::ZERO)
}

/// Where the part of a hit that reached the hull goes.
fn locate(t: &Entity, def: &UnitDef, row: &SubsystemRow, weighs: u8, rng: &mut Rng) -> Spot {
    locate_with(t, def, row, None, weighs, || rng.next_u64())
}

/// The facing part of a location roll: `cfgFACING_WEIGHT` and each location's share in
/// [`AimLocation::index`] order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facing {
    pub weight: Fixed,
    pub shares: [Fixed; 7],
}

/// Each location's facing share for a shot from `firing` (world space) at `t`, whose aim
/// nodes are `hit` (scaled model space). All zero when the unit has no aim nodes.
pub(crate) fn facing_shares(firing: sta_core::Vec3, t: &Entity, hit: &sta_content::target_hardpoints::HitHardpoints, constant: Fixed) -> [Fixed; 7] {
    use super::ordnance_motion::{difference, length};
    // The crew location's list never takes part: the engine adds it only when it is empty
    // (an inverted test, static executable; kept by every Armada II family game).
    const BLENDED: [usize; 6] = [0, 1, 2, 3, 4, 6];
    let mut nodes = Vec::new();
    for k in BLENDED {
        for &local in &hit.locations[k] {
            let offset = crate::kinematics::attitude::body_offset(t, local);
            let at = sta_core::Vec3 { x: t.pos.x + offset.x, y: t.pos.y + offset.y, z: t.pos.z + offset.z };
            nodes.push((k, length(difference(at, firing))));
        }
    }
    let mut shares = [Fixed::ZERO; 7];
    let Some(nearest) = nodes.iter().map(|&(_, d)| d).min() else { return shares };
    // A falloff the data makes zero or negative would divide by zero; the smallest step stands in.
    let weights: Vec<(usize, Fixed)> = nodes.iter().map(|&(k, d)| {
        let whole = Fixed::from_int((d.to_bits() >> 32).min(i64::from(i32::MAX)) as i32);
        (k, Fixed::ONE / (constant + whole - nearest).max(Fixed::from_bits(1 << 16)))
    }).collect();
    let total = weights.iter().fold(Fixed::ZERO, |sum, &(_, w)| sum + w);
    if total > Fixed::ZERO {
        for (k, w) in weights {
            shares[k] = shares[k] + w / total;
        }
    }
    shares
}

/// The index of the node of `nodes` (scaled model space on `unit`) nearest `from` (world
/// space); the first listed wins ties. `None`: no nodes.
fn nearest_node(nodes: &[sta_core::Vec3], unit: &Entity, from: sta_core::Vec3) -> Option<usize> {
    nodes.iter().enumerate().map(|(i, &local)| (super::fire_node::distance_sq(super::fire_node::on_unit(unit, local), from), i)).min().map(|(_, i)| i)
}

/// The aim node of a shot whose hit was rolled to `location` on `t`: the index of that
/// location's listed node nearest `from` (the shooter's firing node, or with no shooter the
/// target's centre), the first listed winning ties; `None` when the list is empty (the model
/// root). Chosen once, when the shot is made (read from the executable, static).
pub(crate) fn aim_node(def: &UnitDef, location: sta_content::target_hardpoints::AimLocation, t: &Entity, from: sta_core::Vec3) -> Option<u16> {
    nearest_node(def.hit_hardpoints.aims(location), t, from).and_then(|i| u16::try_from(i).ok())
}

/// Where on `t` a shot aimed at `node` of `location` goes, as an offset from its centre in
/// world axes (zero: the model root, or a node `t`'s model does not have).
pub(crate) fn aim_offset(db: &ContentDb, location: sta_content::target_hardpoints::AimLocation, node: Option<u16>, t: &Entity) -> sta_core::Vec3 {
    let local = node.zip(db.unit(t.def))
        .and_then(|(node, def)| def.hit_hardpoints.aims(location).get(usize::from(node)).copied());
    local.map_or(sta_core::Vec3::ZERO, |local| crate::kinematics::attitude::body_offset(t, local))
}

/// The Armada II family location roll when a shot is made (see the module notes): with
/// the facing blend when `cfgFACING_WEIGHT` is above 0 and `firing` (the shooter's firing
/// node, world space) is given.
pub(crate) fn roll_at_fire(db: &ContentDb, timed: Option<(&crate::specials::Specials, sta_core::Tick)>, firing: Option<sta_core::Vec3>, t: &Entity, def: &UnitDef, row: &SubsystemRow, rng: &mut Rng) -> sta_content::target_hardpoints::AimLocation {
    let cfg = &db.rules().cfg;
    let weight = cfg.facing_weight.unwrap_or(Fixed::ZERO);
    let facing = firing.filter(|_| weight > Fixed::ZERO).map(|firing| Facing {
        weight: weight.min(Fixed::ONE),
        shares: facing_shares(firing, t, &def.hit_hardpoints, Fixed::from_int(cfg.facing_constant.unwrap_or(0).clamp(-1_000_000, 1_000_000) as i32)),
    });
    spot_location(locate_with(t, def, row, facing, zero_weighs(db, timed, t.id), || rng.next_u64()))
}

/// The location roll on a given draw, with or without the facing blend (tests).
#[cfg(test)]
pub(super) fn roll_with(t: &Entity, def: &UnitDef, row: &SubsystemRow, facing: Option<Facing>, draw: u64) -> sta_content::target_hardpoints::AimLocation {
    roll_in(t, def, row, facing, 0b1_1111, draw)
}

/// [`roll_with`] with the systems on at zero hit points that weigh given ([`zero_weighs`]; tests).
#[cfg(test)]
pub(super) fn roll_in(t: &Entity, def: &UnitDef, row: &SubsystemRow, facing: Option<Facing>, weighs: u8, draw: u64) -> sta_content::target_hardpoints::AimLocation {
    spot_location(locate_with(t, def, row, facing, weighs, || draw))
}

fn spot_location(spot: Spot) -> sta_content::target_hardpoints::AimLocation {
    use sta_content::target_hardpoints::AimLocation;
    match spot {
        Spot::System(n) => AimLocation::System(n),
        Spot::Crew => AimLocation::Crew,
        Spot::Hull => AimLocation::Hull,
    }
}

fn location_spot(location: sta_content::target_hardpoints::AimLocation) -> Spot {
    use sta_content::target_hardpoints::AimLocation;
    match location {
        AimLocation::System(n) => Spot::System(n.min(4)),
        AimLocation::Crew => Spot::Crew,
        AimLocation::Hull => Spot::Hull,
    }
}

/// The location roll of [`locate`] on a given draw, for ordnance that rolls where it aims
/// (an Armada II family mine; see `sta_content::target_hardpoints`).
pub(crate) fn aim_location(t: &Entity, def: &UnitDef, row: &SubsystemRow, weighs: u8, draw: u64) -> sta_content::target_hardpoints::AimLocation {
    spot_location(locate_with(t, def, row, None, weighs, || draw))
}

/// [`locate`], drawing only when a location other than the hull can be rolled; with
/// `facing`, the facing blend. The Armada II family's rule (read from the executables, static;
/// unchanged in every Fleet Operations engine and Roots):
///
/// - Without the blend, each working system weighs its `*HitPercent`, the crew its
///   `crewHitPercent` while the unit has a crew maximum, and the hull `hullHitPercent` (an absent
///   key is a full share, not the remainder); these are scaled so they make the whole roll, and
///   the crew's scaled weight is cut to a whole number.
/// - With the blend, every location blends its authored weight with its facing share, with no
///   rescale; then each system out of action hands its whole blended weight in equal parts to
///   the hull, the working systems and the crew (when the unit has crew now), and on a unit
///   with no crew now the crew's blended weight is handed on the same way.
///
/// The roll is a whole-number percentile, taken in the order engines, life support, weapons,
/// shield generator, sensors, crew; what is left is the hull.
fn locate_with(t: &Entity, def: &UnitDef, row: &SubsystemRow, facing: Option<Facing>, weighs: u8, draw: impl FnOnce() -> u64) -> Spot {
    let k = &def.casualty;
    let whole = Fixed::from_int(100);
    let working: [bool; 5] = std::array::from_fn(|n| {
        def.system_hit_points[n] > Fixed::ZERO && (!system_dead(def, row, n) || online_at_zero(t, def, row, n, weighs)) && !system_off(t, row, n)
    });
    let hull = k.hull_hit_percent.unwrap_or(whole);
    let mut w = [Fixed::ZERO; 6];
    match facing {
        None => {
            // A derelict's crew still weighs; a hit there does nothing (`kill_crew`).
            let has_crew = t.crew.is_some_and(|[_, max]| max > Fixed::ZERO);
            for (n, x) in w.iter_mut().take(5).enumerate() {
                if working[n] {
                    *x = k.system_hit_percent[n];
                }
            }
            if has_crew {
                w[5] = k.crew_hit_percent;
            }
            let others = w.iter().fold(Fixed::ZERO, |sum, &x| sum + x);
            if others <= Fixed::ZERO {
                return Spot::Hull;
            }
            let live = others + hull;
            if live != whole {
                let factor = whole / live;
                for x in &mut w {
                    *x = mul(*x, factor);
                }
            }
            w[5] = Fixed::from_int((w[5].to_bits() >> 32).min(i64::from(i32::MAX)) as i32);
        }
        Some(facing) => {
            let has_crew = t.crew.is_some_and(|[now, _]| now > Fixed::ZERO);
            let keep = Fixed::ONE - facing.weight;
            let part = |n: usize| mul(mul(facing.weight, facing.shares[n]), whole);
            let mut b: [Fixed; 7] = std::array::from_fn(|n| match n {
                0..5 => mul(keep, k.system_hit_percent[n]) + part(n),
                5 => mul(keep, k.crew_hit_percent) + part(5),
                _ => mul(keep, hull) + part(6),
            });
            let working_count = working.iter().filter(|&&on| on).count() as i32;
            // Hand location `from`'s blended weight on in equal parts to the hull, every working
            // system and (when `to_crew`) the crew; with the hull the only sharer it takes all.
            let hand_on = |b: &mut [Fixed; 7], from: usize, to_crew: bool| {
                let sharers = 1 + working_count + i32::from(to_crew);
                let share = b[from] / Fixed::from_int(sharers);
                for n in (0..5).filter(|&n| working[n]) {
                    b[n] = b[n] + share;
                }
                if to_crew {
                    b[5] = b[5] + share;
                }
                b[6] = b[6] + share;
                b[from] = Fixed::ZERO;
            };
            for n in (0..5).filter(|&n| !working[n]) {
                hand_on(&mut b, n, has_crew);
            }
            if !has_crew {
                hand_on(&mut b, 5, false);
            }
            w.copy_from_slice(&b[..6]);
            if w.iter().all(|&x| x == Fixed::ZERO) {
                return Spot::Hull;
            }
        }
    }
    let r = Fixed::from_int((draw() % 100) as i32);
    let mut cum = Fixed::ZERO;
    for n in ROLL_ORDER {
        cum = cum + w[n];
        if r < cum {
            return Spot::System(n);
        }
    }
    cum = cum + w[5];
    if r < cum { Spot::Crew } else { Spot::Hull }
}

/// Armada I rolls over the authored system and hull shares. The remaining
/// share is critical. A destroyed system's share moves to surviving systems,
/// or to the critical location when no system is able to take it (static).
pub(super) fn a1_locate(t: &Entity, def: &UnitDef, row: &SubsystemRow, rng: &mut Rng) -> A1Location {
    let live = |n| def.system_hit_points[n] > Fixed::ZERO && !system_dead(def, row, n);
    let can_share = |n| live(n) && !row.derelict && !system_off(t, row, n);
    let recipients = ROLL_ORDER.iter().filter(|&&n| can_share(n)).count();
    let freed = ROLL_ORDER.iter().filter(|&&n| !live(n))
        .fold(Fixed::ZERO, |sum, &n| sum + def.casualty.system_hit_percent[n]);
    let extra = freed / Fixed::from_int(recipients as i32);
    let mut roll = Fixed::from_int((rng.next_u64() % 100) as i32);
    for n in ROLL_ORDER.into_iter().filter(|&n| live(n)) {
        roll = roll - def.casualty.system_hit_percent[n];
        if can_share(n) {
            roll = roll - extra;
        }
        if roll < Fixed::ZERO {
            return A1Location::System(n);
        }
    }
    if roll < def.casualty.hull_hit_percent.unwrap_or(Fixed::ZERO) {
        A1Location::Hull
    } else {
        A1Location::Critical
    }
}

/// A whole-point Armada I system hit. When it destroys the subsystem,
/// the system is disabled and its authored crew casualties apply.
fn armada_one_system_hit(t: &mut Entity, def: &UnitDef, ctx: &mut Ctx, n: usize, damage: Fixed) -> bool {
    let h = Fixed::from_int((damage.to_bits() >> 32).min(i64::from(i32::MAX)) as i32);
    let hp = def.system_hit_points[n];
    let old = ctx.subsystems.get(t.id).unwrap_or_default();
    let next = (Fixed::from_bits(old.damage[n]) + h).min(hp);
    if h > Fixed::ZERO {
        ctx.subsystems.edit(t.id, |r| r.damage[n] = next.to_bits());
    }
    if next >= hp {
        set_off(t, ctx, n);
        // The latch that lets its passive repair switch it back on once whole.
        ctx.subsystems.edit(t.id, |r| r.set_destroyed(n, true));
        let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
        kill_crew(t, ctx, percent_of(def.casualty.system_crew_loss[n], crew) + Fixed::ONE)
    } else {
        false
    }
}

impl crate::Sim {
    /// Armada I DLL mission calls hit a specified location for 100,000
    /// damage with the shield-bypass flag. Critical hits and engine damage
    /// honor CraftCannotDie (read from the executable, static).
    pub(crate) fn a1_script_destroy(&mut self, id: sta_core::EntityId, system: Option<crate::command::Subsystem>) -> bool {
        use crate::command::Subsystem;
        let Some(db) = self.content.as_deref() else { return false };
        match db.profile() {
            Profile::Sta1Classic => {}
            // Their missions have no such call.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => return false,
        }
        let Some(unit) = self.units.get_mut(id).filter(|unit| {
            matches!(unit.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station)
                && !unit.flags.contains(UnitFlags::DYING)
        }) else { return true };
        if unit.flags.contains(UnitFlags::IMMORTAL) && matches!(system, None | Some(Subsystem::Engines)) {
            return true;
        }
        let Some(system) = system else {
            return self.kill_by_damage(id);
        };
        let Some(def) = db.unit(unit.def) else { return false };
        let latched = armada_one_system_hit(unit, def, &mut Ctx {
            upgrades: &Default::default(),
            subsystems: &mut self.subsystems,
            rng: &mut self.rng,
            switches: &self.switches,
            colonies: &mut self.colonies,
            timed: Some((&self.specials, self.clock)),
        }, super::damage::system(system), Fixed::from_int(100_000));
        if latched {
            a1_empty_health(unit);
            self.a1_drop_attacks_on(id);
        }
        true
    }

    /// The Armada II family's `Damage<System>` that leaves system `n` at zero hit points: the
    /// engine's system damage routine switches it off, latches it destroyed until repair makes it
    /// whole and takes its crew loss, on every such call, also on a system already at zero (read
    /// from the executable, static).
    pub(crate) fn a2_script_system_down(&mut self, id: sta_core::EntityId, n: usize) {
        let Some(db) = self.content.as_deref() else { return };
        let Some(unit) = self.units.get_mut(id) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        let mut ctx = Ctx {
            upgrades: &Default::default(),
            subsystems: &mut self.subsystems,
            rng: &mut self.rng,
            switches: &self.switches,
            colonies: &mut self.colonies,
            timed: Some((&self.specials, self.clock)),
        };
        set_off(unit, &mut ctx, n);
        ctx.subsystems.edit(id, |r| r.set_destroyed(n, true));
        let crew = unit.crew.map_or(Fixed::ZERO, |crew| crew[0]);
        kill_crew(unit, &mut ctx, percent_of(def.casualty.system_crew_loss[n], crew) + Fixed::ONE);
    }
}

/// `KillCrew`: ignored on a derelict and on a unit with no crew capacity;
/// then the derelict check.
/// True when this loss latched the unit derelict.
pub(crate) fn kill_crew(t: &mut Entity, ctx: &mut Ctx, loss: Fixed) -> bool {
    let Some([now, max]) = t.crew else { return false };
    if max <= Fixed::ZERO || loss <= Fixed::ZERO || ctx.subsystems.get(t.id).is_some_and(|r| r.derelict) {
        return false;
    }
    t.crew = Some([now - loss, max]);
    check_derelict(t, ctx)
}

/// `CheckDerelict`: crew under 1 with a crew capacity latches the unit
/// derelict (or, when script-immortal and not derelictable, gives 10 crew).
/// True when the unit was not derelict before.
pub(crate) fn check_derelict(t: &mut Entity, ctx: &mut Ctx) -> bool {
    let Some([now, max]) = t.crew else { return false };
    if max <= Fixed::ZERO || now >= Fixed::ONE {
        return false;
    }
    if t.flags.contains(UnitFlags::IMMORTAL) && !ctx.switches.get(t.id).derelict_ok {
        t.crew = Some([(now.max(Fixed::ZERO) + Fixed::from_int(10)).min(max), max]);
        return false;
    }
    let was = ctx.subsystems.get(t.id).is_some_and(|r| r.derelict);
    t.crew = Some([Fixed::ZERO, max]);
    t.shields.now = [Fixed::ZERO; 4];
    t.flags = t.flags.with(UnitFlags::ENGINES_OFF, true).with(UnitFlags::WEAPONS_OFF, true);
    ctx.subsystems.edit(t.id, |r| {
        r.derelict = true;
        r.off |= 0b1_1100;
    });
    if !was {
        ctx.subsystems.note_lost_crew(t.id);
    }
    !was
}

/// Health 0 on Armada I's single pool (`a1_compat`, held in the hull). The original keeps a
/// derelict at health 0 alive until a hit rolls the critical location ([`a1_derelict_hit`]).
/// The sim's alive test is a hull above 0, so the smallest positive value stands for 0.
pub(crate) const A1_HEALTH_ZERO: Fixed = Fixed::from_bits(1);

/// Armada I: latching a unit derelict empties its health pool, as it empties the shields of an
/// Armada II unit (measured: health 0 at the latch, whatever it was; no regeneration while
/// derelict; re-crewed, the health regenerates from where it is).
pub(crate) fn a1_empty_health(t: &mut Entity) {
    if t.hull[0] > Fixed::ZERO {
        t.hull[0] = A1_HEALTH_ZERO;
    }
}

/// One hit on an Armada I derelict (read from the executable, static; measured on the original
/// through its own roll and damage routines on a mission's derelict stations and ships: only
/// the critical location destroys, and a destroyed system's share goes to it).
/// The health pool takes `SHIELD_DAMAGE_PROTECTION` of the hit while it holds
/// anything, and never kills. The rest goes to one rolled location: a d100 against the
/// systems' `*HitPercent` and `hullHitPercent`; what they leave of 100 is the critical
/// location, which destroys the unit. A destroyed system's share is left to the critical
/// location (no system of a derelict is on to take it over). The hull location costs crew,
/// of which a derelict has none. Systems and the critical location take whole points.
///
/// Returns what the pool lost and whether the hit destroys the unit.
pub(crate) fn a1_derelict_hit(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, damage: Fixed) -> (Fixed, bool) {
    let protection = db.rules().cfg.shield_damage_protection.unwrap_or(Fixed::ONE).max(Fixed::ZERO).min(Fixed::ONE);
    let absorbed = mul(damage, protection).min((t.hull[0] - A1_HEALTH_ZERO).max(Fixed::ZERO));
    t.hull[0] = t.hull[0] - absorbed;
    let through = damage - absorbed;
    if through <= Fixed::ZERO {
        return (absorbed, false);
    }
    let k = &def.casualty;
    let r = Fixed::from_int((ctx.rng.next_u64() % 100) as i32);
    let points = Fixed::from_int((through.to_bits() >> 32) as i32);
    let row = ctx.subsystems.get(t.id).unwrap_or_default();
    let mut cum = Fixed::ZERO;
    for n in ROLL_ORDER {
        if system_dead(def, &row, n) {
            continue;
        }
        cum = cum + k.system_hit_percent[n];
        if r < cum {
            let hp = def.system_hit_points[n];
            if hp > Fixed::ZERO && points > Fixed::ZERO {
                ctx.subsystems.edit(t.id, |row| row.damage[n] = row.damage[n].saturating_add(points.to_bits()).min(hp.to_bits()));
            }
            return (absorbed, false);
        }
    }
    cum = cum + k.hull_hit_percent.unwrap_or(Fixed::ZERO);
    (absorbed, r >= cum && points > Fixed::ZERO)
}

/// Crew back to 1 or more clears the latch and switches the systems on again,
/// except those that are dead.
pub(crate) fn clear_derelict(t: &mut Entity, def: &UnitDef, ctx: &mut Ctx) {
    let row = ctx.subsystems.get(t.id).unwrap_or_default();
    let dead = |n| system_dead(def, &row, n);
    t.flags = t.flags.with(UnitFlags::ENGINES_OFF, dead(ENGINES)).with(UnitFlags::WEAPONS_OFF, dead(WEAPONS));
    ctx.subsystems.edit(t.id, |r| {
        r.derelict = false;
        r.off = (r.off & !r.switches()) | (2..5).filter(|n| dead(*n)).fold(0, |bits, n| bits | 1 << n);
    });
}

/// One hit under the casualty model; returns the shield and hull damage it
/// really did and whether it emptied the pool.
/// `location`: the location rolled when the shot was made ([`roll_at_fire`]); `None` rolls now.
#[allow(clippy::too_many_arguments)]
pub(super) fn hit(t: &mut Entity, def: &UnitDef, w: &WeaponDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, damage: Fixed, variance_multiplier: Fixed, channels: Option<super::damage::DamageChannels>, location: Option<sta_content::target_hardpoints::AimLocation>) -> (Fixed, Fixed, bool) {
    // SIM-73 `weapon_target_damage`: the target's own variance row.
    let variance = if db.weapon_features(w).weapon_target_damage { super::hit_roll::variance_for(db, w, t) } else { w.damage_variance };
    let d = roots_lod_shift(t, w, db, varied(damage, variance * variance_multiplier, ctx.rng));
    resolve_after_variance(t, def, db, ctx, pool, d, w.crew_loss.unwrap_or_default(), channels, location.map(location_spot))
}

/// Roots `lodShift`: a hit on a craft or station whose current shields are below the hit's base
/// damage (its `damageBase` row for the target, before the roll) is multiplied by a non-zero
/// `lodShift`, after the variance and before the split between shields and hull (read from the
/// Roots engine, static; no other game reads the key, so `lod_shift` is only set under Roots).
pub(crate) fn roots_lod_shift(t: &Entity, w: &WeaponDef, db: &ContentDb, d: Fixed) -> Fixed {
    let Some(lod) = w.base.lod_shift.filter(|v| *v != Fixed::ZERO) else { return d };
    // The engine compares its one craft shield field; STA64 sums its shield pools (one pool
    // outside directional shields; see the todo file).
    let shields = t.shields.now.iter().fold(Fixed::ZERO, |a, s| a + *s);
    if matches!(t.kind, crate::world::EntityKind::Craft | crate::world::EntityKind::Station) && shields < super::hit_roll::damage_for(db, w, t) {
        d * lod
    } else {
        d
    }
}

/// Armada I allocates the shield-protected part to its one health pool and
/// rolls one location for the remainder. System and critical hits carry the
/// fractional damage to the next such hit. Only a critical location can kill
/// a craft or station (read from the executable, static).
pub(crate) fn armada_one_hit(
    t: &mut Entity, def: &UnitDef, weapon: Option<&WeaponDef>, db: &ContentDb, ctx: &mut Ctx,
    raw_damage: Fixed, rule: Option<super::damage::ImpactRule>,
) -> Fixed {
    use super::damage::ImpactRule;

    let blast = rule.and_then(ImpactRule::blast);
    let damage = if matches!(rule, Some(ImpactRule::A1Beam(_) | ImpactRule::Blast(..))) {
        raw_damage
    } else {
        let variance = weapon.map_or(Fixed::ZERO, |w| w.damage_variance);
        let multiplier = rule.map_or(Fixed::ONE, ImpactRule::variance_multiplier);
        varied(raw_damage, variance * multiplier, ctx.rng)
    };
    if damage <= Fixed::ZERO {
        return Fixed::ZERO;
    }
    let location = match rule {
        Some(ImpactRule::A1Beam(location)) => location,
        _ => a1_locate(t, def, &ctx.subsystems.get(t.id).unwrap_or_default(), ctx.rng),
    };
    // A blast frame carries its shockwave's crew law and never ignores shields.
    let weapon = weapon.filter(|_| blast.is_none());
    let law = blast.or(weapon.and_then(|w| w.crew_loss)).unwrap_or_default();
    let protection = db.rules().cfg.shield_damage_protection.unwrap_or(Fixed::ONE).clamp(Fixed::ZERO, Fixed::ONE);
    let shield_damage = if weapon.is_some_and(|w| w.base.ignore_shield == Some(true)) {
        Fixed::ZERO
    } else {
        mul(damage, protection)
    };
    let health_before = t.hull[0];
    if health_before > A1_HEALTH_ZERO && law.threshold > Fixed::ZERO && shield_damage > law.threshold {
        let excess = shield_damage - law.threshold;
        let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
        if kill_crew(t, ctx, percent_of(mul(law.shield, crew), excess) + excess.min(Fixed::ONE)) {
            a1_empty_health(t);
        }
    }
    let health = if t.hull[0] == A1_HEALTH_ZERO { Fixed::ZERO } else { t.hull[0] };
    let absorbed = shield_damage.min(health);
    t.hull[0] = (t.hull[0] - absorbed).max(A1_HEALTH_ZERO);
    let residual = damage - absorbed;
    let critical = match location {
        A1Location::Hull => {
            let crew = t.crew.map_or(Fixed::ZERO, |crew| crew[0]);
            if kill_crew(t, ctx, percent_of(mul(law.hull, crew), residual) + residual.min(Fixed::ONE)) {
                a1_empty_health(t);
            }
            false
        }
        A1Location::System(n) => {
            let points = ctx.subsystems.a1_whole_damage(t.id, residual);
            let protected = n == ENGINES && t.flags.contains(UnitFlags::IMMORTAL);
            if points > Fixed::ZERO && !protected && armada_one_system_hit(t, def, ctx, n, points) {
                a1_empty_health(t);
            }
            false
        }
        A1Location::Critical => ctx.subsystems.a1_whole_damage(t.id, residual) > Fixed::ZERO,
    };
    if critical && !t.flags.contains(UnitFlags::IMMORTAL) {
        t.hull[0] = Fixed::ZERO;
    }
    health_before - t.hull[0]
}

/// While life support is down: `rate` percent of the crew plus `min(dt, 1)` per step. The
/// Armada II-family engines drain only when the team-scaled `lifeSupportLoss` is positive;
/// Armada I has no rate test, so its craft lose the flat part even at a rate of zero, and its
/// crew stays fractional (read from the executables, static). Native follows Armada I.
fn drain_life_support(t: &mut Entity, def: &UnitDef, ctx: &mut Ctx, now: Fixed, dt: Fixed, profile: Profile) {
    let rate = def.casualty.life_support_loss * ctx.upgrades.multiplier(t.owner, crate::ship_upgrades::Effect::LifeSupport);
    if rate > Fixed::ZERO || super::system_rules::life_support_drains_at_a_zero_rate(profile) {
        let loss = percent_of(mul(rate, dt), now) + dt.min(Fixed::ONE);
        let empties_the_pool = match profile {
            // Measured (`a1_empty_health`).
            Profile::Sta1Classic => true,
            // They have no such pool.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => false,
        };
        if kill_crew(t, ctx, loss) && empties_the_pool && t.shields.max == Fixed::ZERO {
            a1_empty_health(t);
        }
    }
}

/// [`hit`] after the variance draw: `d` damage with the crew law `lc` and no weapon. Nebula
/// damage (SIM-75) enters here with the nebula's own crew-law keys, and each frame of a shockwave
/// blast with the shockwave's; the location is rolled now, as for a weapon hit that carries none
/// (read from the executables, static).
pub(crate) fn after_variance(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, d: Fixed, lc: sta_content::OrdnanceCrewLoss) -> (Fixed, Fixed, bool) {
    resolve_after_variance(t, def, db, ctx, pool, d, lc, None, None)
}

#[allow(clippy::too_many_arguments, reason = "weapons and hazards share casualty resolution but supply distinct impact rules")]
fn resolve_after_variance(t: &mut Entity, def: &UnitDef, db: &ContentDb, ctx: &mut Ctx, pool: usize, d: Fixed, lc: sta_content::OrdnanceCrewLoss, channels: Option<super::damage::DamageChannels>, carried: Option<Spot>) -> (Fixed, Fixed, bool) {
    let d = channels.map_or(d, |rule| rule.incoming(d));
    let k = &def.casualty;
    let protection = k.shield_protection.or(db.rules().cfg.shield_damage_protection).unwrap_or(Fixed::ONE).max(Fixed::ZERO).min(Fixed::ONE);
    let absorption = ctx.upgrades.multiplier(t.owner, crate::ship_upgrades::Effect::ShieldAbsorption);
    let protection = if absorption == Fixed::ZERO && protection < Fixed::ONE {
        Fixed::ZERO
    } else {
        (Fixed::ONE - (Fixed::ONE - protection) / absorption).max(Fixed::ZERO)
    };
    let s_part = mul(d, protection);
    let mut h = d - s_part;
    let held = t.shields.now[pool];
    if held > Fixed::ZERO && lc.threshold > Fixed::ZERO && protection < Fixed::ONE {
        let e = s_part - lc.threshold;
        if e > Fixed::ZERO {
            let crew = t.crew.map_or(Fixed::ZERO, |c| c[0]);
            let by_points = def.sane_crew_loss && crew > Fixed::from_int(100);
            let law = if by_points { mul(lc.shield, e) } else { percent_of(mul(lc.shield, crew), e) };
            kill_crew(t, ctx, (law + e.min(Fixed::ONE)).min(e));
        }
    }
    // Re-read: the crew law may have latched the unit derelict and zeroed them.
    let held = t.shields.now[pool];
    let taken = s_part.min(held);
    t.shields.now[pool] = held - taken;
    h = h + (s_part - taken);
    h = channels.map_or(h, |rule| rule.hull(h));
    let down = taken > Fixed::ZERO && t.shields.now[pool] == Fixed::ZERO;
    let mut hull = Fixed::ZERO;
    if h > Fixed::ZERO {
        let row = ctx.subsystems.get(t.id).unwrap_or_default();
        let crew = t.crew.map_or(Fixed::ZERO, |c| c[0]);
        let spot = match carried {
            Some(spot) => spot,
            None => locate(t, def, &row, zero_weighs(db, ctx.timed, t.id), ctx.rng),
        };
        match spot {
            Spot::Hull => hull = h,
            Spot::Crew => {
                kill_crew(t, ctx, percent_of(mul(lc.hull, crew), h) + h.min(Fixed::ONE));
            }
            Spot::System(ENGINES) if super::rules::CannotDieRules::of(db.profile()).engines_take_no_damage
                && super::damage::protects_engines(t, ctx.switches) => {}
            // INTERIM: a location rolled at fire whose system died before the hit landed. What
            // the original does then is not traced (not measured); the hit goes to the hull, and
            // the system's death costs no crew twice.
            Spot::System(n) if carried.is_some() && system_dead(def, &row, n) && !online_at_zero(t, def, &row, n, zero_weighs(db, ctx.timed, t.id)) => hull = h,
            Spot::System(n) => {
                let hp = def.system_hit_points[n];
                let now = Fixed::from_bits(row.damage[n]) + h;
                if now < hp {
                    ctx.subsystems.edit(t.id, |r| r.damage[n] = now.to_bits());
                } else {
                    ctx.subsystems.edit(t.id, |r| r.damage[n] = hp.to_bits());
                    set_off(t, ctx, n);
                    // Hazards also reach this path in Armada I. Like a weapon hit,
                    // destruction must be distinguished from a scripted switch-off
                    // so the system comes back online when fully repaired.
                    let remembered = match db.profile() {
                        // Read from the executables, static.
                        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
                        // Ours: such a system goes back on with its first mended point.
                        Profile::Native => false,
                    };
                    if remembered {
                        ctx.subsystems.edit(t.id, |r| r.set_destroyed(n, true));
                    }
                    hull = now - hp;
                    kill_crew(t, ctx, percent_of(k.system_crew_loss[n], crew) + Fixed::ONE);
                }
            }
        }
    }
    (taken, hull, down)
}

/// Once per tick: the life-support drain and the derelict latch's upkeep.
pub(crate) fn step(units: &mut Entities, db: &ContentDb, ctx: &mut Ctx) {
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    let ids: Vec<(EntityId, SubsystemRow)> = ctx.subsystems.to_rows();
    for (id, row) in ids {
        let Some(t) = units.get_mut(id).filter(|t| t.hull[0] > Fixed::ZERO) else { continue };
        let Some(def) = db.unit(t.def).filter(|d| db.unit_features(d).crew_loss_on_hit) else { continue };
        let Some([now, max]) = t.crew else { continue };
        if row.derelict {
            t.shields.now = [Fixed::ZERO; 4];
            if max > Fixed::ZERO && now >= Fixed::ONE {
                clear_derelict(t, def, ctx);
            }
        } else if !update_skipped(db, ctx, id) && (system_off(t, &row, LIFE_SUPPORT) || system_dead(def, &row, LIFE_SUPPORT)) {
            drain_life_support(t, def, ctx, now, dt, db.profile());
        }
    }
}

fn update_skipped(db: &ContentDb, ctx: &Ctx, id: EntityId) -> bool {
    ctx.timed.is_some_and(|(specials, tick)| specials.update_skipped(db.profile(), id, tick))
}

/// SIM-75: the same drain for units whose life support a nebula switches off
/// this tick (`ids` ascending), unless [`step`] already drained them.
pub(crate) fn nebula_life_support(units: &mut Entities, db: &ContentDb, ctx: &mut Ctx, ids: &[EntityId]) {
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    for &id in ids {
        let Some(t) = units.get_mut(id).filter(|t| t.hull[0] > Fixed::ZERO) else { continue };
        let Some(def) = db.unit(t.def).filter(|d| db.unit_features(d).crew_loss_on_hit) else { continue };
        let Some([now, _]) = t.crew else { continue };
        let row = ctx.subsystems.get(id).unwrap_or_default();
        if row.derelict || system_off(t, &row, LIFE_SUPPORT) || system_dead(def, &row, LIFE_SUPPORT) || update_skipped(db, ctx, id) {
            continue;
        }
        drain_life_support(t, def, ctx, now, dt, db.profile());
    }
}
