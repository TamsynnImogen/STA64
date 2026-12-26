//! Which games draw their special weapons' ordnance in a way of its own. How each class is drawn is tested in
//! `stock_shots_tests.rs`.

use sta_content::Profile::{self, *};
use sta_content::{ShotLook, WeaponKind};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

/// A model shot of ordnance class `class`.
fn model_shot(class: &str) -> WeaponDef {
    let look = ShotLook { geometry: Some("shape.sod".into()), life_span: Some(2.0), ..default() };
    let mut shot = WeaponDef::new("fixture", class, WeaponKind::Projectile);
    shot.look = look;
    shot
}

#[test]
fn only_the_armada_two_family_has_looks_for_its_special_weapons() {
    let sprite_classes = [
        REPULSION_FIELD_CLASS, ULTRITIUM_BEAM_CLASS, POINT_DEFENCE_BEAM_CLASS, COLONY_BEAM_CLASS, PSIONIC_DISRUPTION_CLASS,
        CLAIRVOYANT_LINK_CLASS, REMODULATION_CLASS, PSYCHONIC_BLAST_CLASS, ACCELERATOR_CANNON_CLASS, ENERGY_SHIELD_CONVERTER_CLASS,
        SHIELD_INVERSION_CLASS, ION_STORM_CLASS, NEBULA_FLUX_CLASS, OVERRIDE_CLASS,
    ];
    let family = [Fo4, FleetOps4, Fo3, Sta2Classic];
    for class in sprite_classes {
        assert_eq!(games(|p| special_look(p, class).is_some()), family, "{class}");
        assert_eq!(games(|p| class_path_in(p, class).is_some()), family, "{class}");
    }
    for class in [MICRO_CLASS, TRANSWARP_DRIVE_CLASS, COMMANDO_CLASS] {
        let shot = model_shot(class);
        assert_eq!(games(|p| model_spec(p, &shot).is_some_and(|s| s.model.as_deref() == Some("shape"))), family, "{class}");
    }
}

/// The classes every game draws are nobody's special ones.
#[test]
fn the_common_classes_are_drawn_alike_in_every_game() {
    for class in ["phaser", "pphaser", "photontorpedo"] {
        assert_eq!(games(|p| special_look(p, class).is_none() && class_path_in(p, class) == class_path(class)), Profile::ALL, "{class}");
        assert_eq!(games(|p| model_spec(p, &model_shot(class)).is_none()), Profile::ALL, "{class}");
    }
}

/// Whose shield drawings are tinted with the stored colour.
#[test]
fn only_the_armada_two_family_tints_its_shields_with_the_stored_colour() {
    assert_eq!(games(|p| shield_tint_style(p) == STORED_TINT), [Fo4, FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(games(|p| shield_tint_style(p) == 0.0), [Native, Sta1Classic]);
}
