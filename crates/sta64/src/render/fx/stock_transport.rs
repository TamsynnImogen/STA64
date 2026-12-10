//! The Stock look's Armada I transporter effect (#1551): while a transport runs, an animated glow on the carrier and
//! on the target. The gate is [`Effect::SpecialWeapons`](crate::render::profile::Effect::SpecialWeapons), registered by
//! `a1.rs`; other game families draw nothing here.
//!
//! The rules and their grades (read from data: a model or key; read from the executable, static: what the code does;
//! measured: on the original in a bench session):
//!
//! - **When**: for as long as the transport runs, on both ships, not per party; gone the tick it ends for any reason
//!   (measured). One per ship, however many transports it takes part in (read from the executable, static; with
//!   several carriers on one target the original clears the target's when any of them stops, which STA64 does not
//!   copy: it stays while one runs).
//! - **Sprite**: [`SPRITE`] of the mounted sprite tables (a lookup name; no data key names it), with the table's own
//!   flipbook and blend (read from data).
//! - **Size and place**: a screen-aligned square whose half size is the model's database radius (the largest vertex
//!   distance from the centre of its bounds; measured), about the unit, moved that far toward the eye (read from the
//!   executable, static).
//! - **Visibility**: only while the unit is drawn.
//! - **One slot per object** (#1700; Armada I read from the executable, static; Armada II not measured): the glow is
//!   one effect slot on the object ([`TransporterSlots`]), shared by a script's transporter-effect request and the
//!   ordinary transport. A request, or a transport starting, fills the slot only if it is empty. A transport ending
//!   or cancelling clears it on carrier and target, a script glow included. The script's removal call names the
//!   object by its handle and clears the slot whichever add filled it, a running transport's glow included. There
//!   is no timer and no fade: a removed object takes its glow with it at once.

use bevy::prelude::*;
use sta_content::{ContentKey, Profile};
use sta_sim::EntityId;
use std::collections::{BTreeMap, BTreeSet};

use super::stock_shield_hits::database_radius;
use super::stock_shots::{PoseSprite, StockShots};
use crate::clock::AnimClock;
use crate::sim_link::{ContentRes, SimLink};

/// The transport effect's sprite (a lookup name of the original; read from the executable, static). A mod's sprite
/// table may define it.
pub const SPRITE: &str = "xtransport";

/// The effect on one unit.
#[derive(Component, Debug, Clone)]
pub struct TransportGlow {
    pub unit: EntityId,
}

/// The objects whose single transporter-effect slot is full (#1700). The client's presentation consumer fills and
/// clears it for the script's calls; [`update`] applies transports starting and ending and draws it.
#[derive(Resource, Default, Debug)]
pub struct TransporterSlots {
    filled: BTreeSet<EntityId>,
    /// The transports seen last frame, to find the ones that started or ended.
    running: BTreeSet<(EntityId, EntityId)>,
}

impl TransporterSlots {
    /// A fill request: does nothing when the slot is already full.
    pub fn add(&mut self, on: EntityId) {
        self.filled.insert(on);
    }
    /// The script's removal: empties the slot whoever filled it.
    pub fn remove(&mut self, on: EntityId) {
        self.filled.remove(&on);
    }
    pub fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.filled.iter().copied()
    }
    /// Mission end, restart, quit or load: nothing carries over to the next match.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    fn follow(&mut self, rows: &[(EntityId, EntityId)], alive: impl Fn(EntityId) -> bool) {
        let now: BTreeSet<_> = rows.iter().copied().collect();
        for &(a, b) in self.running.difference(&now) {
            self.filled.remove(&a);
            self.filled.remove(&b);
        }
        for &(a, b) in now.difference(&self.running) {
            self.filled.insert(a);
            self.filled.insert(b);
        }
        self.running = now;
        self.filled.retain(|&id| alive(id));
    }
}

/// The effect's half size per unit definition, in world units: the database radius times the definition's scale.
/// `None`: the definition has no model in the mounted files.
#[derive(Resource, Default)]
pub struct GlowRadii(pub BTreeMap<ContentKey, Option<f32>>);

/// Keep one [`TransportGlow`] with its posed sprite on every drawn unit that takes part in a running transport.
#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    mut cmds: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ctx: StockShots,
    vfs: Option<Res<crate::viewer::Mounted>>,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    visibility: Query<&InheritedVisibility>,
    camera: Query<&GlobalTransform, crate::map::MainCamera>,
    mut radii: ResMut<GlowRadii>,
    mut slots: ResMut<TransporterSlots>,
    mut live: Query<(Entity, &TransportGlow, &mut PoseSprite)>,
) {
    let view = link.curr();
    let mut wanted: BTreeSet<EntityId> = BTreeSet::new();
    slots.follow(&view.transport_rows, |id| view.unit(id).is_some());
    if ctx.special_weapons_stock() && content.0.profile() == Profile::Sta1Classic {
        wanted.extend(slots.ids());
    }
    if vfs.as_ref().is_some_and(|v| v.is_changed()) {
        radii.0.clear();
    }
    let eye = camera.single().ok().map(|c| c.translation());
    let alpha = clock.alpha();
    let mut pose_of = |id: EntityId| -> Option<PoseSprite> {
        if !ctx.object_visible(id, &visibility) {
            return None;
        }
        let key = view.unit(id)?.def;
        let half = (*radii.0.entry(key).or_insert_with(|| {
            let (vfs, def) = (vfs.as_ref()?, content.0.unit(key)?);
            let (path, format) = sta_assets::find_model(&vfs.0, &def.model)?;
            let model = sta_assets::load_model(&vfs.0, &path, format).ok()?;
            let scale = def.scale.to_f32();
            Some(database_radius(&model)? * if scale > 0.0 { scale } else { 1.0 })
        }))?;
        let centre = ctx.body(&link, id, alpha, &offsets, None)?.centre;
        let toward = eye.and_then(|eye| (eye - centre).try_normalize()).unwrap_or(Vec3::Y);
        Some(PoseSprite { sprite: SPRITE.to_owned(), at: centre + toward * half, half })
    };
    for (e, glow, mut pose) in &mut live {
        match wanted.remove(&glow.unit).then(|| pose_of(glow.unit)).flatten() {
            Some(next) => {
                if *pose != next {
                    *pose = next;
                }
            }
            None => cmds.entity(e).try_despawn(),
        }
    }
    for unit in wanted {
        if let Some(pose) = pose_of(unit) {
            cmds.spawn((TransportGlow { unit }, pose));
        }
    }
}

#[cfg(test)]
#[path = "stock_transport_tests.rs"]
mod tests;
