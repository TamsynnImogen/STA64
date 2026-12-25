//! What the map view and the units view must agree on for objects that are drawn some other way than by their
//! definition: the click radius, and which planets lie under the fog.

/// The displayed radius of a producer planet without a model, before or after
/// its map-linked pick ghost is rebuilt from the content definition.
pub(crate) const PLANET_FALLBACK_RADIUS: f32 = 500.0;

fn producer_pick_radius(def: &sta_content::UnitDef) -> f32 {
    let radius = def.radius.to_f32();
    if radius > 0.0 {
        radius.max(5.0)
    } else {
        let scale = def.scale.to_f32();
        PLANET_FALLBACK_RADIUS * if scale > 0.0 { scale } else { 1.0 }
    }
}

/// The click radius of a sim object the map draws some other way (a planet, a resource node
/// without a mesh of its own): its definition's `radius`, for a thing a player can mine or colonise (a resource node, a
/// producer planet). `None` for scenery, background planets included.
pub(crate) fn ghost_pick_radius(def: &sta_content::UnitDef) -> Option<f32> {
    let r = def.radius.to_f32();
    if matches!(def.planet_role, Some(sta_content::PlanetRole::Background)) {
        return None;
    }
    if matches!(def.planet_role, Some(sta_content::PlanetRole::Producer)) {
        return Some(producer_pick_radius(def));
    }
    if def.resource.is_some() {
        return Some(resource_pick_radius(r));
    }
    // A map wormhole (a gate) can be hovered, inspected and selected; a right-click on it is a move
    // onto its centre (`sta_sim::context`), which the sim takes as a go-through where gates
    // travel. Content loading fills `radius` from the model, so a gate has this body today; one seen again after leaving sight is drawn by
    // the units view, which gives it no model radius, so this keeps its body.
    if def.class.0.eq_ignore_ascii_case("wormhole_obj") && r > 0.0 {
        return Some(r.max(5.0));
    }
    None
}

/// The radius a latinum nebula (a resource volume) is drawn as gas at, and so the
/// click radius of a resource node whose model has no extent of its own.
pub(crate) const FIELD_RADIUS: f32 = 100.0;

/// Click radius of a resource node from its model's bounding radius `r` (zero when the
/// model has no extent): a node with none (the latinum nebula's SOD has none) is a
/// volume, picked by the field it is drawn as.
pub(crate) fn resource_pick_radius(r: f32) -> f32 {
    if r > 0.0 { r.max(5.0) } else { FIELD_RADIUS }
}

/// Armada I's planets are map props: drawn whether or not their ground was ever explored, with the
/// shroud and the fog laid over them wherever those cover the ground behind (measured on the
/// original). Drawn by the background camera, they get exactly that from the layers it draws after
/// its objects. Armada II and the other profiles keep their sight rule (`render::fog_objects`).
pub(crate) fn planet_under_the_layers(profile: sta_content::Profile, class: &str) -> bool {
    profile == sta_content::Profile::Sta1Classic && class.eq_ignore_ascii_case("planet_obj")
}
