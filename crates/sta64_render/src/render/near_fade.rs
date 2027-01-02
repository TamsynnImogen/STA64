//! A ship or station close to the camera turns see-through, so that it does not fill the view (Armada II family).
//!
//! Its opacity falls in a straight line with its radius over its distance from the camera, from full at
//! `cfgFADE_OUT_MIN_FOV` down by `cfgFADE_OUT_MAX` at `cfgFADE_OUT_MAX_FOV`, where `cfgFADE_OUT_ENABLED` in `RTS_CFG.h` is
//! on; not in a cineractive (read from the executable, static; that an object fades so, measured in Armada II). The stock
//! files of Armada II turn it on, Fleet Operations and Roots off (read from data). Every part is blended while it fades, as
//! under a cloak ([`UnitFade`]). Armada I has no such keys.

use bevy::prelude::*;
use sta_assets::cfg_h::CfgH;
use sta_content::Profile;

use super::fx::specials::{ManualFade, UnitFade};
use crate::shared::mounted::Mounted;
use sta_sim::world::EntityKind;
use crate::sim_link::{ContentRes, SimEntity, SimLink};

#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct NearFade {
    on: bool,
    /// Radius over distance where the fade starts and where it ends.
    from: f32,
    to: f32,
    /// How much of the opacity goes.
    most: f32,
}

impl NearFade {
    fn from_cfg(cfg: &CfgH) -> NearFade {
        let of = |name| cfg.f32(name).filter(|v| v.is_finite());
        match (of("cfgFADE_OUT_MIN_FOV"), of("cfgFADE_OUT_MAX_FOV"), of("cfgFADE_OUT_MAX")) {
            (Some(from), Some(to), Some(most)) if from < to => NearFade { on: of("cfgFADE_OUT_ENABLED").is_some_and(|v| v != 0.0), from, to, most },
            // A missing key leaves the engine's own number, which was not read.
            _ => NearFade::default(),
        }
    }

    /// The opacity of an object of `radius` whose centre is `distance` from the camera.
    fn opacity(&self, radius: f32, distance: f32) -> f32 {
        let ratio = radius / distance.max(f32::EPSILON);
        if !self.on || ratio <= self.from { 1.0 } else { (1.0 - (ratio.min(self.to) - self.from) * self.most / (self.to - self.from)).clamp(0.0, 1.0) }
    }
}

/// Whether the game has the fade.
fn has_near_fade(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false,
        Profile::Native => false, // Ours.
    }
}

/// Reads the mounted `RTS_CFG.h`, once for a mount and its content.
pub(super) fn load(vfs: Res<Mounted>, content: Res<ContentRes>, mut rule: ResMut<NearFade>) {
    if !vfs.is_changed() && !content.is_changed() {
        return;
    }
    let cfg = has_near_fade(content.0.profile()).then(|| sta_content::layered::cfg_h(&vfs.0, "RTS_CFG.h")).flatten();
    rule.set_if_neq(cfg.map_or_else(NearFade::default, |cfg| NearFade::from_cfg(&cfg)));
}

/// Gives each ship and station its opacity for its distance.
pub(super) fn fade_units(
    rule: Res<NearFade>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut units: Query<(&SimEntity, &GlobalTransform, &mut UnitFade), Without<ManualFade>>,
) {
    let eye = camera.iter().next().map(GlobalTransform::translation).filter(|_| rule.on && !crate::shared::run::cutscene_running(cine));
    for (id, at, mut fade) in &mut units {
        let radius = || {
            let def = content.0.unit(link.curr().unit(id.0)?.def)?;
            matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station).then(|| def.class_radius().to_f32())
        };
        let near = eye.and_then(|eye| Some(rule.opacity(radius()?, at.translation().distance(eye)))).unwrap_or(1.0);
        if fade.near != near {
            fade.near = near;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(on: u8) -> NearFade {
        NearFade::from_cfg(&CfgH::parse(&format!(
            "int cfgFADE_OUT_ENABLED = {on};\nfloat cfgFADE_OUT_MIN_FOV = 0.25;\nfloat cfgFADE_OUT_MAX_FOV = 0.75;\nfloat cfgFADE_OUT_MAX = 0.5;\n"
        )))
    }

    #[test]
    fn a_near_object_fades_by_its_radius_over_its_distance() {
        let seen = |distance| rule(1).opacity(100.0, distance);
        assert_eq!([seen(1000.0), seen(400.0), seen(200.0)], [1.0, 1.0, 0.75]);
        assert_eq!([seen(100.0), seen(1.0), seen(0.0)], [0.5; 3], "it stays at the end of the band");
        assert_eq!(rule(0).opacity(100.0, 100.0), 1.0, "switched off");
        assert_eq!(NearFade::from_cfg(&CfgH::parse("int cfgFADE_OUT_ENABLED = 1;\n")), NearFade::default());
    }
}
