//! The Stock look's weapon flares (#1041, slice C): the muzzle flare of a beam weapon and the impact
//! flare where a beam lands on a hull. The Remaster look draws its own flashes and impact flares
//! (`weapons.rs`), unchanged.
//!
//! The rules and their grades (read from data: a key's presence; read from the executable, static:
//! what a key does; measured: on the original in a bench session):
//!
//! - **Node particles.** A flare is a camera-facing, constant-colour, additive sprite attached to an
//!   object, never fading, with a flipbook on the game clock like the shots (read from the executable,
//!   static; the flare's own flipbook phase is INTERIM: the original's depends on what it drew last).
//!   It is drawn only while its object is visible (read from the executable, static).
//! - **Cap.** At most [`MAX_PER_OBJECT`] live per object (the owner for a muzzle flare, the target for
//!   an impact flare) and [`MAX_TOTAL`] in all (read from the executable, static; the four per object
//!   measured). A flare over the cap is not drawn; which one loses is INTERIM: the newest (the
//!   evidence does not say). Hull-hit sparks and death sparks share the same cap in the original, so
//!   they take their slots from [`NodeParticles`] too, when they come.
//! - **Muzzle flare** (the ordnance class that carries `flareSprite` / `flareRadiusMultiplier`, the
//!   phaser class: `ShotLook::flare`): at the firing hardpoint's node, following it; half size
//!   `Radius` times the multiplier (measured); in the shot's colour; it lasts the part of the beam's
//!   `lifeSpan` after the grow, (1 - `travelTimeFraction`) times `lifeSpan`, at most [`MUZZLE_LIFE_CAP`]
//!   seconds (measured for the span, read from the executable, static for the cap).
//! - **Impact flare**: when a beam first reaches its target (after `travelTimeFraction` of `lifeSpan`),
//!   and only if the hit is a hull hit (read from the executable, static; measured with shields up and
//!   with `ignoreShield`): the target's shields are down, or the ordnance has `ignoreShield`, or the target
//!   is not a craft ([`hull_hit`]). With shields up the shield hit takes its place (a later slice).
//!   A white sprite of a constant name ([`IMPACT_SPRITE`]), half size [`IMPACT_SIZE_FACTOR`] times
//!   `Radius`, [`IMPACT_LIFE`] seconds (measured), at the impact point in the target's frame, so it
//!   follows the target. A beneficial beam on a target with no shield up draws none ([`beneficial_skips_impact`];
//!   read from the executable, static; not Armada I). Under the Fleet Operations hooks an ordnance with an `explosionHit` draws that explosion
//!   instead, and one without takes its sprite, size factor and life from `explosionSprite`,
//!   `explosionSizeFactor` and `explosionDuration` ([`impact_spec`]; read from the hooks, static).
//! - **What the view says.** Shields up is the view's unit having any shield facing above zero at that
//!   moment, as the beam's end uses it. The sim applies a beam's damage on the fire tick (issue #1068),
//!   earlier than the original, so a shield a beam has just brought down is already down when it arrives
//!   (INTERIM, until the sim's timing follows). A craft is anything but a planet (INTERIM: the original's
//!   test is not known beyond planets). The target's frame follows the interpolated position, heading and
//!   flight attitude. A beam at a bare point has no object to attach a flare to: none (INTERIM).

use bevy::prelude::*;
use sta_sim::{EntityId, TICK_HZ};

use super::stock_shots::{Body, StockShots};
use super::weapons::{point, shifted};
use crate::clock::AnimClock;
use crate::sim_link::SimLink;

/// Live flares per object (read from the executable, static; measured).
pub const MAX_PER_OBJECT: usize = 4;
/// Live flares in all (read from the executable, static).
pub const MAX_TOTAL: usize = 200;
/// The longest a muzzle flare lasts, seconds (read from the executable, static).
pub const MUZZLE_LIFE_CAP: f32 = 10.0;
/// The sprite-table name STA64 looks up for a beam's impact flare. No data key names it; the original uses
/// this fixed name (read from the executable, static). A mod's sprite table may define it.
pub const IMPACT_SPRITE: &str = "explosion1";
/// The impact flare's half size in `Radius` (read from the executable, static; measured).
pub const IMPACT_SIZE_FACTOR: f32 = 2.0;
/// The impact flare's life, seconds (measured).
pub const IMPACT_LIFE: f32 = 1.0;

/// The sprite-table names of the spark family a weapon hit on a bare hull and a dying hull draw (#1153): one member,
/// picked at random. No data key names them; the original uses these fixed names (read from the executable,
/// static). A mod's sprite table may define them.
pub const SPARK_FAMILY: [&str; 7] = ["systemexpl1", "systemexpl2", "systemexpl3", "systemexpl4", "systemexpl5", "systemexpl6", "systemexpl7"];
/// A spark's half size is this share of the unit's radius ([`spark_radius`]), at least [`SPARK_MIN_HALF`] (read from
/// the executable, static).
pub const SPARK_SIZE_FACTOR: f32 = 0.14;
/// The smallest half size of a spark, world units (read from the executable, static).
pub const SPARK_MIN_HALF: f32 = 4.0;
/// A spark's life, seconds (read from the executable, static).
pub const SPARK_LIFE: f32 = 1.0;
/// Seconds between the sparks a dying hull emits (read from the executable, static).
pub const DEATH_SPARK_INTERVAL: f32 = 0.05;

/// The radius a unit's sparks (hull hit, death, repair) are sized by: its bounding sphere. In the Armada II family that
/// is the largest semi-axis of its padded shield ellipsoid, `shieldPad` included (read from the executable, static; a
/// bench readout of two objects matches it exactly, measured); Native follows it. Armada I takes its model's own
/// radius, never `collisionRadius`, by a derivation not traced: STA64 takes the selection radius there (INTERIM), and
/// wherever a unit has no fitted shield.
pub fn spark_radius(profile: sta_content::Profile, shield: Option<super::impacts::ShieldHull>, selection: f32) -> f32 {
    match shield {
        Some(hull) if profile != sta_content::Profile::Sta1Classic => hull.bounding_radius(),
        _ => selection,
    }
}

/// A spark's half size for a unit of `radius`.
pub fn spark_half(radius: f32) -> f32 {
    (radius * SPARK_SIZE_FACTOR).max(SPARK_MIN_HALF)
}

/// The muzzle flare's life in seconds: (1 - `travelTimeFraction`) times `lifeSpan`, at most the cap.
pub fn muzzle_life(life_span: f32, travel: f32) -> f32 {
    ((1.0 - travel.clamp(0.0, 1.0)) * life_span).clamp(0.0, MUZZLE_LIFE_CAP)
}

/// A beam's impact flare, or `None` where none is drawn: `radius` is the shot's `Radius`. The Fleet Operations hooks
/// detour the impact particle (read from the hooks, static): an ordnance with an `explosionHit` builds that explosion
/// in its place (`stock_shots.rs` raises it), one without draws the particle with `explosionSprite` as its sprite,
/// `explosionSizeFactor` (in place of the engine's factor, which is also its default) times `Radius` and
/// `explosionDuration` as its life. Elsewhere the fixed sprite, size and life stand. INTERIM: the hooks' own default
/// sprite name is not resolved; the fixed one stands in.
pub fn impact_spec(def: &sta_content::WeaponDef, radius: f32) -> Option<FlareSpec> {
    let look = &def.look;
    let hooked = look.impact_duration.is_some();
    if hooked && def.hull_impact.is_some() {
        return None;
    }
    let factor = look.impact_size_factor.unwrap_or(IMPACT_SIZE_FACTOR);
    Some(FlareSpec {
        sprite: look.impact_sprite.as_deref().map_or_else(|| IMPACT_SPRITE.to_owned(), |s| s.trim().to_ascii_lowercase()),
        half: radius * factor,
        life: look.impact_duration.unwrap_or(IMPACT_LIFE) * TICK_HZ as f32,
    })
}

/// Whether a beam landing on `body` is a hull hit: shields down, ordnance that ignores shields, or a
/// target that is not a craft.
pub fn hull_hit(body: &Body, ignore_shield: bool) -> bool {
    body.planet || ignore_shield || !body.shields_up
}

/// Whether an arrived beam builds its Fleet Operations `explosionHit` now (read from the hooks, static): its target's
/// shields are down, or the ordnance ignores them; never on a planet. The Roots shield buffer plays no part.
pub fn hook_beam_explosion_due(body: &Body, ignore_shield: bool) -> bool {
    !body.planet && (ignore_shield || !body.shields_up)
}

/// Whether a beneficial beam on a target with no shield up skips the hull impact effect, as the beam's update does
/// in the original (read from the executable, static, Armada II family; Armada I reads the flag in its own two
/// places, not followed yet; the Fleet Operations hooks: no patch found, derived; Native: STA64's choice, follows
/// the Armada II family). The beam, its muzzle flare and its effect on the target are drawn as before.
pub fn beneficial_skips_impact(profile: sta_content::Profile, beneficial: bool, body: &Body) -> bool {
    beneficial && !body.shields_up && profile != sta_content::Profile::Sta1Classic
}

/// What a shot needs to raise a flare: its sprite, half size and life in ticks.
#[derive(Debug, Clone, PartialEq)]
pub struct FlareSpec {
    /// The sprite's name, lower case.
    pub sprite: String,
    pub half: f32,
    pub life: f32,
}

/// Which flare this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlareKind {
    Muzzle,
    Impact,
    /// The spark of a weapon hit on a bare hull (`stock_hull_hits.rs`).
    HullHit,
    /// A spark of a dying hull (`stock_hull_hits.rs`).
    DeathSpark,
    /// A spark of a damaged system under repair (`repair_sparks.rs`).
    RepairSpark,
}

/// Where a flare hangs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// The owner's hardpoint node (its model's node entity, where the model has it; else the owner's centre).
    Node(Option<Entity>),
    /// A native pivot posed by the simulation.
    NativeMount(u8),
    /// A model-local point, including any baked-in model scale.
    Frame(Vec3),
}

/// One flare. Tests key on `(kind, object, born)`, never on the Bevy `Entity`.
#[derive(Component, Debug, Clone)]
pub struct Flare {
    /// Which flare; read by the tests and by the spark slices that will share the store.
    #[cfg_attr(not(test), expect(dead_code, reason = "only tests use it"))]
    pub kind: FlareKind,
    /// The sim unit it hangs on and is visible with.
    pub object: EntityId,
    /// The sprite's name, lower case.
    pub sprite: String,
    /// Half size in world units.
    pub half: f32,
    /// Linear RGB the texture is multiplied with.
    pub colour: Vec3,
    /// Game time it began, in ticks.
    pub born: f64,
    /// Ticks it lives.
    pub life: f32,
    pub anchor: Anchor,
    /// Where it is now, render space.
    pub at: Vec3,
    /// Its object is visible: only then it is drawn.
    pub shown: bool,
}

/// The live flares per object and in all: the one store every node particle takes its slot from.
#[derive(Resource, Default, Debug)]
pub struct NodeParticles {
    slots: Vec<(EntityId, Entity)>,
}

impl NodeParticles {
    /// Live particles on `object`.
    pub fn live(&self, object: EntityId) -> usize {
        self.slots.iter().filter(|s| s.0 == object).count()
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "only tests use it"))]
    pub fn total(&self) -> usize {
        self.slots.len()
    }

    /// Whether one more may be live on `object` (the newest loses over the cap, INTERIM).
    pub fn has_room(&self, object: EntityId) -> bool {
        self.slots.len() < MAX_TOTAL && self.live(object) < MAX_PER_OBJECT
    }

    #[cfg(test)]
    pub fn slots_for_test(&self) -> Vec<Entity> {
        self.slots.iter().map(|s| s.1).collect()
    }

    /// Take a slot for `entity` on `object`; false (nothing taken) over the cap.
    pub fn admit(&mut self, object: EntityId, entity: Entity) -> bool {
        if !self.has_room(object) {
            return false;
        }
        self.slots.push((object, entity));
        true
    }

    /// Give `entity`'s slot back.
    pub fn release(&mut self, entity: Entity) {
        self.slots.retain(|s| s.1 != entity);
    }

    /// Spawn `flare` if its object has a slot left.
    pub fn spawn(&mut self, cmds: &mut Commands, flare: Flare) -> Option<Entity> {
        if !self.has_room(flare.object) {
            return None;
        }
        let object = flare.object;
        let e = cmds.spawn(flare).id();
        self.admit(object, e).then_some(e)
    }
}

/// Use the same flight pose at attachment and on every subsequent frame.
/// Shot endpoints already include the visual offset (for example at a berth).
pub(super) fn unit_frame(link: &SimLink, id: EntityId, alpha: f32, offset: Vec3) -> Option<Transform> {
    use crate::render::units::{flight_rotation, interpolated_attitude, to_bevy};
    let (position, heading) = link.interpolate(id, alpha)?;
    let attitude = interpolated_attitude(link, id, alpha).unwrap_or_default();
    Some(Transform::from_translation(to_bevy(position) + offset)
        .with_rotation(flight_rotation(heading, attitude)))
}

/// A drawn hardpoint is in the interpolated frame. A bare sim event instead
/// carries a tick-space position, so only its offset from that tick's centre
/// belongs on the model. Mixing the two centres makes the spark trail the ship.
pub(super) fn hit_local(frame: &Transform, node: Option<Vec3>, event_offset: Vec3) -> Vec3 {
    frame.rotation.inverse() * node.map_or(event_offset, |p| p - frame.translation)
}

/// Move every flare with its object, end the old ones, and hide those whose object is hidden.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_flares(
    mut cmds: Commands,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    ctx: StockShots,
    visibility: Query<&InheritedVisibility>,
    mut store: ResMut<NodeParticles>,
    mut q: Query<(Entity, &mut Flare)>,
) {
    let now = clock.now() * TICK_HZ as f64;
    let alpha = clock.alpha();
    for (e, mut f) in &mut q {
        // Its object gone, or its life run out: it ends, and its slot is free again.
        let place = match f.anchor {
            Anchor::Node(node) => point(&link, f.object, alpha).map(|p| p + shifted(&offsets, f.object) + node.and_then(|n| ctx.node_offset(f.object, n)).unwrap_or(Vec3::ZERO)),
            Anchor::NativeMount(slot) => ctx.native_muzzle(&link, f.object, slot).map(|at| at + shifted(&offsets, f.object)),
            Anchor::Frame(local) => unit_frame(&link, f.object, alpha, shifted(&offsets, f.object)).map(|frame| frame.transform_point(local)),
        };
        let Some(at) = place.filter(|_| now - f.born < f64::from(f.life)) else {
            store.release(e);
            cmds.entity(e).try_despawn();
            continue;
        };
        f.at = at;
        f.shown = ctx.object_visible(f.object, &visibility);
    }
}

#[cfg(test)]
mod impact_tests {
    use super::*;
    use sta_content::{ShotLook, WeaponDef, WeaponKind};

    fn beam(look: ShotLook, explosion_hit: Option<&str>) -> WeaponDef {
        let mut w = WeaponDef::new("t_beam", "phaser", WeaponKind::Beam);
        w.look = look;
        w.hull_impact = explosion_hit.map(str::to_owned);
        w
    }

    /// The hooks build a beam's `explosionHit` on the first update with the target's shields down or with an ordnance
    /// that ignores them, never on a planet. Before: at the beam's hit, by the shields after its damage.
    #[test]
    fn a_beams_hull_explosion_waits_for_the_shields_to_be_down_and_skips_planets() {
        let craft = |up| Body { shields_up: up, ..Body::point(Vec3::ZERO) };
        assert!(!hook_beam_explosion_due(&craft(true), false));
        assert!(hook_beam_explosion_due(&craft(false), false));
        assert!(hook_beam_explosion_due(&craft(true), true));
        assert!(!hook_beam_explosion_due(&Body { planet: true, ..craft(false) }, true));
    }

    /// R5: under the Fleet Operations hooks a beam without `explosionHit` draws its impact particle with
    /// `explosionSprite`, `explosionSizeFactor` times `Radius` and `explosionDuration`; one with `explosionHit`
    /// draws that explosion instead (no particle). Without a hook the fixed sprite, size and life stand. Invented values.
    #[test]
    fn the_hooks_take_the_impact_particle_from_the_ordnance_unless_it_has_an_explosion_hit() {
        let tick = TICK_HZ as f32;
        let hooked = ShotLook { impact_sprite: Some("Spark9".into()), impact_size_factor: Some(1.5), impact_duration: Some(0.5), ..Default::default() };
        // Before: the factor on top of the engine's (twice this size).
        assert_eq!(impact_spec(&beam(hooked.clone(), None), 4.0), Some(FlareSpec { sprite: "spark9".into(), half: 4.0 * 1.5, life: 0.5 * tick }));
        assert_eq!(impact_spec(&beam(hooked, Some("bang")), 4.0), None);
        // A hook profile without the keys: the defaults the reader fills in keep the stock particle.
        let plain = ShotLook { impact_size_factor: Some(ShotLook::DEFAULT_IMPACT_SIZE_FACTOR), impact_duration: Some(ShotLook::DEFAULT_IMPACT_DURATION), ..Default::default() };
        assert_eq!(impact_spec(&beam(plain, None), 4.0), Some(FlareSpec { sprite: IMPACT_SPRITE.into(), half: 4.0 * IMPACT_SIZE_FACTOR, life: IMPACT_LIFE * tick }));
        // No hook: the keys are not read, and an explosionHit (never read there either) changes nothing.
        let stock = impact_spec(&beam(ShotLook::default(), Some("bang")), 4.0);
        assert_eq!(stock, Some(FlareSpec { sprite: IMPACT_SPRITE.into(), half: 4.0 * IMPACT_SIZE_FACTOR, life: IMPACT_LIFE * tick }));
    }
}
