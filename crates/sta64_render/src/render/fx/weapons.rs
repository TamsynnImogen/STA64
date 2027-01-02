//! Weapon FX (RND-09): beams, bolts, cones and muzzle flashes from
//! `SimEvent::Fired`, removed on expiry or `Hit`.
//!
//! Aligned with Armada II Refit's ordnance module (`render3d/mods/ordnance`): the
//! look is its `fx_ps` shader ported to WGSL (`quad.wesl`: the beam's core and glow
//! profile, flowing pulses, helix strands and crackle; the bolt with its tail and
//! rays; the flare; the tractor cone's fans and vapour) and its recipes
//! (`ordnance.ini`, by the weapon's ODF name, [`super::recipe`]). Refit leaves the
//! ordinary phasers and torpedoes to stock's sprites and lights them only
//! (`lights.rs`); with no sprites here they take the recipe defaults of their kind, in
//! a colour from the weapon's class and effect name, else its ODF `lightColor`.
//!
//! - **Beam** (`WeaponKind::Beam`, or a recipe of kind beam/cone): a ribbon from the
//!   shooter to the target, both followed live each frame, `duration` ticks long.
//!   Brightness rises over the recipe's `FadeIn` and falls over the last 0.25 s (the
//!   phaser lights' envelope). The beam ends at once when its shooter is gone, and falls
//!   off over that last 0.25 s when its target unit is gone, rather than hanging at the
//!   last ends for the rest of the lifespan. A flare sits at the emitter (`Emitter` half widths) and
//!   at the impact (`Impact`), as in Refit's `Fx::beam`.
//! - **Cone** (recipe `Kind=cone`: tractor, holding, assimilation beams): Refit's
//!   fans-and-vapour cone, `Spread` of the target's radius wide at the target. The
//!   view has no target radius here, so the cone is Refit's fallback shape without a
//!   target: an eighth as wide as it is long.
//! - **Projectile**: a bolt flying from the firing point to the target's (live,
//!   interpolated) position. The sim's shots are not in the view, so flight time is
//!   derived at fire time as distance / `shot_speed` (the sim hits on arrival) and
//!   progress is linear in anim time; removed on the matching `Hit` or at arrival.
//! - **Muzzle flash**: a flare at the shooter for every shot, for Refit's
//!   `MuzzleTime` (0.5 s), standing in for its muzzle light. Under the Stock look a shot with a stock
//!   drawing takes none of this (its muzzle and impact flares are `stock_flares.rs`'s); only a point-defence
//!   shot, which has no stock drawing yet and would show nothing, keeps the flash (INTERIM), and a phaser
//!   class shot that falls back to this drawing (no `Sprite`, say) keeps its flash too.
//! - **Stock shots** (`stock_shots.rs`): under the Stock look a class with a stock drawing is
//!   spawned there instead, and nothing of the above is.
//! - Point-defence shots only flash.
//!
//! Shots leave the shooter's centre: the view has no hardpoint positions yet (the sim
//! has none either). The fire tick is `AnimClock::tick()` when the message is read,
//! exact at one tick per frame or fewer.
//!
//! All time is [`AnimClock`].

use bevy::prelude::*;
use sta_content::WeaponKind;
use sta_sim::command::Target;
use sta_sim::{ContentKey, EntityId, SimEvent, TICK_HZ, Tick};

use super::quad::{self, FxQuadMaterial, Look};
use super::recipe::{OrdnanceRecipes, Recipe, Shape};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

/// Ticks a muzzle flash lasts: Refit's `MuzzleTime`, 0.5 s.
pub const FLASH_TICKS: Tick = TICK_HZ as Tick / 2;
/// Seconds a beam fades over at its end (Refit's phaser lights, `Lighting.ini`).
const BEAM_FALL: f32 = 0.25;
/// Refit's `Fx::beam` flare: core sharpness and the star's.
const FLARE_CORE: f32 = 30.0;
const FLARE_STAR_SHARP: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FxKind {
    Beam,
    Projectile,
    /// The emitter's flare, the muzzle.
    Flash,
    /// The flare where a beam lands.
    Impact,
}

/// One weapon effect. Tests key on `(shooter, weapon, kind, fired)`, never
/// on the Bevy `Entity`.
#[derive(Component, Debug, Clone)]
pub struct WeaponFx {
    pub kind: FxKind,
    pub shooter: EntityId,
    pub weapon: ContentKey,
    pub target: Target,
    pub fired: Tick,
    /// Ticks the effect lives.
    pub life: f32,
    /// Where it started, in render space (projectiles).
    start: Vec3,
    /// Last known ends, kept when a unit disappears.
    from: Vec3,
    to: Vec3,
    recipe: Recipe,
    look: Look,
    seed: f32,
    native_mount: Option<u8>,
    /// The target hardpoint node chosen for a tractor beam model (`tractor_bm`); `None` for every other effect
    /// (which ends at the target's centre).
    target_node: Option<Entity>,
    /// The target (a unit) has gone: the beam is falling off from there.
    target_lost: bool,
    sustained_slot: Option<u8>,
    /// The shooter was one the client did not draw at the fire (#1145): the muzzle flare is drawn only while the ground
    /// where it starts is in sight, and so is the shot itself in the games `StockShots::shot_in_sight` names. Interim:
    /// the original's rule for the flare is not established.
    hidden_shooter: bool,
    /// The flare where a beam lands (`FxKind::Impact`) on a target the client does not draw (#1145): shown only while
    /// the ground under the impact point is in sight. Interim, like `hidden_shooter`.
    hidden_target: bool,
    /// A nanite shot's `rollRate`: its bolt's rays turn by the shot's roll ([`sta_content::ShotLook::roll`]) instead of
    /// the recipe's steady `Spin`.
    roll_rate: Option<f32>,
    /// Seconds into the flight since when the shot has had no target unit (0: fired at a point; `None`: it still
    /// has one), for its roll.
    untargeted_since: Option<f32>,
}

impl WeaponFx {
    /// Where the effect starts now (render space).
    #[cfg(test)]
    pub fn origin(&self) -> Vec3 {
        self.from
    }

    /// Where the effect ends now (render space).
    #[cfg(test)]
    pub fn end(&self) -> Vec3 {
        self.to
    }

    /// Where the shot's ordnance is at game tick `now`, for its light (`special_lights`): the head of a shot in flight,
    /// the start of a beam; a flare is none.
    pub(super) fn light_place(&self, now: f64) -> Option<Vec3> {
        match self.kind {
            FxKind::Projectile => Some(self.start.lerp(self.to, ((now - self.fired as f64) as f32 / self.life).clamp(0.0, 1.0))),
            FxKind::Beam => Some(self.from),
            FxKind::Flash | FxKind::Impact => None,
        }
    }

    /// Whether its shooter is one the client does not draw.
    pub(super) fn hidden_shooter(&self) -> bool {
        self.hidden_shooter
    }
}

/// Opacity 0..1, applied to the material when there is one.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FxAlpha(pub f32);

pub struct WeaponFxPlugin;

impl Plugin for WeaponFxPlugin {
    fn build(&self, app: &mut App) {
        // RND-28: the recipes a mod's mounted files lay over Refit's, read as the files
        // are mounted (`ordnance/ordnance.ini`, D12).
        // RND-29: a freighter's mining beam is drawn as a shot of its mining weapon, from where it orbits.
        app.add_plugins(super::super::mining::MiningPlugin).add_plugins(super::super::orbital_beam::OrbitalBeamPlugin);
        // The Stock look's shots (#1041): registers `Effect::Shots` as having a stock version.
        app.add_plugins(super::stock_shots::StockShotsPlugin);
        app.add_plugins(super::a1::A1FxPlugin);
        // The computer override's visual (sweep slice R5), drawn through the ordnance models `a1.rs` attaches.
        app.add_plugins((super::override_visual::OverrideVisualPlugin, super::commando_fall::CommandoFallPlugin));
        // The model on the target of a micro-organism drain or a psionic disruption, the same way.
        app.add_plugins(super::held_models::HeldModelPlugin);
        // The black hole creator's and flux wave's growing models (#1989), drawn through the same ordnance models.
        app.add_plugins(super::scaled_ordnance::ScaledOrdnancePlugin);
        // The colonizer pods on their way to a planet, drawn through the same ordnance models.
        app.add_plugins(super::colony_pods::ColonyPodPlugin);
        // The Stock look's shield hit (#1041): registers `Effect::ShieldHits`, hooked into the stock beams and shots.
        app.add_plugins(super::stock_shield_hits::StockShieldHitsPlugin);
        // The Stock look's shields-down effect (#1041), under the same gate.
        app.add_plugins(super::stock_shields_down::StockShieldsDownPlugin);
        // The Stock look's special-weapon bubbles on Armada I targets (#1476), under `Effect::SpecialWeapons`.
        app.add_plugins(super::stock_bubbles::StockBubblesPlugin);
        app.init_resource::<OrdnanceRecipes>().add_systems(
            Update,
            load_recipes.run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>).before(spawn_fx),
        );
        app.add_systems(
            Update,
            (spawn_fx, update_fx, attach_visuals, super::mining_beam::attach_models.run_if(super::mining_beam::can_attach), apply_alpha)
                .chain()
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

/// A colour from the weapon's class and effect name, as the stock effects read.
fn name_colour(class: &str, fx: Option<&str>) -> Option<Vec3> {
    let s = format!("{class} {}", fx.unwrap_or("")).to_ascii_lowercase();
    Some(if s.contains("disruptor") {
        Vec3::new(0.2, 1.0, 0.3)
    } else if s.contains("polaron") {
        Vec3::new(0.7, 0.4, 1.0)
    } else if s.contains("torpedo") {
        Vec3::new(0.3, 0.6, 1.0)
    } else if s.contains("phaser") || s.contains("beam") {
        Vec3::new(1.0, 0.45, 0.2)
    } else {
        return None;
    })
}

/// The recipe a weapon draws with: Refit's, by ODF name, else its kind's defaults in
/// the weapon's colour (class and effect name, else the ODF's `lightColor`: three
/// numbers, 0..1 or 0..255).
fn recipe_for(def: &sta_content::WeaponDef, recipes: &OrdnanceRecipes) -> Recipe {
    // By the weapon's ODF name, else by its ordnance class (`minebm`, `tracbm`: one recipe
    // for every weapon of the class).
    if let Some(r) = recipes.0.get(&def.odf.to_ascii_lowercase()).or_else(|| recipes.0.get(&def.class.0)) {
        return r.clone();
    }
    let shape = if def.kind == WeaponKind::Beam || def.colonize_beam.is_some() { Shape::Beam } else { Shape::Bolt };
    let mut r = Recipe::new(shape);
    let light: Vec<f32> = def.raw.list("lightColor").iter().filter_map(|t| t.trim_end_matches(['f', 'F', ';']).parse().ok()).collect();
    let odf = match light[..] {
        [r, g, b, ..] if r.max(g).max(b) > 0.0 => Some(Vec3::new(r, g, b) / if r.max(g).max(b) > 1.0 { 255.0 } else { 1.0 }),
        _ => None,
    };
    if let Some(c) = name_colour(&def.class.0, def.fx.as_deref()).or(odf) {
        r.col = c;
        r.core = c.lerp(Vec3::ONE, 0.85);
    }
    r
}

/// The turn of a bolt's rays, radians: a nanite shot's roll `age` seconds into its flight ([`sta_content::ShotLook::roll`]),
/// steady while it has a target; once it has none, taking STA64's sim tick as the original's game update (INTERIM: the
/// original's update length is a bench question, #1772). Any other shot turns steadily by its recipe's `spin` on the
/// game clock `now`.
pub(super) fn bolt_spin(roll_rate: Option<f32>, spin: f32, now: f32, age: f32, untargeted_since: Option<f32>) -> f32 {
    match roll_rate {
        Some(rate) => sta_content::ShotLook::roll_at(rate, age, TICK_HZ as f32, untargeted_since),
        None => now * spin,
    }
}

pub(super) fn point(link: &SimLink, id: EntityId, alpha: f32) -> Option<Vec3> {
    link.interpolate(id, alpha).map(|(p, _)| to_bevy(p))
}

/// How far a unit is drawn from its sim place ([`super::super::mining`]).
pub(super) fn shifted(offsets: &Option<Res<super::super::mining::VisualOffsets>>, id: EntityId) -> Vec3 {
    offsets.as_ref().and_then(|o| o.0.get(&id)).copied().unwrap_or(Vec3::ZERO)
}

fn target_point(link: &SimLink, offsets: &Option<Res<super::super::mining::VisualOffsets>>, t: &Target, alpha: f32) -> Option<Vec3> {
    match t {
        Target::Entity(id) => point(link, *id, alpha).map(|p| p + shifted(offsets, *id)),
        Target::Point(p) => Some(to_bevy(p.to_f32())),
        _ => None,
    }
}

/// A per-shot seed in 0..10.23, as Refit's `(hash & 1023) * 0.01`.
pub(super) fn shot_seed(shooter: EntityId, weapon: ContentKey, tick: Tick) -> f32 {
    let mut h = 0x811c_9dc5u32;
    for x in [shooter.0, weapon.0, tick as u32] {
        h = (h ^ x).wrapping_mul(0x0100_0193);
        h ^= h >> 15;
    }
    (h & 1023) as f32 * 0.01
}

fn load_recipes(vfs: Res<crate::shared::mounted::Mounted>, mut recipes: ResMut<OrdnanceRecipes>) {
    *recipes = OrdnanceRecipes::from_vfs(&vfs.0);
}

/// The special slot of a sustained special beam of `def` fired from mount `hardpoint`: the beam lasts while the
/// special in that slot runs (`sta_sim::specials::a1_special_active`). So does a shot of a bio pulse, which ends with
/// the pulse (read from the executable, static). `None` for every other weapon.
pub(super) fn sustained_slot(db: &sta_content::ContentDb, link: &SimLink, def: &sta_content::WeaponDef, shooter: EntityId, hardpoint: u8) -> Option<u8> {
    (def.bio_pulse_shot || def.a2_special.is_some_and(|s| s.effect.sustained_beam())).then_some(()).and_then(|()| {
        let unit = link.curr().unit(shooter)?;
        let craft = db.unit(unit.def)?;
        sta_sim::specials::specials_indexed_in_view(db, craft, link.curr(), shooter)
            .position(|(index, _, _)| index == usize::from(hardpoint))
            .and_then(|slot| u8::try_from(slot).ok())
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_fx(
    mut cmds: Commands,
    offsets: Option<Res<super::super::mining::VisualOffsets>>,
    mut msgs: MessageReader<SimMsg>,
    mut mining: MessageReader<super::super::mining::MiningShot>,
    recipes: Res<OrdnanceRecipes>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    live: Query<(Entity, &WeaponFx)>,
    stock: super::stock_shots::StockShots,
    sprites: Res<super::stock_shots::ShotSprites>,
    mut particles: ResMut<super::stock_flares::NodeParticles>,
    mut cannon_muzzles: Local<std::collections::BTreeMap<(EntityId, ContentKey, u8), Entity>>,
) {
    if link.is_added() {
        cannon_muzzles.clear();
    }
    cannon_muzzles.retain(|(unit, _, _), _| link.curr().unit(*unit).is_some());
    let alpha = clock.alpha();
    // A freighter's mining beam is drawn as a shot but is not one for anyone else.
    let mined: Vec<SimEvent> = mining
        .read()
        .map(|s| SimEvent::Fired { shooter: s.shooter, weapon: s.weapon, hardpoint: 0, target: Target::Entity(s.node) })
        .collect();
    let batch: Vec<&SimEvent> = msgs.read().map(|m| &m.0).collect();
    // The hit location each Armada II family shot rolled when it was made, which its drawing aims at,
    // and the nodes the simulation chose for it.
    let rolled = shot_rolls(&batch);
    for (index, (ev, fired)) in batch.into_iter().map(|ev| (ev, true)).chain(mined.iter().map(|m| (m, false))).enumerate() {
        match ev {
            SimEvent::CannonMuzzleReset { shooter, weapon, hardpoint } => {
                cannon_muzzles.remove(&(*shooter, *weapon, *hardpoint));
            }
            SimEvent::Fired { shooter, weapon, hardpoint, target } => {
                let Some(def) = content.0.weapon(*weapon) else { continue };
                // Tracked A1 ordnance is drawn from its persistent world-view pose.
                // Fired remains available to the audio and gameplay readers.
                if super::a1::tracked_kind(content.0.profile(), def).is_some_and(|kind| !super::a1::flies_past(kind, target)) { continue; }
                // Under the Stock look some specials draw nothing at the fire (`a1::nothing_at_fire`).
                if stock.special_weapons_stock() && super::a1::nothing_at_fire(def) { continue; }
                // A probe is drawn from its row in the view (`probes`).
                if def.probe.is_some() { continue; }
                // A shooter drawn off its sim place (an orbiting miner) shoots from where it is drawn.
                let native_muzzle = stock.native_muzzle(&link, *shooter, *hardpoint);
                let from = native_muzzle.or_else(|| point(&link, *shooter, alpha));
                let Some(from) = from.map(|p| p + shifted(&offsets, *shooter)) else { continue };
                // A target the shot has just killed is gone from this tick's view: its last place
                // is in the one before, so the killing beam still reaches it.
                let to = target_point(&link, &offsets, target, alpha)
                    .or_else(|| match target {
                        Target::Entity(id) => link.prev().unit(*id).map(|u| to_bevy(u.pos.to_f32())),
                        _ => None,
                    })
                    .unwrap_or(from);
                // Every Fleet Operations hook build has the cannon class and `HardpointShift` (read from
                // the hooks, static).
                let cannon = content.0.profile().has_fo_hook()
                    && (def.fleet_policy.shift_hardpoint
                        || def.raw.class_label().is_some_and(|class| class.eq_ignore_ascii_case("cannonimp")));
                let roll = if fired { rolled.get(&index).copied().unwrap_or_default() } else { ShotRoll::default() };
                // The node the simulation fired from (`ShotNodes`), `HardpointShift`
                // alternation included; without it the drawing's own choice.
                let fired_from = roll.firing.and_then(|index| {
                    let unit = content.0.unit(link.curr().unit(*shooter)?.def)?;
                    stock.firing_muzzle(*shooter, unit, *hardpoint, index)
                });
                let muzzle = if fired_from.is_some() {
                    fired_from
                } else if cannon {
                    let key = (*shooter, *weapon, *hardpoint);
                    let shifted = def.fleet_policy.shift_hardpoint && matches!(target, Target::Entity(_));
                    let previous = if shifted { cannon_muzzles.get(&key).copied() } else { None };
                    let chosen = link.curr().unit(*shooter).and_then(|u| content.0.unit(u.def))
                        .and_then(|unit| stock.cannon_muzzle(*shooter, unit, *hardpoint, to - from, previous));
                    if shifted && let Some((node, _)) = chosen {
                        cannon_muzzles.insert(key, node);
                    }
                    chosen
                } else {
                    None
                };
                // Mining visuals synthesise shots without a firing notification.
                // A missing mount or sprite only suppresses the extra flash.
                if fired && let Some(flash) = sprites.flash(*weapon) {
                    use super::stock_flares::{Anchor, Flare, FlareKind};
                    let anchor = if native_muzzle.is_some() {
                        Some(Anchor::NativeMount(*hardpoint))
                    } else {
                        muzzle.or_else(|| {
                            let unit = content.0.unit(link.curr().unit(*shooter)?.def)?;
                            stock.muzzle_offset(*shooter, unit, *hardpoint)
                        }).map(|(node, _)| Anchor::Node(Some(node)))
                    };
                    if let Some(anchor) = anchor {
                        particles.spawn(&mut cmds, Flare {
                            kind: FlareKind::Muzzle,
                            object: *shooter,
                            sprite: flash.sprite.clone(),
                            half: flash.size,
                            colour: Vec3::from_array(flash.color),
                            born: clock.now() * TICK_HZ as f64,
                            life: flash.duration * TICK_HZ as f32,
                            anchor,
                            at: from,
                            shown: false,
                        });
                    }
                }
                if stock.try_spawn(&mut cmds, &link, &clock, &offsets, def, *shooter, *weapon, *hardpoint, target, muzzle, roll) {
                    continue;
                }
                let from = from + muzzle.map_or(Vec3::ZERO, |(_, offset)| offset);
                let recipe = recipe_for(def, &recipes);
                let seed = shot_seed(*shooter, *weapon, clock.tick());
                let sustained_slot = sustained_slot(&content.0, &link, def, *shooter, *hardpoint);
                // A model beam's own model replaces the recipe (`mining_beam`): a beam however the recipe is shaped.
                let model_beam = super::mining_beam::draws_model(stock.look(), def);
                // The tractor beam ends on the target hardpoint its weapon picked (falling back to the target's centre
                // when the model has none); the other model beams end at the target's centre.
                let target_node = (model_beam && def.class.0 == super::mining_beam::TRACTOR_BEAM_CLASS)
                    .then(|| stock.resolve_target_node(&link, &content.0, target, to, from, seed, roll))
                    .flatten();
                let to = to + match (target_node, target) {
                    (Some(node), Target::Entity(id)) => stock.node_offset(*id, node).unwrap_or(Vec3::ZERO),
                    _ => Vec3::ZERO,
                };
                let mk = |kind, life: f32, look: Look| WeaponFx {
                    kind,
                    shooter: *shooter,
                    weapon: *weapon,
                    target: *target,
                    fired: clock.tick(),
                    life,
                    start: from,
                    from,
                    to,
                    recipe: recipe.clone(),
                    look,
                    seed,
                    native_mount: native_muzzle.map(|_| *hardpoint),
                    target_node: (kind == FxKind::Beam).then_some(target_node).flatten(),
                    target_lost: false,
                    sustained_slot,
                    roll_rate: def.look.roll_rate,
                    untargeted_since: (!matches!(target, Target::Entity(_))).then_some(0.0),
                    hidden_shooter: !matches!(kind, FxKind::Impact) && !stock.client_draws(*shooter),
                    hidden_target: matches!(kind, FxKind::Impact) && !matches!(target, Target::Entity(id) if stock.client_draws(*id)),
                };
                // Refit's emitter flare: `Fx::flare` at the start, `Emitter` half widths.
                let flare = Look::flare(recipe.col, FLARE_CORE, 3.5, recipe.star, FLARE_STAR_SHARP, 0.0, 20.0, seed);
                // Under the Stock look only a class the original gives a muzzle flare gets one (`stock_shots`).
                if stock.look() != crate::render::profile::RenderProfile::Stock || super::stock_shots::has_muzzle_flare(super::stock_shots::drawing_class(def)) || def.kind == WeaponKind::PointDefence {
                    cmds.spawn((mk(FxKind::Flash, FLASH_TICKS as f32, flare), FxAlpha(1.0), Transform::from_translation(from)));
                }
                let per_tick = def.shot_speed.to_f32() / TICK_HZ as f32;
                let flight = if per_tick > 0.0 { (from.distance(to) / per_tick).ceil().max(1.0) } else { 1.0 };
                match def.kind {
                    WeaponKind::PointDefence => {}
                    WeaponKind::Projectile if recipe.shape == Shape::Bolt && def.colonize_beam.is_none() && !model_beam => {
                        cmds.spawn((mk(FxKind::Projectile, flight, Look::new(quad::K_BOLT, recipe.col)), FxAlpha(0.0), Transform::from_translation(from)));
                    }
                    // A beam weapon runs its ribbon for `duration`; a recipe of beam or
                    // cone kind on a shot the sim resolves on arrival, for its flight.
                    _ => {
                        // A mining beam (ordnance class `minebm`) is a projectile kind with a `lifeSpan`: it is drawn for that long, as the sim's income window counts it.
                        let life = if let Some(beam) = def.colonize_beam {
                            beam.duration.max(1) as f32
                        } else if def.kind == WeaponKind::Beam || (def.duration > 0 && def.class.0 == sta_content::weapon::MINING_BEAM_CLASS) {
                            def.duration.max(1) as f32
                        } else if let Some(life) = def.look.life_span.filter(|l| model_beam && *l > 0.0) {
                            // The hologram generator's beam shows for its ordnance's `lifeSpan` (read from the executable, static).
                            (life * TICK_HZ as f32).max(1.0)
                        } else {
                            flight
                        };
                        let kind = if recipe.shape == Shape::Cone { quad::K_CONE } else { quad::K_BEAM };
                        cmds.spawn((mk(FxKind::Beam, life, Look::new(kind, recipe.col)), FxAlpha(0.0), Transform::from_translation(from.midpoint(to))));
                        cmds.spawn((mk(FxKind::Impact, life, flare), FxAlpha(0.0), Transform::from_translation(to)));
                    }
                }
            }
            SimEvent::Hit { target, by, weapon, .. } => {
                // Under the Stock look an Engine Overload hit starts its beam at the target (`a1::beam_per_hit`).
                if stock.special_weapons_stock()
                    && let Some(def) = content.0.weapon(*weapon).filter(|d| super::a1::beam_per_hit(d))
                {
                    let hardpoint = stock.nearest_hardpoint(&link, *by, def, *target, alpha);
                    stock.try_spawn(&mut cmds, &link, &clock, &offsets, def, *by, *weapon, hardpoint, &Target::Entity(*target), None, ShotRoll::default());
                }
                // The earliest matching shot in flight has arrived.
                let hit = live
                    .iter()
                    .filter(|(_, f)| f.kind == FxKind::Projectile && f.shooter == *by && f.weapon == *weapon && f.target == Target::Entity(*target))
                    .min_by_key(|(_, f)| f.fired);
                if let Some((e, _)) = hit {
                    cmds.entity(e).try_despawn();
                }
            }
            _ => {}
        }
    }
}

/// The beam's brightness envelope: up over `fade_in` seconds, down over the last
/// [`BEAM_FALL`].
fn envelope(age: f32, life: f32, fade_in: f32) -> f32 {
    let t = TICK_HZ as f32;
    ((age / t) / fade_in).clamp(0.0, 1.0) * (((life - age) / t) / BEAM_FALL).clamp(0.0, 1.0)
}

#[allow(clippy::type_complexity)]
pub(super) fn update_fx(
    stock: super::stock_shots::StockShots,
    mut cmds: Commands,
    offsets: Option<Res<super::super::mining::VisualOffsets>>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut q: Query<(Entity, &mut WeaponFx, &mut Transform, &mut FxAlpha, Option<&super::mining_beam::ModelBeam>, Option<&mut Visibility>)>,
) {
    let now_ticks = clock.now() * TICK_HZ as f64;
    let alpha = clock.alpha();
    let eye = camera.single().ok().map(|c| c.translation());
    for (e, mut fx, mut tf, mut a, model_beam, visibility) in &mut q {
        let age = (now_ticks - fx.fired as f64) as f32;
        if age >= fx.life || fx.sustained_slot.is_some_and(|slot| {
            !sta_sim::specials::a1_special_active(link.curr(), fx.shooter, slot)
        }) {
            cmds.entity(e).try_despawn();
            continue;
        }
        // What a shot hangs on is its shooter: with it gone the beam, its far flare and the
        // muzzle flare end at once; with the target gone the beam has nothing to hit and
        // falls off over the phaser's last quarter second instead of hanging at the last
        // end for the rest of the ordnance's `lifespan`. Assumed, not measured: how long
        // the original engine keeps a beam after its owner or target dies (Refit's
        // `shot_parties` treats a gone one as none). Shots in flight keep flying.
        let shooter_at = point(&link, fx.shooter, alpha);
        if shooter_at.is_none() && matches!(fx.kind, FxKind::Beam | FxKind::Impact | FxKind::Flash) {
            cmds.entity(e).try_despawn();
            continue;
        }
        if matches!(fx.kind, FxKind::Beam | FxKind::Impact)
            && !fx.target_lost
            && matches!(fx.target, Target::Entity(id) if point(&link, id, alpha).is_none())
        {
            // A model beam (`mining_beam`) has no fade of its own: it ends the moment its target is gone (read from the
            // executable, static).
            if model_beam.is_some() {
                cmds.entity(e).try_despawn();
                continue;
            }
            fx.target_lost = true;
            fx.life = fx.life.min(age + BEAM_FALL * TICK_HZ as f32);
        }
        let k = (age / fx.life).clamp(0.0, 1.0);
        if let Some(p) = shooter_at {
            let p = fx.native_mount.and_then(|slot| stock.native_muzzle(&link, fx.shooter, slot)).unwrap_or(p);
            fx.from = p + shifted(&offsets, fx.shooter);
        }
        if let Some(p) = target_point(&link, &offsets, &fx.target, alpha) {
            let offset = match (fx.target_node, fx.target) {
                (Some(node), Target::Entity(id)) => stock.node_offset(id, node).unwrap_or(Vec3::ZERO),
                _ => Vec3::ZERO,
            };
            fx.to = p + offset;
        }
        let r = fx.recipe.clone();
        match fx.kind {
            FxKind::Beam if model_beam.is_some() => {
                // The ordnance's own model, from the firing point to the target (`mining_beam`).
                let m = model_beam.expect("checked");
                // A pose that draws nothing hides the model below.
                let pose = super::mining_beam::beam_transform(fx.from, fx.to, m.radius, m.length);
                a.0 = if pose.is_some() { 1.0 } else { 0.0 };
                if let Some(pose) = pose {
                    *tf = pose;
                }
            }
            FxKind::Beam => {
                let d = fx.to - fx.from;
                let len = d.length().max(1e-3);
                let hw = r.width * 0.5;
                if r.shape == Shape::Cone {
                    // Refit's no-target cone: an eighth as wide as long, `Spread` of it.
                    let tr = (len * 0.125).max(r.width);
                    let hw1 = (r.spread * tr).max(hw);
                    let s_end = 1.0 + r.beyond * tr / len;
                    let end = fx.from + d / len * (len * s_end);
                    *tf = quad::ribbon(eye, fx.from, end, hw1, 0.0);
                    fx.look.len = len / hw1;
                    fx.look.col2 = Vec3::new(s_end, 0.0, 0.0);
                    fx.look.extra = hw / hw1;
                    fx.look.p3 = Vec4::new(r.fans[0].clamp(0.0, 4.0), r.fans[1].clamp(0.0, 1.0), r.fans[2], r.edge_px);
                    fx.look.p4 = Vec4::new(r.vapour[0].clamp(0.0, 1.0), r.vapour[1], r.vapour[2], r.fall);
                } else {
                    // Capped at both ends by a half width, as `Fx::beam`.
                    *tf = quad::ribbon(eye, fx.from, fx.to, hw, hw);
                    fx.look.len = len / hw;
                    fx.look.col2 = r.core;
                    fx.look.p3 = Vec4::new(r.core_w, r.flow[0], r.flow[1], r.flow[2]);
                    fx.look.p4 = Vec4::new(r.helix[0], r.helix[1], r.helix[2], r.crackle);
                }
                fx.look.seed = fx.seed;
                a.0 = envelope(age, fx.life, r.fade_in);
            }
            FxKind::Projectile => {
                if fx.roll_rate.is_some()
                    && fx.untargeted_since.is_none()
                    && matches!(fx.target, Target::Entity(id) if point(&link, id, alpha).is_none())
                {
                    fx.untargeted_since = Some(age / TICK_HZ as f32);
                }
                let at = fx.start.lerp(fx.to, k);
                let dir = (fx.to - fx.start).normalize_or(Vec3::Z);
                let rad = r.size;
                *tf = quad::ribbon(eye, at - dir * rad * r.tail, at + dir * rad, rad, 0.0);
                fx.look.len = r.tail;
                fx.look.col2 = r.core;
                fx.look.seed = fx.seed;
                fx.look.p3 = Vec4::new(18.0, 3.0, r.rays, bolt_spin(fx.roll_rate, r.spin, clock.now() as f32, age / TICK_HZ as f32, fx.untargeted_since) + fx.seed);
                a.0 = ((age / TICK_HZ as f32) / r.fade_in).clamp(0.0, 1.0);
            }
            FxKind::Flash => {
                let h = if r.shape == Shape::Bolt { r.size * 1.5 } else { r.emitter * r.width * 0.5 };
                *tf = quad::billboard(eye, fx.from, Vec2::splat(h));
                a.0 = (1.0 - k) * (1.0 - k);
            }
            FxKind::Impact => {
                let h = if r.shape == Shape::Bolt { r.size } else { r.impact * r.width * 0.5 };
                *tf = quad::billboard(eye, fx.to, Vec2::splat(h));
                a.0 = envelope(age, fx.life, r.fade_in);
            }
        }
        // #1145: what must not be seen is not drawn, and the layers no longer cover a shot over ground the player has
        // not seen. The flares at the two ends follow the unit they are on, the shot its own rule.
        let seen = match fx.kind {
            FxKind::Beam => stock.shot_in_sight(&link, fx.shooter, &fx.target, fx.hidden_shooter, fx.from),
            FxKind::Projectile => stock.shot_in_sight(&link, fx.shooter, &fx.target, fx.hidden_shooter, fx.start.lerp(fx.to, k)),
            FxKind::Flash => !fx.hidden_shooter || stock.ground_in_sight(fx.from),
            FxKind::Impact => !fx.hidden_target || stock.ground_in_sight(fx.to),
        };
        if !seen {
            a.0 = 0.0;
        }
        // A model has no opacity to take: it is hidden as a whole.
        if let (Some(_), Some(mut visibility)) = (model_beam, visibility) {
            visibility.set_if_neq(if a.0 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
}

/// Mesh and material for new effects, when the render assets exist (not in
/// windowless tests).
fn attach_visuals(
    mut cmds: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mats: Option<ResMut<Assets<FxQuadMaterial>>>,
    mut quad_mesh: Local<Option<Handle<Mesh>>>,
    new: Query<(Entity, &WeaponFx), Added<WeaponFx>>,
) {
    let (Some(mut meshes), Some(mut mats)) = (meshes, mats) else { return };
    if new.is_empty() {
        return;
    }
    let mesh = quad_mesh.get_or_insert_with(|| meshes.add(quad::rectangle())).clone();
    for (e, fx) in &new {
        cmds.entity(e).try_insert((Mesh3d(mesh.clone()), MeshMaterial3d(mats.add(quad::material(&fx.look)))));
    }
}

fn apply_alpha(clock: Res<AnimClock>, mats: Option<ResMut<Assets<FxQuadMaterial>>>, q: Query<(&WeaponFx, &FxAlpha, &MeshMaterial3d<FxQuadMaterial>)>) {
    let Some(mut mats) = mats else { return };
    let t = quad::shader_clock(clock.now());
    for (fx, a, m) in &q {
        // Refit's flares are drawn at 0.6 of the beam's brightness.
        let share = if matches!(fx.kind, FxKind::Flash | FxKind::Impact) { 0.6 } else { 1.0 };
        let flicker = fx.recipe.flicker_at(t, fx.seed);
        quad::drive(&mut mats, &m.0, &fx.look, fx.recipe.bright * share * a.0 * flicker, t);
    }
}

/// What the simulation chose for one shot when it was made (the original games): the hit location
/// it rolled, the node of its weapon it leaves from and the node of the location it flies to; and
/// whether the shot missed its hit roll (`SimEvent::ShotMissed`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ShotRoll {
    pub(super) location: Option<u8>,
    pub(super) firing: Option<u16>,
    pub(super) aim: Option<u16>,
    pub(super) missed: bool,
}

/// What each `Fired` of `batch` chose, by the `Fired`'s place in the batch. The simulation sends
/// a shot's `HitLocationRolled`, `ShotNodes` and `ShotMissed` after its `Fired` and before the next
/// `Fired` of that mount at that target, so two shots of one mount at one target in the same batch
/// each keep their own (a shot that missed rolls no location). A shot at a point names no target there.
fn shot_rolls(batch: &[&SimEvent]) -> std::collections::BTreeMap<usize, ShotRoll> {
    let mut last_fired = std::collections::BTreeMap::new();
    let mut rolled: std::collections::BTreeMap<usize, ShotRoll> = std::collections::BTreeMap::new();
    for (index, ev) in batch.iter().enumerate() {
        match ev {
            SimEvent::Fired { shooter, weapon, hardpoint, target } => {
                let target = match target {
                    Target::Entity(id) => *id,
                    // A point, no target, or a kind added later: `ShotNodes` names no unit for it.
                    _ => EntityId::NONE,
                };
                last_fired.insert((*shooter, *weapon, *hardpoint, target), index);
            }
            SimEvent::HitLocationRolled { shooter, weapon, hardpoint, target, location } => {
                if let Some(&fired) = last_fired.get(&(*shooter, *weapon, *hardpoint, *target)) {
                    rolled.entry(fired).or_default().location = Some(*location);
                }
            }
            SimEvent::ShotNodes { shooter, weapon, hardpoint, target, firing, aim } => {
                if let Some(&fired) = last_fired.get(&(*shooter, *weapon, *hardpoint, *target)) {
                    let roll = rolled.entry(fired).or_default();
                    (roll.firing, roll.aim) = (*firing, *aim);
                }
            }
            SimEvent::ShotMissed { shooter, weapon, hardpoint, target } => {
                if let Some(&fired) = last_fired.get(&(*shooter, *weapon, *hardpoint, *target)) {
                    rolled.entry(fired).or_default().missed = true;
                }
            }
            _ => {}
        }
    }
    rolled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::configure_sets;
    use crate::sim_link::SimLinkPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::PlayerId;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;
    use std::time::Duration;

    type Row = ((u32, u32, FxKind, Tick), [u32; 3], [u32; 3], u32);

    #[test]
    fn two_shots_of_one_mount_at_one_target_in_one_batch_keep_their_own_locations() {
        let (shooter, target, weapon) = (EntityId(1), EntityId(2), ContentKey(7));
        let fired = SimEvent::Fired { shooter, weapon, hardpoint: 0, target: Target::Entity(target) };
        let rolled = |location| SimEvent::HitLocationRolled { shooter, weapon, hardpoint: 0, target, location };
        let nodes = |firing, aim| SimEvent::ShotNodes { shooter, weapon, hardpoint: 0, target, firing: Some(firing), aim };
        let (first, second, missed) = (rolled(2), rolled(6), fired.clone());
        let (first_nodes, missed_nodes, second_nodes) = (nodes(1, Some(3)), nodes(0, None), nodes(2, Some(0)));
        let told = SimEvent::ShotMissed { shooter, weapon, hardpoint: 0, target };
        let batch = [&fired, &first, &first_nodes, &missed, &missed_nodes, &told, &fired, &second, &second_nodes];
        let rolls = shot_rolls(&batch);
        assert_eq!(rolls.get(&0), Some(&ShotRoll { location: Some(2), firing: Some(1), aim: Some(3), missed: false }), "the first shot keeps its own");
        assert_eq!(rolls.get(&3), Some(&ShotRoll { location: None, firing: Some(0), aim: None, missed: true }), "a shot that missed rolled no location and says so");
        assert_eq!(rolls.get(&6), Some(&ShotRoll { location: Some(6), firing: Some(2), aim: Some(0), missed: false }), "the miss is the second shot's alone");
        // A miss with no nodes sent (a model without them) is still its own shot's.
        let at_a_point = SimEvent::Fired { shooter, weapon, hardpoint: 0, target: Target::Point(sta_sim::Vec3::ZERO) };
        let point_node = SimEvent::ShotNodes { shooter, weapon, hardpoint: 0, target: EntityId::NONE, firing: Some(1), aim: None };
        let points = shot_rolls(&[&fired, &at_a_point, &point_node]);
        assert_eq!((points.get(&0), points.get(&1).and_then(|r| r.firing)), (None, Some(1)), "a shot at a point keeps its node");
        let bare = shot_rolls(&[&fired, &told, &fired, &second]);
        assert_eq!((bare.get(&0).map(|r| r.missed), bare.get(&2).map(|r| r.missed)), (Some(true), Some(false)));
    }

    fn timeline(db: &sta_content::ContentDb) -> String {
        let beam = db.key("fx_beam").unwrap().0;
        let torp = db.key("fx_torpedo").unwrap().0;
        let mut ev = String::new();
        // SIM-04's cadence: beam every 45 ticks (15 drawn), torpedo every 90,
        // arriving after 600 / 400 s = 90 ticks.
        for t in (45..=180).step_by(45) {
            ev += &format!("{{ at: {t}, event: {{ Fired: {{ shooter: 1, weapon: {beam}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }},");
        }
        for t in [90, 180] {
            ev += &format!("{{ at: {t}, event: {{ Fired: {{ shooter: 1, weapon: {torp}, hardpoint: 1, target: {{ Entity: 2 }} }} }} }},");
            ev += &format!(
                "{{ at: {}, event: {{ Hit: {{ target: 2, by: 1, weapon: {torp}, facing: 0, shield: 0, hull: 60, at: {{ x: 0, y: 0, z: 600 }} }} }} }},",
                t + 90
            );
        }
        format!(
            "{{ units: [
                {{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}, {{ at: 300, pos: {{ x: 50, y: 0, z: 30 }} }}] }},
                {{ id: 2, def: \"fx_frigate\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
            ], events: [{ev}] }}"
        )
    }

    fn run() -> Vec<Vec<Row>> {
        let db = sta_content::fake::db();
        let src = ScriptedSource::from_json5(&timeline(&db), &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 45.0)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(WeaponFxPlugin);
        configure_sets(&mut app);
        let mut frames = Vec::new();
        for _ in 0..420 {
            app.update();
            let mut q = app.world_mut().query::<(&WeaponFx, &Transform, &FxAlpha)>();
            let mut rows: Vec<Row> = q
                .iter(app.world())
                .map(|(f, t, a)| {
                    let b = |v: Vec3| v.to_array().map(f32::to_bits);
                    ((f.shooter.0, f.weapon.0, f.kind, f.fired), b(t.translation), b(t.scale), a.0.to_bits())
                })
                .collect();
            rows.sort_by_key(|r| r.0);
            frames.push(rows);
        }
        frames
    }

    /// A beam fired at tick 45 by unit 1 at unit 2; `until` ends a unit (the script's
    /// `Destroyed`). Per frame: the beams and impacts alive, the shortest life and the longest beam.
    fn beam_run(shooter_until: Option<u64>, target_until: Option<u64>, frames: usize) -> Vec<(usize, f32, f32, bool)> {
        beam_run_with(shooter_until, target_until, frames, None)
    }

    /// `fog`: a fog grid exists (the client then draws only what has an entity: here nothing, so the shooter is
    /// one the client does not draw).
    fn beam_run_with(shooter_until: Option<u64>, target_until: Option<u64>, frames: usize, fog: Option<crate::render::fog::FogGrid>) -> Vec<(usize, f32, f32, bool)> {
        beam_run_inner(shooter_until, target_until, frames, fog, None)
    }

    /// `model`: every beam is drawn as a model beam of this `lengthScale` (`mining_beam::ModelBeam` added as soon as it
    /// exists). The last value per frame: a model beam is shown.
    fn beam_run_inner(shooter_until: Option<u64>, target_until: Option<u64>, frames: usize, fog: Option<crate::render::fog::FogGrid>, model: Option<f32>) -> Vec<(usize, f32, f32, bool)> {
        let db = sta_content::fake::db();
        let beam = db.key("fx_beam").unwrap().0;
        let until = |u: Option<u64>| u.map_or(String::new(), |t| format!(", until: {t}"));
        let text = format!(
            "{{ units: [
                {{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}]{} }},
                {{ id: 2, def: \"fx_frigate\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}]{} }},
            ], events: [{{ at: 45, event: {{ Fired: {{ shooter: 1, weapon: {beam}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }}] }}",
            until(shooter_until),
            until(target_until)
        );
        let src = ScriptedSource::from_json5(&text, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(WeaponFxPlugin);
        configure_sets(&mut app);
        if let Some(grid) = fog {
            app.insert_resource(crate::render::fog::FogState { grid, updates: 1 });
        }
        let mut out = Vec::new();
        for _ in 0..frames {
            app.update();
            if let Some(length) = model {
                let mut beams = app.world_mut().query_filtered::<(Entity, &WeaponFx), Without<super::super::mining_beam::ModelBeam>>();
                let new: Vec<Entity> = beams.iter(app.world()).filter(|(_, f)| f.kind == FxKind::Beam).map(|(e, _)| e).collect();
                for e in new {
                    app.world_mut().entity_mut(e).insert((super::super::mining_beam::ModelBeam { radius: 1.0, length }, Visibility::default()));
                }
            }
            let mut models = app.world_mut().query_filtered::<&Visibility, With<super::super::mining_beam::ModelBeam>>();
            let shown = models.iter(app.world()).any(|v| *v != Visibility::Hidden);
            let mut q = app.world_mut().query::<&WeaponFx>();
            let live: Vec<&WeaponFx> = q.iter(app.world()).filter(|f| matches!(f.kind, FxKind::Beam | FxKind::Impact)).collect();
            let reach = live.iter().filter(|f| f.kind == FxKind::Beam).map(|f| f.to.distance(f.from)).fold(0.0, f32::max);
            out.push((live.len(), live.iter().map(|f| f.life).fold(f32::MAX, f32::min), reach, shown));
        }
        out
    }

    #[test]
    fn a_beam_ends_the_frame_its_shooter_is_destroyed() {
        // Alone it lives 15 ticks from tick 45.
        let alone = beam_run(None, None, 70);
        assert!(alone[52].0 == 2 && alone[56].0 == 2, "a beam and its flare while firing");
        // The shooter goes at tick 50: nothing of the beam is left within a frame or two.
        let cut = beam_run(Some(50), None, 70);
        assert_eq!(cut[47].0, 2, "firing before the shooter goes");
        let gone = (48..70).find(|&i| cut[i].0 == 0).expect("the beam ended");
        assert!(gone <= 51, "beam still drawn at frame {gone}, the shooter went at tick 50");
        assert!(cut[gone..].iter().all(|r| r.0 == 0), "it came back");
    }

    /// Per frame, the alpha of each live effect of a shot of `weapon` fired at tick 45 by unit 1 (at the origin) at unit 2
    /// (600 away along Z), as `(kind, alpha)`. `fog`: a grid exists; `drawn`: the client draws the shooter (it has an
    /// entity in `SimEntities`).
    fn shot_alphas(weapon: &str, fog: Option<crate::render::fog::FogGrid>, drawn: bool, frames: usize) -> Vec<Vec<(FxKind, f32)>> {
        shot_alphas_with(weapon, fog, drawn, false, frames)
    }

    /// As `shot_alphas`, with the target (unit 2) drawn too when `target_drawn`.
    fn shot_alphas_with(weapon: &str, fog: Option<crate::render::fog::FogGrid>, drawn: bool, target_drawn: bool, frames: usize) -> Vec<Vec<(FxKind, f32)>> {
        let db = sta_content::fake::db();
        let weapon = db.key(weapon).unwrap().0;
        let text = format!(
            "{{ units: [
                {{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 2, def: \"fx_frigate\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
            ], events: [{{ at: 45, event: {{ Fired: {{ shooter: 1, weapon: {weapon}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }}] }}"
        );
        let src = ScriptedSource::from_json5(&text, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(src), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(WeaponFxPlugin);
        configure_sets(&mut app);
        app.init_resource::<crate::sim_link::SimEntities>();
        if drawn {
            app.world_mut().resource_mut::<crate::sim_link::SimEntities>().0.insert(EntityId(1), Entity::PLACEHOLDER);
        }
        if target_drawn {
            app.world_mut().resource_mut::<crate::sim_link::SimEntities>().0.insert(EntityId(2), Entity::PLACEHOLDER);
        }
        if let Some(grid) = fog {
            app.insert_resource(crate::render::fog::FogState { grid, updates: 1 });
        }
        let mut out = Vec::new();
        for _ in 0..frames {
            app.update();
            let mut q = app.world_mut().query::<(&WeaponFx, &FxAlpha)>();
            out.push(q.iter(app.world()).map(|(f, a)| (f.kind, a.0)).collect());
        }
        out
    }

    fn lit(frames: &[Vec<(FxKind, f32)>], kind: FxKind) -> Vec<usize> {
        frames.iter().enumerate().filter(|(_, f)| f.iter().any(|(k, a)| *k == kind && *a > 0.0)).map(|(i, _)| i).collect()
    }

    fn grid_seeing(cells: &[(f32, f32)]) -> crate::render::fog::FogGrid {
        let mut g = crate::render::fog::FogGrid::new([-1000.0, -1000.0], [1000.0, 1000.0]);
        for &(x, z) in cells {
            let c = g.cell_of(x, z).unwrap();
            g.set_cell_for_test(c % g.w, c / g.w, true, true);
        }
        g
    }

    /// #1145 (R1): a shot of a shooter the client does not draw is drawn only where it is over ground in sight, by
    /// where it is: a projectile every frame by the ground under its head, a beam and the muzzle flare by their
    /// origin. Interim (the original's rule is not established).
    #[test]
    fn a_projectile_of_a_hidden_shooter_is_drawn_only_while_over_ground_in_sight() {
        let torp = |fog, drawn| shot_alphas("fx_torpedo", fog, drawn, 140);
        let blank = || grid_seeing(&[]);
        let all = torp(None, false);
        let all_lit = lit(&all, FxKind::Projectile);
        assert!(all_lit.len() > 5, "no grid: drawn as before ({all_lit:?})");
        assert!(lit(&torp(Some(blank()), false), FxKind::Projectile).is_empty(), "over ground never in sight: not drawn");
        // Sight only around the target: the projectile shows when it arrives there, not at the start.
        let near_target = lit(&torp(Some(grid_seeing(&[(0.0, 550.0), (0.0, 600.0), (0.0, 450.0)])), false), FxKind::Projectile);
        assert!(!near_target.is_empty() && near_target[0] > all_lit[0], "entering sight: drawn later than with no grid ({near_target:?} against {all_lit:?})");
        // Sight only around the shooter: it shows at the start and goes when it leaves.
        let near_origin = lit(&torp(Some(grid_seeing(&[(0.0, 0.0), (0.0, 100.0), (0.0, -100.0)])), false), FxKind::Projectile);
        assert!(!near_origin.is_empty() && near_origin.last() < all_lit.last(), "leaving sight: gone before it ends ({near_origin:?} against {all_lit:?})");
        // A shooter the client draws (own, allied: it has an entity): always drawn, whatever the ground.
        assert_eq!(lit(&torp(Some(blank()), true), FxKind::Projectile), all_lit, "a drawn shooter's shot is as with no grid");
    }

    /// #1145 (N1): the flare where a beam lands is the target's: with a hidden shooter and a hidden target over ground not
    /// in sight there is no beam and no flare; with a drawn target the flare shows and the beam does not.
    #[test]
    fn the_flare_where_a_beam_lands_follows_its_target_not_its_hidden_shooter() {
        let blank = || grid_seeing(&[]);
        let both_hidden = shot_alphas_with("fx_beam", Some(blank()), false, false, 70);
        for kind in [FxKind::Beam, FxKind::Flash, FxKind::Impact] {
            assert!(lit(&both_hidden, kind).is_empty(), "{kind:?} of unseen units over unseen ground is not drawn");
        }
        let target_drawn = shot_alphas_with("fx_beam", Some(blank()), false, true, 70);
        assert!(lit(&target_drawn, FxKind::Beam).is_empty() && lit(&target_drawn, FxKind::Flash).is_empty(), "the hidden shooter's own place is not shown");
        assert!(!lit(&target_drawn, FxKind::Impact).is_empty(), "the flare on a unit the client draws shows");
        let with_ground = shot_alphas_with("fx_beam", Some(grid_seeing(&[(0.0, 600.0), (0.0, 500.0)])), false, false, 70);
        assert!(!lit(&with_ground, FxKind::Impact).is_empty() && lit(&with_ground, FxKind::Beam).is_empty(), "a hidden target's flare over ground in sight shows, the beam does not");
    }

    #[test]
    fn a_beam_of_a_hidden_shooter_is_drawn_by_its_origin_and_a_drawn_shooters_always() {
        let beam = |fog, drawn| shot_alphas("fx_beam", fog, drawn, 70);
        let all = beam(None, false);
        assert!(!lit(&all, FxKind::Beam).is_empty() && !lit(&all, FxKind::Flash).is_empty(), "no grid: drawn as before");
        // Origin never in sight, target in sight: the beam and the muzzle flare are not drawn (they would show where
        // the shooter is); the flare where the beam lands is the target's and follows it.
        let target_only = beam(Some(grid_seeing(&[(0.0, 600.0), (0.0, 500.0)])), false);
        assert!(lit(&target_only, FxKind::Beam).is_empty() && lit(&target_only, FxKind::Flash).is_empty(), "hidden origin: not drawn");
        assert!(!lit(&target_only, FxKind::Impact).is_empty(), "the flare at the drawn target stays");
        // Origin in sight: drawn.
        let origin = beam(Some(grid_seeing(&[(0.0, 0.0)])), false);
        assert_eq!(lit(&origin, FxKind::Beam), lit(&all, FxKind::Beam));
        // Own and allied shooters (drawn): always.
        let own = beam(Some(grid_seeing(&[])), true);
        assert_eq!(lit(&own, FxKind::Beam), lit(&all, FxKind::Beam));
        assert_eq!(lit(&own, FxKind::Flash), lit(&all, FxKind::Flash));
    }

    #[test]
    fn a_beam_falls_off_when_its_target_is_destroyed_instead_of_hanging() {
        let cut = beam_run(None, Some(47), 70);
        assert!(cut.iter().any(|r| r.0 == 2), "the beam was drawn");
        // Its life was cut to the fall (a quarter second: 7.5 ticks), under the 15 of its lifespan.
        let life = cut.iter().filter(|r| r.0 == 2).map(|r| r.1).fold(f32::MAX, f32::min);
        assert!(life < 14.0, "life {life}");
        let last = cut.iter().rposition(|r| r.0 == 2).unwrap();
        let alone_last = beam_run(None, None, 70).iter().rposition(|r| r.0 == 2).unwrap();
        assert!(last + 2 <= alone_last, "still drawn at frame {last}, a lone beam at {alone_last}");
    }

    /// A model beam has no fade: the frame its target is gone it ends, where a recipe beam falls off.
    #[test]
    fn a_model_beam_ends_at_once_when_its_target_is_gone() {
        // Per frame: whether a beam (not its flare) is alive, by its drawn reach.
        let beams = |model: bool| beam_run_inner(None, Some(50), 70, None, model.then_some(1.0)).iter().map(|r| r.2 > 0.0).collect::<Vec<_>>();
        let (faded, model) = (beams(false), beams(true));
        let last = |v: &[bool]| v.iter().rposition(|b| *b).unwrap();
        assert!(model.iter().any(|b| *b), "the model beam was drawn");
        assert!(last(&model) < last(&faded), "the model beam ended at frame {}, the faded one at {}", last(&model), last(&faded));
    }

    /// A model beam that draws nothing, by its scale or out of sight, is hidden as a whole.
    #[test]
    fn a_model_beam_that_draws_nothing_is_hidden() {
        // The frame a beam's model is attached in comes before its first pose.
        let shown = |fog, length| beam_run_inner(None, None, 70, fog, Some(length)).iter().filter(|r| r.3).count();
        assert!(shown(None, 1.0) > 5, "drawn");
        assert!(shown(None, 0.0) <= 1, "a length scale of zero draws nothing");
        assert!(shown(Some(grid_seeing(&[])), 1.0) <= 1, "of a hidden shooter over ground out of sight");
    }

    #[test]
    fn the_beam_that_kills_its_target_still_reaches_it() {
        // The target is gone from the view on the tick the beam is read.
        let run = beam_run(None, Some(45), 70);
        let reach = run.iter().map(|r| r.2).fold(0.0, f32::max);
        assert!(reach > 500.0, "the killing beam was {reach} long, the target 600 away");
        assert_eq!(run[69].0, 0);
    }

    #[test]
    fn a_beam_ends_with_its_lifespan() {
        let alone = beam_run(None, None, 80);
        let last = alone.iter().rposition(|r| r.0 == 2).unwrap();
        // Fired at tick 45 for 15 ticks: gone by about tick 60.
        assert!((57..=61).contains(&last), "last drawn at frame {last}");
    }

    #[test]
    fn a_native_beam_stays_on_its_simulation_muzzle() {
        use sta_content::{ContentDb, UnitDef, native_muzzle::Muzzle};

        let mut shooter = UnitDef::new("authored_shooter", "craft");
        shooter.native_muzzles.push(Muzzle {
            slot: 0,
            at: sta_core::Vec3::from_f32([5.0, 7.0, 9.0]),
            parents: Vec::new(),
        });
        let fake = sta_content::fake::db();
        let beam = fake.weapon(fake.key("fx_beam").unwrap()).unwrap().clone();
        let db = ContentDb::builder().unit(shooter).unit(UnitDef::new("authored_target", "craft"))
            .weapon(beam).build().unwrap();
        let beam = db.key("fx_beam").unwrap().0;
        let timeline = format!(
            "{{ units: [
                {{ id: 1, def: \"authored_shooter\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 2, def: \"authored_target\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
            ], events: [{{ at: 45, event: {{ Fired: {{ shooter: 1, weapon: {beam}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }}] }}"
        );
        let source = ScriptedSource::from_json5(&timeline, &db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(std::sync::Arc::new(db)))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins(WeaponFxPlugin);
        configure_sets(&mut app);
        let mut beams_seen = 0;
        for _ in 0..70 {
            app.update();
            let mut query = app.world_mut().query::<&WeaponFx>();
            for fx in query.iter(app.world()).filter(|fx| fx.kind == FxKind::Beam) {
                assert_eq!(fx.origin(), Vec3::new(5.0, 7.0, -9.0));
                beams_seen += 1;
            }
        }
        assert!(beams_seen > 1);
    }

    #[test]
    fn firing_timeline_fx_are_identical_across_runs() {
        let (a, b) = (run(), run());
        assert_eq!(a, b);
        let fired = |k: FxKind| a.iter().flatten().filter(|r| r.0.2 == k).map(|r| (r.0.1, r.0.3)).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(fired(FxKind::Beam).len(), 4);
        assert_eq!(fired(FxKind::Projectile).len(), 2);
        assert_eq!(fired(FxKind::Flash).len(), 6);
        // A flare lands with each beam.
        assert_eq!(fired(FxKind::Impact).len(), 4);
        // A beam rises over its fade-in and falls over its last quarter second: the
        // alpha climbs to a single peak of 1 and drops back.
        let first = fired(FxKind::Beam).into_iter().next().unwrap();
        let alphas: Vec<f32> = a.iter().flatten().filter(|r| r.0.2 == FxKind::Beam && (r.0.1, r.0.3) == first).map(|r| f32::from_bits(r.3)).collect();
        let peak = alphas.iter().cloned().fold(0.0, f32::max);
        let at = alphas.iter().position(|&x| x == peak).unwrap();
        assert!(alphas.len() > 5 && peak > 0.99 && at > 0 && at < alphas.len() - 1);
        assert!(alphas[..=at].windows(2).all(|w| w[1] >= w[0]) && alphas[at..].windows(2).all(|w| w[1] <= w[0]));
        assert!(alphas[0] < peak && alphas[alphas.len() - 1] < peak);
        assert!(a.last().unwrap().is_empty(), "FX left after the timeline: {:?}", a.last());
    }

    /// The Remaster look's colour of a weapon with no recipe of its own, as it is on `main`: a class and
    /// effect name colour, else the WEAPON's own ODF `lightColor` (not the ordnance's `ShotLook::light`),
    /// else the recipe default. The numbers are what `main` gives, pinned.
    #[test]
    fn the_recipe_colour_is_the_weapons_own_light_colour_as_on_main() {
        use sta_content::{ShotLight, WeaponDef};
        let weapon = |class: &str, text: &str, ordnance_light: Option<[f32; 3]>| {
            let mut w = WeaponDef::new("x", class, WeaponKind::Projectile);
            w.raw = std::sync::Arc::new(sta_odf::resolve("x", &mut |_| Some(text.to_owned())).unwrap());
            w.look.light = ordnance_light.map(|color| ShotLight { color, falloff_start: 100.0, falloff_range: 5.0 });
            w
        };
        let recipes = OrdnanceRecipes::default();
        let col = |w: &WeaponDef| recipe_for(w, &recipes).col;
        let default = Recipe::new(Shape::Bolt).col;
        // 0..255 scale, from the weapon's ODF; a different ordnance light is ignored.
        let orange = col(&weapon("artillery", "[X]\nlightColor = 255 128 0\n", Some([0.0, 0.0, 255.0])));
        assert_eq!(orange, Vec3::new(1.0, 128.0 / 255.0, 0.0));
        // 0..1 scale.
        assert_eq!(col(&weapon("artillery", "[X]\nlightColor = 0.5 0.25 1.0\n", None)), Vec3::new(0.5, 0.25, 1.0));
        // No light colour on the weapon: the default, whatever the ordnance carries.
        assert_eq!(col(&weapon("artillery", "[X]\n", Some([255.0, 0.0, 0.0]))), default);
        // A class name colour wins over the light.
        assert_eq!(col(&weapon("photontorpedo", "[X]\nlightColor = 255 0 0\n", None)), Vec3::new(0.3, 0.6, 1.0));
        // An unparsable token is skipped (as `main` parses it).
        assert_eq!(col(&weapon("artillery", "[X]\nlightColor = bad 255 0 0\n", None)), Vec3::new(1.0, 0.0, 0.0));
    }

    /// Sweep M3: a nanite bolt's rays turn steadily by `rollRate` while it has a target and faster once it has none;
    /// other bolts turn steadily by their recipe's spin.
    #[test]
    fn a_nanite_bolt_turns_by_its_roll_and_others_steadily() {
        assert_eq!(bolt_spin(None, 8.0, 2.0, 1.0, None), 16.0);
        assert_eq!(bolt_spin(Some(1.0), 8.0, 5.0, 0.0, None), 0.0);
        let turn = |a: f32, b: f32, lost| bolt_spin(Some(1.0), 8.0, 0.0, b, lost) - bolt_spin(Some(1.0), 8.0, 0.0, a, lost);
        assert!((turn(1.0, 1.5, None) - turn(0.0, 0.5, None)).abs() < 1e-5);
        assert!(turn(1.0, 1.5, Some(0.0)) > turn(0.0, 0.5, Some(0.0)) * 2.0);
    }
}
