//! What each game gets of the shield drawing. What a cap does in a running match is tested in
//! `stock_shield_hits_tests.rs`. Invented names, except the lookup names the code's own constants hold.

use std::sync::Arc;

use bevy::mesh::VertexAttributeValues;
use sta_content::{Profile::{self, *}, UnitDef};

use super::*;
use crate::render::fx::stock_shields_down::{self, default_model, down_model_name};

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

/// A craft that names a model of its own for every type.
fn craft() -> UnitDef {
    let keys = FLEET_OPS_HIT_KEYS.into_iter().chain(FLEET_OPS_TYPE_KEYS);
    let text: String = keys.map(|key| format!("{key} = \"Own_{key}.SOD\"\n")).collect();
    let mut unit = UnitDef::new("fixture", "craft");
    unit.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap());
    unit
}

#[test]
fn each_game_gets_its_list_of_types() {
    assert_eq!(games(|p| shield_types(p) == &SHIELD_TYPES[..7]), [Sta1Classic]);
    assert_eq!(games(|p| shield_types(p) == SHIELD_TYPES), [Native, Sta2Classic]);
    assert_eq!(games(|p| shield_types(p) == FLEET_OPS_SHIELD_TYPES), [Fo4, FleetOps4, Fo3]);
}

/// The default models are the first two types, whoever asks for them.
#[test]
fn each_game_gets_its_default_models() {
    assert_eq!(games(|p| default_cap_model(p) == DEFAULT_MODEL), [Native, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|p| default_model(p) == stock_shields_down::MODEL), [Native, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|p| default_model(p) == stock_shields_down::FLEET_OPS_MODEL), [Fo4, FleetOps4, Fo3]);
    for profile in Profile::ALL {
        assert_eq!([default_cap_model(profile), default_model(profile)], shield_types(profile)[..2], "{profile:?}");
    }
}

#[test]
fn only_the_hooks_draw_a_crafts_own_models() {
    let craft = craft();
    let hooks = [Fo4, FleetOps4, Fo3];
    let is = |model: Option<String>, name: &str| model.as_deref() == Some(name);
    assert_eq!(games(reads_cap_keys), hooks);
    assert_eq!(games(|p| is(impact_model(p, Some(&craft), 1.0), "own_shieldhit")), hooks);
    assert_eq!(games(|p| is(impact_model(p, Some(&craft), 0.1), "own_shieldhitcritical")), hooks);
    assert_eq!(games(|p| is(down_model_name(p, &craft), "own_shielddown")), hooks);
    let stock = [Native, Sta2Classic, Sta1Classic];
    assert_eq!(games(|p| impact_model(p, Some(&craft), 1.0).is_none() && impact_model(p, Some(&craft), 0.1).is_none()), stock);
    assert_eq!(games(|p| down_model_name(p, &craft).is_none()), stock);
    for profile in Profile::ALL {
        for (ty, key) in (1..).zip(FLEET_OPS_TYPE_KEYS) {
            let expected = match profile {
                Fo4 | FleetOps4 | Fo3 => Some(format!("own_{}", key.to_ascii_lowercase())),
                Sta1Classic if ty == 7 => None,
                Native | Sta2Classic | Sta1Classic => Some(SHIELD_TYPES[ty].to_ascii_lowercase()),
            };
            assert_eq!(special_type_model(profile, Some(&craft), ty), expected, "{profile:?} {key}");
        }
    }
}

#[test]
fn only_the_hooks_start_a_flipbook_at_its_hit() {
    assert_eq!(games(flipbook_starts_at_hit), [Fo4, FleetOps4, Fo3]);
}

/// Alone among the hooks, Roots takes the craft's down model for a type it does not know.
#[test]
fn only_roots_draws_the_down_model_for_an_unknown_type() {
    let craft = craft();
    assert_eq!(games(|p| type_model(p, Some(&craft), 1.0, None).as_deref() == Some("own_shielddown")), [Fo4]);
    assert_eq!(games(|p| type_model(p, Some(&craft), 1.0, None).as_deref() == Some("own_shieldhit")), [FleetOps4, Fo3]);
    assert_eq!(games(|p| type_model(p, Some(&craft), 1.0, None).is_none()), [Native, Sta2Classic, Sta1Classic]);
}

/// Native content rounds the default cap and fades every cap toward its rim; a game's own cap is drawn as authored.
#[test]
fn only_native_content_reshapes_the_cap() {
    let pos = vec![[0.0, 0.0, -2.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]];
    let surface = |profile, texture: &str| {
        cap_surface(pos.clone(), vec![[0.5; 2]; 3], vec![0, 1, 2], Some(texture.into()), Some(("tex4x4".into(), 0.0)), 4.0, profile)
    };
    let colours = |cap: &CapGeometry| match cap.mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colours)) => colours.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(games(|p| surface(p, DEFAULT_MODEL).smooth_ripple), [Native]);
    assert_eq!(games(|p| surface(p, DEFAULT_MODEL).mesh.count_vertices() == 3), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|p| surface(p, "backing").smooth_ripple), []);
    assert_eq!(games(|p| colours(&surface(p, "backing")) == [[1.0; 4], [0.0, 1.0, 1.0, 1.0], [0.0, 1.0, 1.0, 1.0]]), [Native]);
    assert_eq!(games(|p| colours(&surface(p, "backing")) == [[1.0; 4]; 3]), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
}
