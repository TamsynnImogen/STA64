//! How a shot starts: the nodes and bodies of the render side ([`StockShots`]), the muzzle a shot leaves and the shot
//! that is spawned for a fire event.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::spr_anim::{self, SpriteBlend};
use sta_content::WeaponDef;
use sta_sim::command::Target;
use sta_sim::{ContentKey, EntityId, TICK_HZ};

use super::geometry::Body;
use super::rules;
use super::spec::*;
use super::{Geom, ModelFlight, StockShot, beam_offset, model_rotation};
use crate::clock::AnimClock;
use crate::render::fx::impacts::ShieldHull;
use crate::render::fx::stock_flares::{self, FlareSpec};
use crate::render::fx::stock_shield_hits;
use crate::render::fx::weapons::{ShotRoll, point, shifted, shot_seed};
use crate::render::fx;
use crate::render::cull::{CullParams, ScriptView};
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::sprites::SpriteTables;
use crate::render::units::{SelectRadius, to_bevy};
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// The nodes and bodies of the render side, for the systems of this module.
#[derive(SystemParam)]
pub struct StockShots<'w, 's> {
    profile: Option<Res<'w, RenderProfile>>,
    effects: Option<Res<'w, ProfileEffects>>,
    tables: Option<Res<'w, SpriteTables>>,
    pub(super) content: Option<Res<'w, ContentRes>>,
    ents: Option<Res<'w, SimEntities>>,
    fog: Option<Res<'w, crate::render::fog::FogState>>,
    teams: Option<Res<'w, crate::shared::team_colours::TeamColours>>,
    map_teams: Option<Res<'w, crate::shared::team_colours::MapTeamColours>>,
    children: Query<'w, 's, &'static Children>,
    named: Query<'w, 's, (&'static Name, &'static GlobalTransform)>,
    model_nodes: Query<'w, 's, &'static crate::render::appearance::ModelNode>,
    transforms: Query<'w, 's, &'static GlobalTransform>,
    geometry: Query<'w, 's, (Option<&'static SelectRadius>, Option<&'static ShieldHull>)>,
    drawn: Query<'w, 's, &'static crate::render::units::DrawnScale>,
    limits: Option<Res<'w, CullParams>>,
    script: Option<Res<'w, ScriptView>>,
    camera: Query<'w, 's, &'static GlobalTransform, crate::shared::camera::MainCamera>,
}

/// Take the closest model node eligible for this firing event, skipping the
/// previous node unless it is the only one available. Authored order breaks ties.
pub(super) fn choose_cannon_muzzle(
    candidates: impl Iterator<Item = (Entity, Vec3)>, direction: Vec3, previous: Option<Entity>,
) -> Option<(Entity, Vec3)> {
    let mut fallback = None;
    let mut best = None;
    let mut best_distance = f32::INFINITY;
    for (node, offset) in candidates {
        let distance = offset.distance_squared(direction);
        if Some(node) == previous {
            fallback = Some((node, offset));
        } else if distance < best_distance {
            best = Some((node, offset));
            best_distance = distance;
        }
    }
    best.or(fallback)
}

impl StockShots<'_, '_> {
    /// The look the shots are drawn in: the Stock one only where the profile says so and this effect
    /// has a stock version registered. Without the profile resources (windowless tests) Refit's.
    pub fn look(&self) -> RenderProfile {
        match (self.profile.as_deref(), self.effects.as_deref()) {
            (Some(p), Some(e)) => e.implementation(*p, Effect::Shots),
            _ => RenderProfile::Refit,
        }
    }

    /// The entity of node `node` in unit `unit`'s posed model.
    pub(in crate::render::fx) fn find_node(&self, unit: EntityId, node: &str) -> Option<Entity> {
        let root = *self.ents.as_ref()?.0.get(&unit)?;
        let profile = self.content.as_ref().map(|c| c.0.profile());
        let found = self.children.iter_descendants(root).filter(|e| self.named.get(*e).is_ok_and(|(name, _)| name.as_str().eq_ignore_ascii_case(node)));
        crate::render::named_node::pick(profile, found.map(|e| (e, self.model_nodes.get(e).ok().copied())))
    }

    /// Where a node found by [`Self::find_node`] is now, from the unit's own origin (render space).
    pub(in crate::render::fx) fn node_offset(&self, unit: EntityId, node: Entity) -> Option<Vec3> {
        let root = *self.ents.as_ref()?.0.get(&unit)?;
        let base = self.transforms.get(root).ok()?.translation();
        Some(self.transforms.get(node).ok()?.translation() - base)
    }

    /// Whether the client draws unit `id`: with a fog grid, only a unit that has an entity (the units the local
    /// player's side sees, #1145: the layers no longer hide what is drawn over unseen ground); without one, every
    /// unit.
    pub(in crate::render::fx) fn client_draws(&self, id: EntityId) -> bool {
        fx::client_draws(self.ents.as_deref(), self.fog.is_some(), id)
    }

    /// Whether the ground under the render-space point is in sight now (without a grid: yes).
    pub(in crate::render::fx) fn ground_in_sight(&self, at: Vec3) -> bool {
        self.fog.as_deref().is_none_or(|f| f.grid.visible_at(at.x, -at.z))
    }

    /// Whether the player may see a shot of `shooter` at `target` that is at `at` (render space) now.
    /// `hidden_at_fire`: the client did not draw the shooter when it fired. Which question is asked is the game's
    /// ([`rules::shot_sight`]).
    pub(in crate::render::fx) fn shot_in_sight(&self, link: &SimLink, shooter: EntityId, target: &Target, hidden_at_fire: bool, at: Vec3) -> bool {
        // Without a grid nothing is out of sight.
        if self.fog.is_none() {
            return true;
        }
        match self.content.as_deref().map(|c| rules::shot_sight(c.0.profile())) {
            Some(rules::ShotSight::Parties) => {
                let view = link.curr();
                let seen = |id: EntityId| view.unit(id).is_some() && self.client_draws(id);
                // A target a hiding nebula covers tells nothing of a shooter outside one.
                let covered = |id: EntityId| view.target_tests.in_hiding_nebula(id) && !view.target_tests.in_hiding_nebula(shooter);
                seen(shooter)
                    || matches!(target, Target::Entity(id) if seen(*id) && !covered(*id))
                    || self.within_culling_distance(at) && self.ground_in_sight(at)
            }
            Some(rules::ShotSight::ShooterAtFire) | None => !hidden_at_fire || self.ground_in_sight(at),
        }
    }

    /// Whether the render-space point is within the object culling distance of the camera. Without a camera or limits
    /// (a headless view), and where the game culls nothing by distance: yes.
    fn within_culling_distance(&self, at: Vec3) -> bool {
        let Some(file) = self.limits.as_deref() else { return true };
        let limits = self.script.as_deref().map_or(*file, |s| file.with_script(s));
        !limits.object_culling || self.camera.single().ok().is_none_or(|eye| eye.translation().distance(at) <= limits.cull)
    }

    /// Whether `object`'s model is visible (no model known: yes, unless the client does not draw the unit).
    pub(in crate::render::fx) fn object_visible(&self, object: EntityId, visibility: &Query<&InheritedVisibility>) -> bool {
        if !self.client_draws(object) {
            return false;
        }
        self.ents.as_ref().and_then(|m| m.0.get(&object)).and_then(|e| visibility.get(*e).ok()).is_none_or(|v| v.get())
    }

    /// How `def` is drawn under the Stock look, or `None`: the Refit look, or a class without a stock drawing.
    pub(in crate::render::fx) fn stock_path(&self, def: &WeaponDef) -> Option<ShotPath> {
        let tables = self.tables.as_deref()?;
        match self.content.as_deref() {
            Some(content) => stock_spec_in(self.look(), content.0.profile(), def, &tables.0),
            None => stock_spec(self.look(), def, &tables.0),
        }
        .map(|s| s.path)
    }

    /// Whether `def`'s ribbon runs the phaser's timeline (every ribbon but the special ones [`special_look`] times
    /// otherwise): only such a ribbon raises its impact flare or shield cap when it arrives.
    pub(in crate::render::fx) fn phaser_timeline(&self, def: &WeaponDef) -> bool {
        self.content.as_deref().and_then(|c| special_look(c.0.profile(), drawing_class(def))).is_none_or(|s| s.timeline == BeamTimeline::Phaser)
    }

    /// A beam of `def` under `beam_damage_at_end` (#1068): the sim keeps it in flight and applies its damage when
    /// its life ends (`sta_sim::combat::weapons::lands_at_end`). `false` under every other profile and for every
    /// other weapon: the drawing then reads the beam as it always did.
    pub(in crate::render::fx) fn lands_at_end(&self, def: &WeaponDef) -> bool {
        self.content.as_ref().is_some_and(|c| sta_sim::combat::weapons::lands_at_end(c.0.profile(), c.0.features(), def))
    }

    /// Whether the stock Armada I special weapons (`Effect::SpecialWeapons`, `a1.rs`) are the ones drawing.
    pub(in crate::render::fx) fn special_weapons_stock(&self) -> bool {
        matches!((self.profile.as_deref(), self.effects.as_deref()), (Some(p), Some(e)) if e.implementation(*p, Effect::SpecialWeapons) == RenderProfile::Stock)
    }

    /// The hardpoint of `shooter` mounting `def` whose node is nearest `target` now, else the first mounting it, else 0.
    pub(in crate::render::fx) fn nearest_hardpoint(&self, link: &SimLink, shooter: EntityId, def: &WeaponDef, target: EntityId, alpha: f32) -> u8 {
        let Some(hardpoints) = self.content.as_deref().and_then(|c| link.curr().unit(shooter).and_then(|u| c.0.unit(u.def))).map(|d| &d.hardpoints) else { return 0 };
        let mounting = || hardpoints.iter().enumerate().filter(|(_, h)| h.weapon.odf.eq_ignore_ascii_case(&def.odf));
        let (from, to) = (point(link, shooter, alpha), point(link, target, alpha));
        let nearest = mounting()
            .filter_map(|(i, h)| {
                let node = self.find_node(shooter, &h.node)?;
                Some((i, (from? + self.node_offset(shooter, node)?).distance_squared(to?)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        nearest.or_else(|| mounting().next().map(|(i, _)| i)).and_then(|i| u8::try_from(i).ok()).unwrap_or(0)
    }

    /// Whether the stock shield hit (`Effect::ShieldHits`) is the one drawing.
    pub(in crate::render::fx) fn shield_hits_stock(&self) -> bool {
        matches!((self.profile.as_deref(), self.effects.as_deref()), (Some(p), Some(e)) if e.implementation(*p, Effect::ShieldHits) == RenderProfile::Stock)
    }

    /// The firing node of mount `slot`: its hardpoint's node, or for a weapon gained in play (a
    /// slot past the authored ones) the extra-weapon node (`sta_content::target_hardpoints::weapon_node`).
    pub(in crate::render::fx) fn muzzle_offset(&self, unit: EntityId, def: &sta_content::UnitDef, slot: u8) -> Option<(Entity, Vec3)> {
        let profile = self.content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
        let name = sta_content::target_hardpoints::weapon_node(def, profile, usize::from(slot))?;
        let node = self.find_node(unit, name)?;
        Some((node, self.node_offset(unit, node)?))
    }

    /// Node `index` of `names` on `unit`, counting only the names its model has (`root` always
    /// counts), as the simulation's resolved lists count them, and where it is now. `None` for
    /// `root` (the unit's origin) or a name the drawn model lacks.
    pub(in crate::render::fx) fn listed_node(&self, unit: EntityId, names: &[&str], index: u16) -> Option<(Entity, Vec3)> {
        let name = names.iter().filter(|name| !name.is_empty())
            .filter(|name| name.eq_ignore_ascii_case("root") || self.find_node(unit, name).is_some())
            .nth(usize::from(index))?;
        let node = self.find_node(unit, name)?;
        Some((node, self.node_offset(unit, node)?))
    }

    /// The node the simulation fired mount `slot` from (`SimEvent::ShotNodes`): `index` of the
    /// slot's resolved list (`sta_content::target_hardpoints::weapon_nodes`).
    pub(in crate::render::fx) fn firing_muzzle(&self, unit: EntityId, def: &sta_content::UnitDef, slot: u8, index: u16) -> Option<(Entity, Vec3)> {
        let profile = self.content.as_deref().map_or(sta_content::Profile::Native, |c| c.0.profile());
        self.listed_node(unit, &sta_content::target_hardpoints::weapon_nodes(def, profile, usize::from(slot)), index)
    }

    pub(in crate::render::fx) fn cannon_muzzle(
        &self, unit: EntityId, def: &sta_content::UnitDef, slot: u8, direction: Vec3, previous: Option<Entity>,
    ) -> Option<(Entity, Vec3)> {
        // Only Evolution draws a cannon alternating over its slot's list for now (the other
        // Fleet Operations builds have the same rule: a todo line of #1959).
        let evolution = self.content.as_deref().is_some_and(|c| c.0.profile() == sta_content::Profile::FleetOps4);
        let Some((_, nodes)) = def.mount_nodes.iter().find(|(index, _)| *index == u32::from(slot)).filter(|_| evolution) else {
            return self.muzzle_offset(unit, def, slot);
        };
        let candidates = nodes.iter().filter_map(|name| {
            let node = self.find_node(unit, name)?;
            Some((node, self.node_offset(unit, node)?))
        });
        choose_cannon_muzzle(candidates, direction, previous)
    }

    /// Whether a unit of `def` is a craft for a shield-fraction colour: not a planet (STA64's units are craft or
    /// stations otherwise; INTERIM: the engine's object-kind flag is not mapped further).
    pub(in crate::render::fx) fn is_craft(&self, def: ContentKey) -> bool {
        self.content.as_ref().and_then(|c| c.0.unit(def)).is_some_and(|d| !matches!(d.class.0.as_str(), "planet" | "planet_obj"))
    }

    /// Whether a flare may name `sprite`: it is an additive sprite of the table (the drawing is additive).
    fn flare_sprite_usable(&self, sprite: &str) -> bool {
        self.tables.as_ref().and_then(|t| t.0.sprite(sprite)).is_some_and(|s| spr_anim::sprite_blend(&s.material) == SpriteBlend::Add)
    }

    pub(in crate::render::fx) fn sprite_table(&self) -> Option<&SpriteTable> {
        self.tables.as_deref().map(|t| &*t.0)
    }

    pub(in crate::render::fx) fn body(&self, link: &SimLink, id: EntityId, alpha: f32, offsets: &Option<Res<crate::render::mining::VisualOffsets>>, hardpoint: Option<Entity>) -> Option<Body> {
        let u = link.curr().unit(id)?;
        let centre = point(link, id, alpha)? + shifted(offsets, id);
        let heading = Vec3::new(u.heading.0.to_f32(), 0.0, -u.heading.1.to_f32()).normalize_or(Vec3::NEG_Z);
        let a1_rotation = model_rotation(link, id, alpha);
        let (radius, shield_hull) = self.ents.as_ref().and_then(|m| m.0.get(&id)).and_then(|e| self.geometry.get(*e).ok()).unwrap_or_default();
        let radius = radius.map_or(fx::impacts::DEFAULT_RADIUS, |r| r.0);
        let planet = self.content.as_ref().and_then(|c| c.0.unit(u.def)).is_some_and(|d| matches!(d.class.0.as_str(), "planet" | "planet_obj"));
        let hardpoint = hardpoint.and_then(|n| self.node_offset(id, n)).map(|o| centre + o);
        // Armada I's single pool is its shields (`a1_pool_up`): beams end on the ellipsoid and raise no flare.
        let shields_up = u.shields.iter().any(|s| s[0].to_f32() > 0.0) || self.content.as_ref().is_some_and(|c| stock_shield_hits::a1_pool_up(&c.0, link.curr(), u, 0.0));
        let shield_scale = self.content.as_ref().map_or(1.0, |c| stock_shield_hits::shield_collision_scale(c.0.profile(), c.0.unit(u.def)));
        Some(Body { centre, heading, a1_rotation, radius, shield_hull: shield_hull.copied(), shields_up, planet, hardpoint, shield_scale })
    }

    /// Every scale effect `id` is drawn at this frame, per axis (`render::units::shield_drawn_scale`).
    fn shield_drawn_scale(&self, id: EntityId) -> Option<Vec3> {
        self.ents.as_ref().and_then(|m| m.0.get(&id)).and_then(|e| crate::render::units::shield_drawn_scale(self.drawn.get(*e).ok()))
    }

    /// The factor on `id`'s shield caps beyond the ellipsoid fit, per cap axis, from the scale effects it is drawn at
    /// this frame ([`crate::render::fx::stock_shield_hits::shield_draw_scale`]).
    pub(in crate::render::fx) fn shield_draw_scale(&self, link: &SimLink, id: EntityId) -> Vec3 {
        let drawn = self.shield_drawn_scale(id);
        let Some(content) = self.content.as_ref() else { return drawn.unwrap_or(Vec3::ONE) };
        let def = link.curr().unit(id).and_then(|u| content.0.unit(u.def));
        stock_shield_hits::shield_draw_scale(content.0.profile(), def, drawn)
    }

    /// The factor on `id`'s shields-down bands and special bubbles: the same shell as its caps
    /// ([`crate::render::fx::stock_shield_hits::shield_shell_scale`]).
    pub(in crate::render::fx) fn shield_shell_scale(&self, link: &SimLink, id: EntityId) -> Vec3 {
        let drawn = self.shield_drawn_scale(id);
        let Some(content) = self.content.as_ref() else { return drawn.unwrap_or(Vec3::ONE) };
        let def = link.curr().unit(id).and_then(|u| content.0.unit(u.def));
        stock_shield_hits::shield_shell_scale(content.0.profile(), &content.0.rules().shots, def, drawn)
    }

    pub(in crate::render::fx) fn native_muzzle(&self, link: &SimLink, shooter: EntityId, slot: u8) -> Option<Vec3> {
        let content = self.content.as_deref()?;
        sta_sim::combat::muzzle::in_view(&content.0, link.real_curr(), shooter, slot)
            .map(|at| to_bevy(at.to_f32()))
    }

    /// Resolve the target hardpoint node for a shot at `target` (the simulation's `roll.aim` if present, else the
    /// listed node of the rolled hit location nearest to `muzzle`). Shared by stock shots and tractor model beams.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::render::fx) fn resolve_target_node(
        &self,
        link: &SimLink,
        content: &sta_content::ContentDb,
        target: &Target,
        to: Vec3,
        muzzle: Vec3,
        seed: f32,
        roll: ShotRoll,
    ) -> Option<Entity> {
        let Target::Entity(id) = target else { return None };
        let d = link.curr().unit(*id).or_else(|| link.prev().unit(*id)).and_then(|u| content.unit(u.def))?;
        use sta_content::target_hardpoints::{aim_names, location_by_weights, AimLocation};
        // The location the sim rolled when the shot was made; without one (no casualty
        // model for this shot) the shot hash stands in for a roll (0 to 100).
        let at = roll.location.and_then(AimLocation::from_index).unwrap_or_else(|| {
            location_by_weights(d, f64::from(seed) / 10.24 * 100.0)
        });
        let names = aim_names(&d.stats, content.profile(), at);
        // The aim node the simulation chose; without it the one nearest the muzzle.
        if let Some(aim) = roll.aim {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            return self.listed_node(*id, &names, aim).map(|(node, _)| node);
        }
        names
            .iter()
            .filter(|n| !n.is_empty())
            .filter_map(|name| {
                let node = self.find_node(*id, name)?;
                Some((node, (to + self.node_offset(*id, node)?).distance_squared(muzzle)))
            })
            .fold(None, |best: Option<(Entity, f32)>, next| match best {
                Some(best) if best.1 <= next.1 => Some(best),
                _ => Some(next),
            })
            .map(|(node, _)| node)
    }

    /// Where the drawing of a shot of `def` from `muzzle` that missed `target` ends (Armada II family; read from the
    /// executable, static). The ordnance is made without a target, aimed at the target's centre moved by one bounding
    /// radius in a random direction across the line of fire, and led by the target's velocity when the shot has a
    /// speed. A flying shot goes straight on that course until its `lifeSpan` ends; a beam is drawn along it to the
    /// weapon's range. STA64's own: the direction comes from the shot's hash and not from the simulation's random
    /// numbers (nothing depends on it), the radius is the drawn model's, a shot without `lifeSpan` flies as far as
    /// its weapon reaches, and a planet in the way does not stop it (INTERIM). `None` for a target the view lacks.
    #[allow(clippy::too_many_arguments)]
    fn missed_end(
        &self, link: &SimLink, target: EntityId, alpha: f32, offsets: &Option<Res<crate::render::mining::VisualOffsets>>,
        def: &WeaponDef, path: ShotPath, muzzle: Vec3, seed: f32,
    ) -> Option<Vec3> {
        let body = self.body(link, target, alpha, offsets, None)?;
        // `shot_seed` gives 0 to 10.23 in hundredths.
        let aim = super::miss_aim(muzzle, body.centre, body.radius, seed / 10.24)?;
        let range = def.range.to_f32();
        if path == ShotPath::Ribbon {
            return Some(muzzle + (aim - muzzle).normalize_or(Vec3::Z) * range);
        }
        let per_tick = def.shot_speed.to_f32() / TICK_HZ as f32;
        let velocity = match (link.prev().unit(target), link.curr().unit(target)) {
            (Some(before), Some(now)) => to_bevy(now.pos.to_f32()) - to_bevy(before.pos.to_f32()),
            _ => Vec3::ZERO,
        };
        let course = super::lead_direction(muzzle, aim, velocity, per_tick)?;
        let reach = match def.base.life_span.map(|life| life.to_f32()).filter(|life| *life > 0.0) {
            Some(life) => per_tick * life * TICK_HZ as f32,
            None => range,
        };
        // Never short of the place it was aimed at.
        Some(muzzle + course * reach.max(muzzle.distance(aim)))
    }

    /// Spawn the stock drawing of a shot, if its weapon has one under this look. False: the caller
    /// draws what it draws today.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::render::fx) fn try_spawn(
        &self,
        cmds: &mut Commands,
        link: &SimLink,
        clock: &AnimClock,
        offsets: &Option<Res<crate::render::mining::VisualOffsets>>,
        def: &WeaponDef,
        shooter: EntityId,
        weapon: ContentKey,
        hardpoint: u8,
        target: &Target,
        chosen_muzzle: Option<(Entity, Vec3)>,
        roll: ShotRoll,
    ) -> bool {
        let (Some(tables), Some(content)) = (self.tables.as_deref(), self.content.as_deref()) else { return false };
        let Some(spec) = stock_spec_in(self.look(), content.0.profile(), def, &tables.0) else { return false };
        let class = drawing_class(def);
        let special = special_look(content.0.profile(), class);
        let timeline = special.map_or(BeamTimeline::Phaser, |s| s.timeline);
        let sustained_slot = fx::weapons::sustained_slot(&content.0, link, def, shooter, hardpoint);
        let alpha = clock.alpha();
        // A shot at nothing in particular has no end to reach: today's drawing.
        let (to, pinned) = match target {
            Target::Entity(id) => match point(link, *id, alpha) {
                Some(p) => (p + shifted(offsets, *id), false),
                None => match link.prev().unit(*id) {
                    Some(u) => (to_bevy(u.pos.to_f32()), true),
                    None => return false,
                },
            },
            Target::Point(p) => (to_bevy(p.to_f32()), false),
            _ => return false,
        };
        let Some(shooter_view) = link.curr().unit(shooter) else { return false };
        let Some(from) = point(link, shooter, alpha).map(|p| p + shifted(offsets, shooter)) else { return false };
        let a1_attachment = match target {
            Target::Entity(id) if spec.path == ShotPath::Ribbon => {
                link.real_curr().beams_at(shooter, weapon, *id)
                    .filter_map(|beam| beam.attachment.filter(|at| at.mount == hardpoint).map(|at| (at, beam.ends)))
                    .min_by_key(|&(_, ends)| ends.saturating_sub(def.duration).abs_diff(clock.tick()))
            }
            _ => None,
        };
        let muzzle_node = chosen_muzzle.or_else(|| content.0.unit(shooter_view.def)
            .and_then(|unit| self.muzzle_offset(shooter, unit, hardpoint)));
        let (node, offset) = muzzle_node.map_or((None, Vec3::ZERO), |(node, offset)| (Some(node), offset));
        let native_muzzle = self.native_muzzle(link, shooter, hardpoint);
        let muzzle = native_muzzle.map_or_else(
            || from + a1_attachment.map_or(offset, |(at, _)| beam_offset(at.muzzle, link, shooter, alpha)),
            |at| at + shifted(offsets, shooter),
        );
        let seed = shot_seed(shooter, weapon, clock.tick());
        let per_tick = def.shot_speed.to_f32() / TICK_HZ as f32;
        let miss = content.0.rules().shots.miss_lifetime(content.0.profile()).map(|seconds| seconds * TICK_HZ as f32);
        // A shot that missed its hit roll has no target: it is drawn at the place it is aimed at instead, and nothing
        // hits ([`Self::missed_end`]).
        let flies_past = roll.missed && super::rules::missed_shots_fly_past(content.0.profile());
        // A weapon class without a miss of its own fires nothing when it misses: no shot is drawn.
        if flies_past
            && matches!(target, Target::Entity(_))
            && !super::rules::a_miss_of_any_class_is_drawn(content.0.profile())
            && !sta_sim::combat::hit_roll::miss_leaves_the_ship(&content.0, def)
        {
            return true;
        }
        let missed_end = match target {
            Target::Entity(id) if flies_past && !pinned => self.missed_end(link, *id, alpha, offsets, def, spec.path, muzzle, seed),
            _ => None,
        };
        let missed_target = missed_end.map(|end| Target::Point(sta_sim::Vec3::from_f32([end.x, end.y, -end.z])));
        let (target, to) = (missed_target.as_ref().unwrap_or(target), missed_end.unwrap_or(to));
        let target_node = if a1_attachment.is_none() {
            self.resolve_target_node(link, &content.0, target, to, muzzle, seed, roll)
        } else {
            None
        };
        let colour = if content.0.rules().shots.team_colour() && takes_team_colour(class) {
            crate::shared::team_colours::owner_hull_colour(self.teams.as_deref(), self.map_teams.as_deref(), shooter_view.owner).map_or(Vec3::ONE, |c| {
                let l = c.to_linear();
                Vec3::new(l.red, l.green, l.blue)
            })
        } else {
            Vec3::ONE
        };
        // A micro drain whose `lifeSpan` gives no tick expires before it is drawn ([`model_spec`]).
        if class == MICRO_CLASS && spec.path == ShotPath::Model && spec.life <= 0.0 {
            return true;
        }
        let flight = if per_tick > 0.0 { (muzzle.distance(to) / per_tick).ceil().max(1.0) } else { 1.0 };
        let model_flight = match class {
            MICRO_CLASS if spec.path == ShotPath::Model => {
                let aim = match target {
                    Target::Entity(id) => self.body(link, *id, alpha, offsets, target_node).map_or(to, |b| b.hardpoint.unwrap_or(b.centre)),
                    _ => to,
                };
                ModelFlight::Seek { at: muzzle, dir: (aim - muzzle).normalize_or(Vec3::Z), age: 0.0, last_to: None, lost: false }
            }
            TRANSWARP_DRIVE_CLASS if spec.path == ShotPath::Model => {
                let initial = match def.a2_special.map(|s| s.effect) {
                    Some(sta_content::A2Effect::TranswarpDrive { initial }) => initial.to_f32(),
                    _ => 0.0,
                };
                let forward = model_rotation(link, shooter, alpha)
                    .map(|rot| rot * Vec3::NEG_Z)
                    .unwrap_or_else(|| Vec3::new(shooter_view.heading.0.to_f32(), 0.0, -shooter_view.heading.1.to_f32()).normalize_or(Vec3::NEG_Z));
                let at = from + forward * initial;
                // Under the Fleet Operations hooks the destination is the target object's place when there is one,
                // else the target point; stock Armada II uses the target point only, which an object launch leaves
                // at the world origin (read from the executable and hooks, static).
                let dest = match target {
                    Target::Point(_) => Some(to),
                    Target::Entity(_) if content.0.profile().has_fo_hook() => Some(to),
                    Target::Entity(_) => Some(to_bevy([0.0; 3])),
                    _ => None,
                };
                let dir = dest.and_then(|d| (d - at).try_normalize()).unwrap_or(forward);
                ModelFlight::Fixed { at, dir }
            }
            COMMANDO_CLASS if spec.path == ShotPath::Model => ModelFlight::Homing { at: muzzle, dir: (to - muzzle).normalize_or(Vec3::NEG_Z), age: 0.0 },
            _ => ModelFlight::TargetLerp,
        };
        let life = match spec.path {
            ShotPath::Ribbon => ribbon_life(timeline, sustained_slot.is_some(), def.duration, spec.life),
            ShotPath::Model if !matches!(model_flight, ModelFlight::TargetLerp) && spec.life > 0.0 => (spec.life * TICK_HZ as f32).max(1.0),
            _ => flight,
        };
        let ribbon = spec.path == ShotPath::Ribbon;
        // A beam's flares (`stock_flares`): the muzzle flare of a class that carries `flareSprite`, the impact flare.
        let muzzle_flare = def
            .look
            .flare
            .as_ref()
            .filter(|f| ribbon && has_muzzle_flare(drawing_class(def)) && self.flare_sprite_usable(&f.sprite))
            .map(|f| FlareSpec { sprite: f.sprite.to_ascii_lowercase(), half: spec.radius * f.radius_multiplier, life: stock_flares::muzzle_life(spec.life, spec.travel) * TICK_HZ as f32 });
        // Only the beams on the phaser's timeline raise an impact flare or a shield cap when they arrive (read from the
        // executable, static): the other special ribbons arrive with nothing.
        let phaser_timeline = timeline == BeamTimeline::Phaser;
        let impact_flare = (ribbon && phaser_timeline).then(|| stock_flares::impact_spec(def, spec.radius)).flatten().filter(|f| self.flare_sprite_usable(&f.sprite));
        // A beam that ends where its target was is drawn to that place, whatever the target does next.
        let fixed_end = special.is_some_and(|s| s.fixed_end);
        let mut shot = cmds.spawn(StockShot {
            path: spec.path,
            shooter,
            weapon,
            target: *target,
            fired: clock.tick(),
            life,
            sprite: spec.sprite.to_ascii_lowercase(),
            radius: spec.radius,
            length: spec.length,
            colour,
            own_blend: spec.path == ShotPath::Sprite && is_hook_torpedo(content.0.profile(), def),
            light: def.look.light.clone(),
            origin: muzzle,
            travel: spec.travel,
            range: def.range.to_f32(),
            ignore_shield: def.base.ignore_shield.unwrap_or(false) || special.is_some_and(|s| s.skips_shield),
            stops_at_shield: super::rules::shots_stop_at_the_shield(content.0.profile()) && !def.base.ignore_shield.unwrap_or(false),
            missed: missed_end.is_some(),
            course: (to - muzzle).normalize_or(Vec3::Z),
            beneficial: def.base.beneficial == Some(true),
            miss,
            node,
            native_mount: native_muzzle.map(|_| hardpoint),
            target_node,
            a1_attachment,
            muzzle,
            per_tick,
            to,
            last_body: (pinned || fixed_end).then(|| Body::point(to)),
            last_end: to,
            shield_end: to,
            pinned: pinned || fixed_end,
            muzzle_flare,
            impact_flare,
            arrived: !phaser_timeline,
            hook_explosion: spec.path == ShotPath::Ribbon && phaser_timeline && def.look.impact_duration.is_some() && def.hull_impact.is_some(),
            // A shot that missed is not flown by the sim: the view never shows a row for it.
            flown: missed_end.is_none() && spec.path != ShotPath::Ribbon && (sta_sim::combat::flight::flies(content.0.profile(), content.0.weapon_features(def), def)
                    || def.ground_ordnance.is_some() && matches!(target, Target::Point(_)) && sta_sim::specials::follows_artillery(content.0.profile())),
            bound: None,
            start_distance: 0.0,
            progress: 0.0,
            muzzle_offset: Vec3::ZERO,
            aim_offset: Vec3::ZERO,
            unbound_fallback: false,
            end_height: None,
            sim_lost: false,
            colour_from: special.map_or(ShotColour::Sprite, |s| s.colour),
            fixed_end,
            shield_beam: special.and_then(|s| s.shield_beam),
            standing_raised: false,
            sustained_slot: sustained_slot.filter(|_| ribbon && (!phaser_timeline || def.bio_pulse_shot)),
            model_flight,
            geom: Geom::None,
            hidden_shooter: !self.client_draws(shooter),
        });
        // A model shot carries its model (spawned by `a1::attach_models`, the units' model code), placed and shown by
        // [`pose_models`].
        if let Some(name) = spec.model {
            let spawn_at = match model_flight {
                ModelFlight::Fixed { at, .. } => at,
                _ => muzzle,
            };
            shot.insert((fx::a1::OrdnanceModel { name, field: None }, Transform::from_translation(spawn_at), Visibility::Hidden));
        }
        true
    }
}
