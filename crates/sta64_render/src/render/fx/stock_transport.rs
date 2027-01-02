//! The Stock look's glow on an object: the transporter effect (#1551 Armada I, #1790 the Armada II family), an
//! animated glow on the carrier and on the target while a transport runs, and the chant's glow on every craft an
//! ordnance of the chant kind holds. The gate is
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
//! - **Chant** (every original; read from the executables, static): a chant that starts on a craft fills the same slot
//!   with the sprite node [`CHANT_NODE`], drawn at the size and place of the transporter glow, in the node's own
//!   colour. Nothing else is asked: a derelict keeps it, and it shows whenever its craft is drawn (fog, cloak). Every
//!   chant on a craft has its own time, and the end of any one of them empties the slot for good, so where two overlap
//!   the glow goes with the first. In Roots a chant whose `TurnModifier` is exactly
//!   [`ShotLook::CHANT_GLOW_OFF`](sta_content::def::ShotLook::CHANT_GLOW_OFF) fills nothing (its end still empties the
//!   slot). Not copied: Roots lights such a chant too after a save is loaded.
//!   A sprite table may define the node black, which draws nothing, or leave it out, which fills nothing.
//! - **Whose race**: the carrier's current race (a script's set-race row, else its definition's).

use bevy::prelude::*;
use sta_assets::a2fmt::spr::{EmitterType, SpriteTable};
use sta_assets::model::{Model, NodeKind};
use sta_assets::spr_anim::{self, Value};
use sta_content::race::DEFAULT_TRANSPORT_SPRITE;
use sta_content::{ContentDb, ContentKey, Profile};
use sta_sim::specials::{StatusKind, StatusView};
use sta_sim::{EntityId, Tick};
use std::collections::{BTreeMap, BTreeSet};

use super::stock_shield_hits::database_radius;
use super::stock_shots::{PoseSprite, StockShots};
use crate::clock::AnimClock;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimLink};

/// The transport effect's sprite (a lookup name of the original; read from the executable, static). A mod's sprite
/// table may define it.
pub const SPRITE: &str = "xtransport";

/// The sprite node of the chant's glow (a lookup name of the originals; read from the executables, static). A mod's
/// sprite table may define it.
pub const CHANT_NODE: &str = "wdeathchant";

/// The glow on one unit.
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

/// What filled an object's effect slot, which is what it draws.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Glow {
    /// The engine's fixed transporter sprite: a script's request, and every transport of Armada I.
    Fixed,
    /// A transport of the Armada II family: the sprite of the carrier's race.
    Race(String),
    /// A chant: [`CHANT_NODE`].
    Chant,
}

/// The objects whose single effect slot is full (#1700), each with what filled it. The client's presentation consumer
/// fills and clears it for the script's calls; [`update`] applies transports and chants starting and ending and draws
/// it.
#[derive(Resource, Default, Debug)]
pub struct TransporterSlots {
    filled: BTreeMap<EntityId, Glow>,
    /// The transports seen last frame, to find the ones that started or ended.
    running: BTreeSet<(EntityId, EntityId)>,
    /// The chants seen last frame: the craft, the weapon and the end that names the chant.
    chants: BTreeSet<(EntityId, ContentKey, Tick)>,
}

impl TransporterSlots {
    /// A fill request: does nothing when the slot is already full.
    pub fn add(&mut self, on: EntityId) {
        self.filled.entry(on).or_insert(Glow::Fixed);
    }
    /// The script's removal: empties the slot whoever filled it.
    pub fn remove(&mut self, on: EntityId) {
        self.filled.remove(&on);
    }
    pub fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.filled.keys().copied()
    }
    /// Mission end, restart, quit or load: nothing carries over to the next match.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// Apply the transports `rows` (`(carrier, target)`) that started or ended since the last call; `glow` gives what
    /// a starting transport fills the slots with, from its carrier.
    fn follow(&mut self, rows: &[(EntityId, EntityId)], alive: impl Fn(EntityId) -> bool, glow: impl Fn(EntityId) -> Glow) {
        let now: BTreeSet<_> = rows.iter().copied().collect();
        for &(a, b) in self.running.difference(&now) {
            self.filled.remove(&a);
            self.filled.remove(&b);
        }
        for &(a, b) in now.difference(&self.running) {
            let g = glow(a);
            self.filled.entry(a).or_insert_with(|| g.clone());
            self.filled.entry(b).or_insert(g);
        }
        self.running = now;
        self.filled.retain(|&id, _| alive(id));
    }
    /// Apply the chants of `statuses` that ended or started since the last call; `lights`: a chant of this weapon
    /// fills the slot.
    fn follow_chants(&mut self, statuses: &[StatusView], lights: impl Fn(ContentKey) -> bool) {
        let now: BTreeSet<_> = statuses
            .iter()
            .filter_map(|s| match s.kind {
                StatusKind::Chant { weapon, ends } => Some((s.unit, weapon, ends)),
                _ => None,
            })
            .collect();
        for (unit, ..) in self.chants.difference(&now) {
            self.filled.remove(unit);
        }
        for &(unit, weapon, _) in now.difference(&self.chants) {
            if lights(weapon) {
                self.filled.entry(unit).or_insert(Glow::Chant);
            }
        }
        self.chants = now;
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
pub fn glow_pose(body_centre: Vec3, sphere: ModelSphere, eye: Option<Vec3>, sprite: &str, colour: Vec3) -> PoseSprite {
    let centre = body_centre + to_bevy(sphere.centre.to_array());
    let half = sphere.radius;
    let toward = eye.and_then(|eye| (eye - centre).try_normalize()).unwrap_or(Vec3::Y);
    PoseSprite { sprite: sprite.to_owned(), at: centre + toward * half, half, colour, anim: None }
}

/// The sprite (lower case) and the linear colour of the chant's glow at game time `t` seconds: [`CHANT_NODE`]'s own.
/// `None` where the table has no such node, or while the node is black or off: an added sprite then shows nothing.
fn chant_look(table: &SpriteTable, t: f32) -> Option<(String, Vec3)> {
    let node = table.sprite_node(CHANT_NODE)?;
    let colour = match node.animation.as_deref().and_then(|a| table.animation(a)).and_then(|a| spr_anim::value(a, t, spr_anim::LOOP)) {
        Some(Value::Draw(false)) => return None,
        Some(Value::Colour(c)) => c,
        _ => node.colour,
    };
    let colour = Color::srgb(colour[0], colour[1], colour[2]).to_linear().to_vec3();
    (colour.max_element() > 0.0).then(|| (node.sprite.to_ascii_lowercase(), colour))
}

/// The effect's bounding sphere per unit definition, in world units (after `scaleSOD`).
/// `None`: the definition has no model in the mounted files.
#[derive(Resource, Default)]
pub struct GlowRadii(pub BTreeMap<ContentKey, Option<ModelSphere>>);

/// Keep one [`TransportGlow`] with its posed sprite on every drawn unit whose effect slot is full.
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
    let transport_glow = |carrier| match family {
        Some(Family::ArmadaTwo) => carrier_sprite(carrier).map_or(Glow::Fixed, Glow::Race),
        Some(Family::ArmadaOne) | None => Glow::Fixed,
    };
    slots.follow(&view.transport_rows, |id| view.unit(id).is_some(), transport_glow);
    // The engine leaves the slot empty when the table has no such node (read from the executables, static).
    let has_node = ctx.sprite_table().is_some_and(|t| t.sprite_node(CHANT_NODE).is_some());
    slots.follow_chants(&view.a1_specials.statuses, |weapon| has_node && db.weapon(weapon).is_none_or(|w| !w.look.chant_glow_off));
    let chant = ctx.sprite_table().and_then(|t| chant_look(t, clock.now() as f32));
    let mut wanted: BTreeMap<EntityId, (String, Vec3)> = BTreeMap::new();
    if ctx.special_weapons_stock() {
        for (&id, glow) in &slots.filled {
            let look = match (family, glow) {
                (None, _) => None,
                (Some(_), Glow::Chant) => chant.clone(),
                (Some(Family::ArmadaOne), _) => Some((SPRITE.to_owned(), Vec3::ONE)),
                // A script's request carries no sprite: the engine's fixed default (read from the executable, static).
                (Some(Family::ArmadaTwo), Glow::Fixed) => Some((DEFAULT_TRANSPORT_SPRITE.to_owned(), Vec3::ONE)),
                (Some(Family::ArmadaTwo), Glow::Race(sprite)) => Some((sprite.clone(), Vec3::ONE)),
            };
            if let Some(look) = look {
                wanted.insert(id, look);
            }
        }
    }
    if vfs.as_ref().is_some_and(|v| v.is_changed()) {
        radii.0.clear();
    }
    let eye = camera.single().ok().map(|c| c.translation());
    let alpha = clock.alpha();
    let mut pose_of = |id: EntityId, (sprite, colour): &(String, Vec3)| -> Option<PoseSprite> {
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
        Some(glow_pose(body_centre, sphere, eye, sprite, *colour))
    };
    for (e, glow, mut pose) in &mut live {
        match wanted.remove(&glow.unit).and_then(|look| pose_of(glow.unit, &look)) {
            Some(next) => {
                if *pose != next {
                    *pose = next;
                }
            }
            None => cmds.entity(e).try_despawn(),
        }
    }
    for (unit, look) in wanted {
        if let Some(pose) = pose_of(unit, &look) {
            let mut glow = cmds.spawn((TransportGlow { unit }, pose));
            if !crate::render::textures::rules::plain_transport_glow(db.profile()) {
                glow.insert(super::stock_shots::OnlyWithPicture);
            }
        }
    }
}

#[cfg(test)]
#[path = "stock_transport_tests.rs"]
mod tests;
