//! The point light an object class carries under the Fleet Operations hooks (sweep slice M2, #1989).
//!
//! Rule (read from the hooks, static; the same hook in Fleet Operations 3, Evolution and Roots): every object class
//! that sets `lightColor` and has no light of its own yet carries a point light of that colour, with
//! `lightFalloffStart` and `lightFalloffRange` (absent: the engine's defaults, those of the ordnance light), at the
//! object's centre. Stock Armada I and II read `lightColor` on ordnance only (read from the executable, static), so
//! their objects carry none. The Native profile follows the hooks (STA64's choice: a mod may give any object a light).
//!
//! The light is lit by the engine's point-light routine with the other Stock point lights
//! (`render/stock/nebula_light.rs`). A nebula keeps its own light and takes no second one. STA64's own choices
//! (INTERIM): an object hidden from the player (fog, cloak) sheds no light, and the light follows the object as it is
//! drawn (last frame's place).

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use sta_content::{ContentDb, ContentKey, Profile, ShotLight};

use super::nebula_light::{PointLights, StockPointLight};
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// Whether objects of a game carry the light their class sets (see the module).
pub fn objects_carry_lights(profile: Profile) -> bool {
    matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native)
}

/// The light objects of definition `key` carry under `db`'s profile, if any.
pub fn object_light(db: &ContentDb, key: ContentKey) -> Option<ShotLight> {
    if !objects_carry_lights(db.profile()) {
        return None;
    }
    let def = db.unit(key)?;
    // A nebula has a light of its own (`nebula_light.rs`): the hook gives a light only to a class without one.
    if def.class.0.eq_ignore_ascii_case("nebula_obj") {
        return None;
    }
    ShotLight::from_odf(&def.raw)
}

/// The content the cache was filled from, and each definition's light.
type LightCache = (Option<Arc<ContentDb>>, HashMap<ContentKey, Option<ShotLight>>);

/// Each frame: the lights of the objects the player sees, for the Stock hulls' point lights.
pub(crate) fn collect(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    entities: Option<Res<SimEntities>>,
    objects: Query<(&GlobalTransform, Option<&InheritedVisibility>)>,
    mut lights: ResMut<PointLights>,
    mut cache: Local<LightCache>,
) {
    let mut now = Vec::new();
    if let (Some(link), Some(content), Some(entities)) = (link, content, entities)
        && objects_carry_lights(content.0.profile())
    {
        if cache.0.as_ref().is_none_or(|db| !Arc::ptr_eq(db, &content.0)) {
            *cache = (Some(content.0.clone()), HashMap::new());
        }
        for u in &link.curr().units {
            let light = cache.1.entry(u.def).or_insert_with(|| object_light(&content.0, u.def));
            let Some(light) = light.as_ref() else { continue };
            let Some(&e) = entities.0.get(&u.id) else { continue };
            let Ok((at, vis)) = objects.get(e) else { continue };
            if vis.is_some_and(|v| !v.get()) {
                continue;
            }
            now.push(StockPointLight::new(at.translation(), light));
        }
    }
    if lights.objects != now {
        lights.objects = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::UnitDef;

    fn db(profile: Profile, class: &str, odf: &str) -> ContentDb {
        let mut u = UnitDef::new("t_obj", class);
        u.raw = Arc::new(sta_odf::resolve("t_obj", &mut |_| Some(odf.into())).unwrap());
        ContentDb::builder().profile(profile).unit(u).build().unwrap()
    }

    #[test]
    fn only_the_fleet_operations_hooks_and_native_give_objects_a_light() {
        // Invented values.
        let text = "lightColor = 1 0.5 0\nlightFalloffStart = 300\n";
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let db = db(p, "scrap", text);
            let light = object_light(&db, db.key("t_obj").unwrap());
            assert_eq!(light.is_some(), matches!(p, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native), "{p:?}");
            if let Some(l) = light {
                assert_eq!((l.color, l.falloff_start, l.falloff_range), ([1.0, 0.5, 0.0], 300.0, ShotLight::DEFAULT_FALLOFF_RANGE));
            }
        }
    }

    #[test]
    fn an_object_without_a_colour_or_a_nebula_takes_no_light() {
        let plain = db(Profile::Fo4, "scrap", "lightFalloffStart = 300\n");
        assert_eq!(object_light(&plain, plain.key("t_obj").unwrap()), None);
        let nebula = db(Profile::Fo4, "nebula_obj", "lightColor = 1 1 1\n");
        assert_eq!(object_light(&nebula, nebula.key("t_obj").unwrap()), None);
    }
}
