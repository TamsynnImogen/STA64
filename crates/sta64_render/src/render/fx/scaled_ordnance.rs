//! The black hole creator's and the flux wave's models (#1989), every profile and look.
//!
//! The rules and their grades (read from the executables, static; the same code in every game that has the class):
//!
//! - **What.** The ordnance's `shotGeometry` model, drawn by the units' model code (its sprite and emitter nodes
//!   included), its `team*` groups in the renderer's shared team colour, as the other ordnance models
//!   ([`super::a1::OrdnanceModel`], `render::shared_team_colour`).
//! - **Size.** Uniformly `visualFactor` times the ordnance's scale, which grows from `initialScale` to `maxScale`,
//!   holds, and shrinks back ([`sta_content::stock_special::ModelScale`]); nothing is drawn while the scale is below
//!   [`ModelScale::DRAWN_FROM`]. The growth follows the animation clock between simulation steps, as the sim's reach
//!   does step by step.
//! - **Where.** Where the sim opened it (`appearance.scaled_shots`): the shooter's place, or the black hole's target.
//!   It does not move. It is drawn unturned (INTERIM: the ordnance's own facing is not traced).
//! - **When.** While the sim lists it; a place the local player cannot see draws nothing unless the player opened it
//!   (STA64's rule, as for the other special-weapon drawings).

use bevy::prelude::*;
use sta_content::stock_special::{ModelScale, StockSpecial};
use sta_content::{A2Effect, ContentDb, ContentKey, WeaponDef};
use sta_sim::appearance::ScaledShotRow;
use sta_sim::{TICK_HZ, Tick};

use super::a1::OrdnanceModel;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::fog::FogState;
use crate::render::units::to_bevy;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink};

/// One drawn black hole or flux wave, keyed by its weapon, its opening tick and its place.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaledOrdnance {
    pub key: RowKey,
}

/// What tells two rows apart: the weapon, the tick it opened and its place's bits.
pub type RowKey = (ContentKey, Tick, [i64; 3]);

pub fn row_key(row: &ScaledShotRow) -> RowKey {
    (row.weapon, row.opened, [row.at.x.to_bits(), row.at.y.to_bits(), row.at.z.to_bits()])
}

/// The growth timing and the scale rule of a black hole creator or flux wave weapon.
pub fn timing(weapon: &WeaponDef) -> Option<(Tick, Tick, ModelScale)> {
    match weapon.a2_special?.effect {
        A2Effect::Stock(StockSpecial::Singularity { growth, shrink, model, .. } | StockSpecial::FluxWave { growth, shrink, model, .. }) => {
            Some((growth, shrink, model))
        }
        _ => None,
    }
}

/// How far between `initialScale` (0) and `maxScale` (1) the ordnance is at `now` (ticks, fractional): the sim's
/// growth over `growth` ticks from `opened` and shrink over the last `shrink` ticks to `ends`, the smaller of the two.
pub fn fraction(now: f64, opened: Tick, ends: Tick, growth: Tick, shrink: Tick) -> f32 {
    let ratio = |num: f64, den: Tick| if den == 0 { 1.0 } else { (num / den as f64).clamp(0.0, 1.0) };
    ratio(now - opened as f64, growth).min(ratio(ends as f64 - now, shrink)) as f32
}

/// The drawn uniform scale of `row` at `now` (ticks), or `None` while it is not drawn.
pub fn drawn_scale(db: &ContentDb, row: &ScaledShotRow, now: f64) -> Option<f32> {
    let (growth, shrink, model) = timing(db.weapon(row.weapon)?)?;
    model.drawn(fraction(now, row.opened, row.ends, growth, shrink))
}

/// The model `weapon` is drawn as: its `shotGeometry` file stem, lower case.
pub fn model_name(weapon: &WeaponDef) -> Option<String> {
    let name = weapon.look.geometry.as_deref()?.trim().to_ascii_lowercase();
    let stem = name.strip_suffix(".sod").unwrap_or(&name).to_owned();
    (!stem.is_empty()).then_some(stem)
}

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    local: Option<Res<LocalPlayer>>,
    fog: Option<Res<FogState>>,
    mut live: Query<(Entity, &ScaledOrdnance, &mut Transform, &mut Visibility)>,
) {
    let db = &*content.0;
    let now = clock.now() * f64::from(TICK_HZ);
    let seen = |row: &ScaledShotRow| {
        local.as_ref().and_then(|l| l.0).is_none_or(|p| {
            p == row.owner || fog.as_ref().is_none_or(|f| f.grid.visible_at(row.at.x.to_f32(), row.at.z.to_f32()))
        })
    };
    let rows: Vec<&ScaledShotRow> = link.curr().appearance.scaled_shots.iter().filter(|r| seen(r)).collect();
    let mut drawn = std::collections::BTreeSet::new();
    for (e, fx, mut tf, mut vis) in &mut live {
        let Some(row) = rows.iter().find(|r| row_key(r) == fx.key) else {
            commands.entity(e).try_despawn();
            continue;
        };
        drawn.insert(fx.key);
        match drawn_scale(db, row, now) {
            Some(scale) => {
                tf.scale = Vec3::splat(scale);
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
    for row in rows {
        let key = row_key(row);
        if drawn.contains(&key) {
            continue;
        }
        let Some(name) = db.weapon(row.weapon).and_then(model_name) else { continue };
        let scale = drawn_scale(db, row, now);
        commands.spawn((
            Name::new("black hole or flux wave model"),
            crate::shared::match_markers::MatchEntity,
            ScaledOrdnance { key },
            OrdnanceModel { name, field: None },
            Transform::from_translation(to_bevy(row.at.to_f32())).with_scale(Vec3::splat(scale.unwrap_or(0.0))),
            if scale.is_some() { Visibility::Inherited } else { Visibility::Hidden },
        ));
    }
}

pub struct ScaledOrdnancePlugin;

impl Plugin for ScaledOrdnancePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            sync.in_set(GameSet::Interpolate).distributive_run_if(resource_exists::<SimLink>).distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

#[cfg(test)]
#[path = "scaled_ordnance_tests.rs"]
mod tests;
