//! The point lights of special ordnance that no drawing of its own carries (#1954, #1989, #2334).
//!
//! Rule (read from the executables, static, every game): every live ordnance object whose definition sets `lightColor`
//! carries that light at its place, whatever its class and however its class is drawn. `stock_shots.rs` lights the shots
//! it draws and `a1.rs` the ordnance the view tracks; this module lights the rest, into
//! [`PointLights::carried`](crate::render::stock::nebula_light::PointLights):
//!
//! - **Shots without a stock drawing** ([`WeaponFx`]): at the head of a shot in flight, at the start of a beam.
//! - **The psionic disruption and the clairvoyant link** (Armada II family): the ordnance stays at the firing hardpoint
//!   while the special runs, after its ribbon is gone ([`SpecialLook::light_stays`](super::stock_shots::SpecialLook)).
//! - **The repulsion wave**: its ordnance stands where it was fired for its `lifeSpan`; what moves is the explosion it
//!   builds. INTERIM: read for the Armada II family, taken for Armada I; without a `lifeSpan` no light.
//! - **The nebula creator** (Armada II family): where its cloud stands, from the start of its growth to the end of its
//!   shrinking. INTERIM: at the cloud's centre, not at the hardpoint it left.
//!
//! An effect that sits on a target is no ordnance and carries none. As the drawings do, a light the player cannot see is
//! left out: one whose shooter the client does not draw only shines over ground in sight.

use bevy::prelude::*;
use sta_content::stock_special::{FieldKind, StockSpecial};
use sta_content::{A2Effect, ShotLight, WeaponDef};
use sta_sim::{EntityId, TICK_HZ};

use super::stock_shots::StockShots;
use super::weapons::{WeaponFx, point, shifted};
use crate::clock::AnimClock;
use crate::render::stock::nebula_light::{PointLights, StockPointLight};
use crate::render::units::to_bevy;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink};

/// The repulsion wave's ordnance class label.
const REPULSION_WAVE_CLASS: &str = "repulsionwave";

/// The firing hardpoint a [`RestingLight`] rides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mount {
    pub node: Option<Entity>,
    pub native: Option<u8>,
}

/// The light of an ordnance that rests while nothing of it is drawn.
#[derive(Component, Debug, Clone, PartialEq)]
pub(super) struct RestingLight {
    pub light: ShotLight,
    pub shooter: EntityId,
    /// Its shooter is one the client does not draw.
    pub hidden_shooter: bool,
    /// Where it is (render space).
    pub at: Vec3,
    /// The hardpoint it follows; `None`: it stands where it is.
    pub mount: Option<Mount>,
    /// The shooter's special slot it ends with.
    pub slot: Option<u8>,
    /// The game tick it ends at, where its time is what ends it.
    pub ends: Option<f64>,
}

/// Whether the light of `def`'s ordnance follows its row in the view, not its shot: its fire draws a shot for a moment
/// that is not where the ordnance is. A gravity mine without a row (`a1::tracked_kind`) has neither model nor light yet.
fn lit_from_the_view(def: &WeaponDef) -> bool {
    matches!(def.a2_special.map(|s| s.effect), Some(A2Effect::Stock(
        StockSpecial::Singularity { .. } | StockSpecial::FluxWave { .. } | StockSpecial::Probe | StockSpecial::GravityMine { .. }
        | StockSpecial::Field { kind: FieldKind::Nebula, .. })))
}

/// A repulsion wave fired: its ordnance's light stands there.
fn stand(mut cmds: Commands, content: Option<Res<ContentRes>>, new: Query<&WeaponFx, Added<WeaponFx>>) {
    let Some(content) = content else { return };
    for fx in &new {
        let Some(def) = content.0.weapon(fx.weapon).filter(|d| d.class.0 == REPULSION_WAVE_CLASS) else { continue };
        if let (Some(light), Some(life), Some(at)) = (&def.look.light, def.look.life_span.filter(|l| *l > 0.0), fx.light_place(fx.fired as f64)) {
            cmds.spawn(RestingLight {
                light: light.clone(),
                shooter: fx.shooter,
                hidden_shooter: fx.hidden_shooter(),
                at,
                mount: None,
                slot: None,
                ends: Some(fx.fired as f64 + f64::from(life) * f64::from(TICK_HZ)),
            });
        }
    }
}

/// Move each resting light with its hardpoint and end it with its time, its special or its shooter.
fn follow(
    mut cmds: Commands,
    link: Option<Res<SimLink>>,
    clock: Option<Res<AnimClock>>,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    ctx: StockShots,
    mut resting: Query<(Entity, &mut RestingLight)>,
) {
    let (Some(link), Some(clock)) = (link, clock) else { return };
    let (now, alpha) = (clock.now() * f64::from(TICK_HZ), clock.alpha());
    for (e, mut r) in &mut resting {
        let runs = r.ends.is_none_or(|ends| now < ends) && r.slot.is_none_or(|slot| sta_sim::specials::a1_special_active(link.curr(), r.shooter, slot));
        let place = match r.mount {
            None => Some(r.at),
            Some(m) => point(&link, r.shooter, alpha).map(|ship| {
                m.native.and_then(|slot| ctx.native_muzzle(&link, r.shooter, slot))
                    .unwrap_or(ship + m.node.and_then(|n| ctx.node_offset(r.shooter, n)).unwrap_or(Vec3::ZERO))
                    + shifted(&offsets, r.shooter)
            }),
        };
        match place.filter(|_| runs) {
            Some(at) if r.at != at => r.at = at,
            Some(_) => {}
            None => {
                cmds.entity(e).try_despawn();
            }
        }
    }
}

/// This frame's lights of this module (see there).
#[allow(clippy::too_many_arguments)]
fn collect(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    clock: Option<Res<AnimClock>>,
    local: Option<Res<LocalPlayer>>,
    ctx: StockShots,
    resting: Query<&RestingLight>,
    shots: Query<&WeaponFx>,
    mut lights: ResMut<PointLights>,
) {
    let mut now = Vec::new();
    if let (Some(link), Some(content)) = (link, content) {
        now.extend(resting.iter().filter(|r| !r.hidden_shooter || ctx.ground_in_sight(r.at)).map(|r| StockPointLight::new(r.at, &r.light)));
        let ticks = clock.as_deref().map_or(0.0, |c| c.now() * f64::from(TICK_HZ));
        for fx in &shots {
            let Some(def) = content.0.weapon(fx.weapon).filter(|d| d.class.0 != REPULSION_WAVE_CLASS && !lit_from_the_view(d)) else { continue };
            if let (Some(light), Some(at)) = (&def.look.light, fx.light_place(ticks))
                && (!fx.hidden_shooter() || ctx.ground_in_sight(at))
            {
                now.push(StockPointLight::new(at, light));
            }
        }
        let alpha = clock.as_deref().map_or(1.0, AnimClock::alpha);
        for probe in super::probes::seen(&link.curr().appearance.probes, alpha, local.as_ref().and_then(|l| l.0), |at| ctx.ground_in_sight(at)) {
            if let Some(light) = content.0.weapon(probe.weapon).and_then(|w| w.look.light.as_ref()) {
                now.push(StockPointLight::new(probe.head, light));
            }
        }
        for row in &link.curr().appearance.nebula_creators {
            let Some(light) = content.0.weapon(row.weapon).and_then(|w| w.look.light.as_ref()) else { continue };
            let at = to_bevy(row.at.to_f32());
            if local.as_ref().and_then(|l| l.0).is_none_or(|p| p == row.owner) || ctx.ground_in_sight(at) {
                now.push(StockPointLight::new(at, light));
            }
        }
    }
    if lights.carried != now {
        lights.carried = now;
    }
}

/// Added by the stock shots, whose [`PointLights`] these join.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        (stand, follow, collect).chain().after(super::stock_shots::update_shots).in_set(crate::app::GameSet::Interpolate),
    );
}

#[cfg(test)]
#[path = "special_lights_tests.rs"]
mod tests;
