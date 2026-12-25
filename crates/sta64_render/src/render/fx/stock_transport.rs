//! The Stock look's transporter effect (#1551 Armada I, #1790 the Armada II family): while a transport runs, an
//! animated glow on the carrier and on the target. The gate is
//! [`Effect::SpecialWeapons`](crate::render::profile::Effect::SpecialWeapons), registered by `a1.rs`; the Refit look
//! and the Native profile draw nothing here.
//!
//! The rules and their grades (read from data: a model or key; read from the executable, static: what the code does;
//! measured: on the original in a bench session):
//!
//! - **When**: for as long as the transport runs, on both ships, not per party; gone the tick it ends for any reason
//!   (Armada I measured; the Armada II family read from the executable, static: the transport's start fills the slot
//!   of both, its end and each way it is cancelled empty both). One per ship, however many transports it takes part
//!   in (read from the executable, static; with several carriers on one target the original clears the target's when
//!   any of them stops, which STA64 does not copy: it stays while one runs).
//! - **Sprite**: Armada I: [`SPRITE`] of the mounted sprite tables (a lookup name; no data key names it). The
//!   Armada II family (Sta2Classic, Fo3, FleetOps4, Fo4; one routine, unchanged by the Fleet Operations engines and
//!   hooks): the carrier's race's `transportSprite` on both ends, the target's race playing no part, and
//!   [`DEFAULT_TRANSPORT_SPRITE`] for a race that names none (read from the executable, static). Either way with the
//!   table's own flipbook and blend (read from data).
//! - **Size and place**: a screen-aligned square whose half size is the model's bounding radius, moved that far
//!   toward the eye (read from the executable, static, in both families). In Armada I, the database radius is the
//!   largest mesh vertex distance from the centre of its bounds (measured in Armada I), centred on the drawn body.
//!   In the Armada II family (read from the Armada II executable, static; FO3/FO4/Roots derived; #2335), the model
//!   bounding sphere is computed after the ODF's `scaleSOD` over every mesh vertex, every sprite node's quad corners
//!   (billboard: node translation `± (w, h, 0)` unrotated and unscaled; oriented: `(±w/2, ±h/2, 0)` transformed by
//!   the scaled node matrix), and every cloud emitter's box corners (`(-r, -r, -r)` and `(+r, +r, +r)` transformed by
//!   the scaled node matrix; spray and beam emitters add no points), and the glow is centred at the object's place
//!   plus that sphere's centre, unrotated.
//! - **Visibility**: only while the unit is drawn.
//! - **One slot per object** (#1700; read from the executable, static, in both families): the glow is one effect slot
//!   on the object ([`TransporterSlots`]), shared by a script's transporter-effect request and the ordinary
//!   transport. A request, or a transport starting, fills the slot only if it is empty, so the sprite is the one of
//!   whatever filled it first. A transport ending or cancelling clears it on carrier and target, a script glow
//!   included. The script's removal call names the object by its handle and clears the slot whichever add filled
//!   it, a running transport's glow included. There is no timer and no fade: a removed object takes its glow with it
//!   at once. A script's transporter-effect request names only the object; in the Armada II family it fills the slot
//!   with [`DEFAULT_TRANSPORT_SPRITE`] (read from the executable, static).
//! - **Whose race**: the carrier's current race (a script's set-race row, else its definition's).

use bevy::prelude::*;
use sta_assets::a2fmt::spr::{EmitterType, SpriteTable};
use sta_assets::model::{Model, NodeKind};
use sta_content::race::DEFAULT_TRANSPORT_SPRITE;
use sta_content::{ContentDb, ContentKey, Profile};
use sta_sim::EntityId;
use std::collections::{BTreeMap, BTreeSet};

use super::stock_shield_hits::database_radius;
use super::stock_shots::{PoseSprite, StockShots};
use crate::clock::AnimClock;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimLink};

/// The transport effect's sprite (a lookup name of the original; read from the executable, static). A mod's sprite
/// table may define it.
pub const SPRITE: &str = "xtransport";

/// The effect on one unit.
#[derive(Component, Debug, Clone)]
pub struct TransportGlow {
    pub unit: EntityId,
}

/// Which effect a game family draws on a transporting unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    /// Armada I: the fixed [`SPRITE`].
    ArmadaOne,
    /// The Armada II family: the carrier's race's `transportSprite`.
    ArmadaTwo,
}

fn family(profile: Profile) -> Option<Family> {
    match profile {
        Profile::Sta1Classic => Some(Family::ArmadaOne),
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(Family::ArmadaTwo),
        Profile::Native => None,
    }
}

/// The transport sprite of race `race` (a unit definition's race), lower case: its `transportSprite`, else the
/// engine's default.
pub fn race_sprite(db: &ContentDb, race: &str) -> String {
    db.rules().race_boarding(race).transport_sprite.filter(|s| !s.trim().is_empty()).as_deref().unwrap_or(DEFAULT_TRANSPORT_SPRITE).trim().to_ascii_lowercase()
}

/// The objects whose single transporter-effect slot is full (#1700), each with the sprite of the transport that
/// filled it (`None`: a script's request). The client's presentation consumer fills and clears it for the script's
/// calls; [`update`] applies transports starting and ending and draws it.
#[derive(Resource, Default, Debug)]
pub struct TransporterSlots {
    filled: BTreeMap<EntityId, Option<String>>,
    /// The transports seen last frame, to find the ones that started or ended.
    running: BTreeSet<(EntityId, EntityId)>,
}

impl TransporterSlots {
    /// A fill request: does nothing when the slot is already full.
    pub fn add(&mut self, on: EntityId) {
        self.filled.entry(on).or_insert(None);
    }
    /// The script's removal: empties the slot whoever filled it.
    pub fn remove(&mut self, on: EntityId) {
        self.filled.remove(&on);
    }
    pub fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.filled.keys().copied()
    }
    /// The sprite of the transport that filled `on`'s slot (`None`: empty, or filled by a script's request).
    pub fn sprite(&self, on: EntityId) -> Option<&str> {
        self.filled.get(&on)?.as_deref()
    }
    /// Mission end, restart, quit or load: nothing carries over to the next match.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// Apply the transports `rows` (`(carrier, target)`) that started or ended since the last call; `sprite` gives a
    /// starting transport's sprite from its carrier.
    fn follow(&mut self, rows: &[(EntityId, EntityId)], alive: impl Fn(EntityId) -> bool, sprite: impl Fn(EntityId) -> Option<String>) {
        let now: BTreeSet<_> = rows.iter().copied().collect();
        for &(a, b) in self.running.difference(&now) {
            self.filled.remove(&a);
            self.filled.remove(&b);
        }
        for &(a, b) in now.difference(&self.running) {
            let s = sprite(a);
            self.filled.entry(a).or_insert_with(|| s.clone());
            self.filled.entry(b).or_insert(s);
        }
        self.running = now;
        self.filled.retain(|&id, _| alive(id));
    }
}

/// A model's bounding sphere in left-handed model space (after `scaleSOD`), used to size and centre
/// the transport glow (#2335).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelSphere {
    /// Sphere centre in left-handed model space (added unrotated to the object's world position).
    pub centre: Vec3,
    /// Bounding radius in world units (also the glow billboard's half size and eye offset).
    pub radius: f32,
}

/// Compute the Armada II family's model bounding sphere after `scale` (`scaleSOD`, defaulting to
/// `1.0` when non-positive; read from the Armada II executable, static; FO3/FO4/Roots derived; #2335).
///
/// Accumulates:
/// - every mesh vertex transformed by its node's scaled model matrix;
/// - every sprite node whose `@sprite_node` definition exists in `tables`:
///   - billboard: the node's scaled translation `± (w, h, 0)` (unrotated, `(w, h)` unscaled);
///   - oriented: the four local corners `(±w/2, ±h/2, 0)` transformed by the node's scaled model matrix;
/// - every cloud emitter whose `@emitter` definition exists in `tables`: `(-r, -r, -r)` and
///   `(+r, +r, +r)` (where `r` is `cloud_radius`) transformed by the node's scaled model matrix.
///   Spray and beam emitters contribute no points.
///
/// The sphere centre is the midpoint of the accumulated points' AABB; the radius is the maximum
/// Euclidean distance of any accumulated point from that centre.
pub fn engine_model_sphere(model: &Model, tables: Option<&SpriteTable>, scale: f32) -> Option<ModelSphere> {
    let s = if scale > 0.0 { scale } else { 1.0 };
    let mut pts = Vec::new();
    for (i, node) in model.nodes.iter().enumerate() {
        let w = model.model_transform(i);
        match &node.kind {
            NodeKind::Mesh(m) => {
                for p in &m.positions {
                    pts.push(Vec3::from(w.transform_point(*p)) * s);
                }
            }
            NodeKind::Sprite => {
                if let Some(def) = tables.and_then(|t| t.sprite_node(node.sprite_node_id())) {
                    if def.billboard {
                        let t = Vec3::from(w.translation()) * s;
                        let (hw, hh) = (def.size[0], def.size[1]);
                        pts.push(Vec3::new(t.x - hw, t.y - hh, t.z));
                        pts.push(Vec3::new(t.x + hw, t.y - hh, t.z));
                        pts.push(Vec3::new(t.x + hw, t.y + hh, t.z));
                        pts.push(Vec3::new(t.x - hw, t.y + hh, t.z));
                    } else {
                        let (hw, hh) = (def.size[0] * 0.5, def.size[1] * 0.5);
                        for [cx, cy] in [[hw, -hh], [hw, hh], [-hw, hh], [-hw, -hh]] {
                            pts.push(Vec3::from(w.transform_point([cx, cy, 0.0])) * s);
                        }
                    }
                }
            }
            NodeKind::Emitter(id) => {
                if let Some(em) = tables.and_then(|t| t.emitter(id))
                    && em.emitter_type == EmitterType::Cloud
                {
                    let r = em.cloud_radius;
                    pts.push(Vec3::from(w.transform_point([-r, -r, -r])) * s);
                    pts.push(Vec3::from(w.transform_point([r, r, r])) * s);
                }
            }
            _ => {}
        }
    }
    let first = *pts.first()?;
    let (mut min, mut max) = (first, first);
    for &p in &pts[1..] {
        min = min.min(p);
        max = max.max(p);
    }
    let centre = (min + max) * 0.5;
    let r2 = pts.iter().fold(0.0f32, |acc, &p| acc.max((p - centre).length_squared()));
    Some(ModelSphere { centre, radius: r2.sqrt() })
}

/// Place the transport glow billboard from the unit's world position (Bevy space), its model
/// bounding sphere (added unrotated), and the camera position.
pub fn glow_pose(body_centre: Vec3, sphere: ModelSphere, eye: Option<Vec3>, sprite: &str) -> PoseSprite {
    let centre = body_centre + to_bevy(sphere.centre.to_array());
    let half = sphere.radius;
    let toward = eye.and_then(|eye| (eye - centre).try_normalize()).unwrap_or(Vec3::Y);
    PoseSprite { sprite: sprite.to_owned(), at: centre + toward * half, half, anim: None }
}

/// The effect's bounding sphere per unit definition, in world units (after `scaleSOD`).
/// `None`: the definition has no model in the mounted files.
#[derive(Resource, Default)]
pub struct GlowRadii(pub BTreeMap<ContentKey, Option<ModelSphere>>);

/// Keep one [`TransportGlow`] with its posed sprite on every drawn unit that takes part in a running transport.
#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut cmds: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ctx: StockShots,
    vfs: Option<Res<crate::shared::mounted::Mounted>>,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    visibility: Query<&InheritedVisibility>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut radii: ResMut<GlowRadii>,
    mut slots: ResMut<TransporterSlots>,
    mut live: Query<(Entity, &TransportGlow, &mut PoseSprite)>,
) {
    let view = link.curr();
    let db = &content.0;
    let family = family(db.profile());
    // The carrier's current race: a script's set-race row, else its definition's.
    let carrier_sprite = |id: EntityId| {
        let races = &view.attrs.races;
        let race = match races.binary_search_by_key(&id, |(e, _)| *e) {
            Ok(i) => races[i].1.as_str(),
            Err(_) => db.unit(view.unit(id)?.def)?.race.as_str(),
        };
        Some(race_sprite(db, race))
    };
    slots.follow(&view.transport_rows, |id| view.unit(id).is_some(), |carrier| (family == Some(Family::ArmadaTwo)).then(|| carrier_sprite(carrier)).flatten());
    let mut wanted: BTreeMap<EntityId, String> = BTreeMap::new();
    if ctx.special_weapons_stock() {
        for id in slots.ids() {
            let sprite = match family {
                Some(Family::ArmadaOne) => Some(SPRITE.to_owned()),
                // A script's request carries no sprite: the engine's fixed default (read from the executable, static).
                Some(Family::ArmadaTwo) => Some(slots.sprite(id).map_or(DEFAULT_TRANSPORT_SPRITE, |s| s).to_owned()),
                None => None,
            };
            if let Some(sprite) = sprite {
                wanted.insert(id, sprite);
            }
        }
    }
    if vfs.as_ref().is_some_and(|v| v.is_changed()) {
        radii.0.clear();
    }
    let eye = camera.single().ok().map(|c| c.translation());
    let alpha = clock.alpha();
    let mut pose_of = |id: EntityId, sprite: &str| -> Option<PoseSprite> {
        if !ctx.object_visible(id, &visibility) {
            return None;
        }
        let key = view.unit(id)?.def;
        let sphere = (*radii.0.entry(key).or_insert_with(|| {
            let (vfs, def) = (vfs.as_ref()?, content.0.unit(key)?);
            let (path, format) = sta_assets::find_model(&vfs.0, &def.model)?;
            let model = sta_assets::load_model(&vfs.0, &path, format).ok()?;
            let scale = def.scale.to_f32();
            match family {
                Some(Family::ArmadaTwo) => engine_model_sphere(&model, ctx.sprite_table(), scale),
                _ => Some(ModelSphere {
                    centre: Vec3::ZERO,
                    radius: database_radius(&model)? * if scale > 0.0 { scale } else { 1.0 },
                }),
            }
        }))?;
        let body_centre = ctx.body(&link, id, alpha, &offsets, None)?.centre;
        Some(glow_pose(body_centre, sphere, eye, sprite))
    };
    for (e, glow, mut pose) in &mut live {
        match wanted.remove(&glow.unit).and_then(|sprite| pose_of(glow.unit, &sprite)) {
            Some(next) => {
                if *pose != next {
                    *pose = next;
                }
            }
            None => cmds.entity(e).try_despawn(),
        }
    }
    for (unit, sprite) in wanted {
        if let Some(pose) = pose_of(unit, &sprite) {
            cmds.spawn((TransportGlow { unit }, pose));
        }
    }
}

#[cfg(test)]
#[path = "stock_transport_tests.rs"]
mod tests;
