//! Which games draw their special weapons' ordnance in a way of its own. How each class is drawn is tested in
//! `stock_shots_tests.rs`.

use sta_content::Profile::{self, *};
use sta_content::{ShotLook, WeaponDef, WeaponKind};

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
        SHIELD_INVERSION_CLASS, ION_STORM_CLASS, NEBULA_FLUX_CLASS, OVERRIDE_CLASS, SHIP_COPIER_CLASS,
    ];
    let family = [Fo4, FleetOps4, Fo3, Sta2Classic];
    for class in sprite_classes {
        assert_eq!(games(|p| special_look(p, class).is_some()), family, "{class}");
        assert_eq!(games(|p| class_path_in(p, class).is_some()), family, "{class}");
    }
    let as_model = |class| games(|p| model_spec(p, &model_shot(class)).is_some_and(|s| s.model.as_deref() == Some("shape")));
    for class in [MICRO_CLASS, TRANSWARP_DRIVE_CLASS] {
        assert_eq!(as_model(class), family, "{class}");
    }
    // Armada I's commando team is its model too.
    assert_eq!(as_model(COMMANDO_CLASS), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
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

/// A craft with `now` of `max` shields.
fn shielded(now: i32, max: i32) -> sta_sim::UnitView {
    let n = sta_sim::Fixed::from_int;
    sta_sim::UnitView {
        id: sta_sim::EntityId(2),
        def: sta_sim::ContentKey::NONE,
        owner: sta_sim::PlayerId(1),
        pos: sta_sim::Vec3 { x: n(0), y: n(0), z: n(0) },
        heading: (n(0), n(1)),
        speed: n(0),
        hull: [n(100), n(100)],
        shields: [[n(now), n(max)]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE,
        progress: None,
    }
}

/// The standing effects `beam` raises on a craft with `now` of 80 shields, for ordnance made by `edit`.
fn effects(profile: Profile, beam: ShieldBeam, now: i32, edit: impl Fn(&mut WeaponDef)) -> Vec<(BeamEnd, usize)> {
    let mut def = WeaponDef::new("fixture", "beam", WeaponKind::Beam);
    edit(&mut def);
    beam.effects(profile, &def, &shielded(now, 80), &sta_content::UnitDef::new("t_target", "cruiser"))
}

/// Read from the executables, static: only Roots lets `ignoreShield` take the converter's effect away and damage turn
/// shield inversion's effect at its target into the plain hit.
#[test]
fn only_roots_reads_ignore_shield_on_the_converter_and_damage_on_shield_inversion() {
    use stock_shield_hits::{PLAIN_HIT, SHIELD_ADD, SHIELD_SUB};
    let family = [Fo4, FleetOps4, Fo3, Sta2Classic];
    let ignoring = |def: &mut WeaponDef| def.base.ignore_shield = Some(true);
    let hurting = |def: &mut WeaponDef| def.damage = sta_sim::Fixed::from_f64(0.01);
    let add = vec![(BeamEnd::Target, SHIELD_ADD)];
    let sub = vec![(BeamEnd::Target, SHIELD_SUB), (BeamEnd::Owner, SHIELD_ADD)];
    let plain = vec![(BeamEnd::Target, PLAIN_HIT), (BeamEnd::Owner, SHIELD_ADD)];
    for p in family {
        assert_eq!(effects(p, ShieldBeam::Converter, 40, |_| ()), add, "{p:?}");
        assert_eq!(effects(p, ShieldBeam::Converter, 40, ignoring), if p == Fo4 { vec![] } else { add.clone() }, "{p:?}");
        assert_eq!(effects(p, ShieldBeam::Converter, 40, hurting), add, "{p:?}");
        assert_eq!(effects(p, ShieldBeam::Inversion, 40, |_| ()), sub, "{p:?}");
        assert_eq!(effects(p, ShieldBeam::Inversion, 40, ignoring), vec![], "{p:?}");
        assert_eq!(effects(p, ShieldBeam::Inversion, 40, hurting), if p == Fo4 { plain.clone() } else { sub.clone() }, "{p:?}");
    }
}

/// The converter asks for a pool, however full; shield inversion for shields above zero.
#[test]
fn the_converter_raises_its_effect_on_empty_and_full_shields_and_inversion_not_on_empty_ones() {
    for now in [0, 40, 80] {
        assert_eq!(effects(Sta2Classic, ShieldBeam::Converter, now, |_| ()).len(), 1, "{now}");
        assert_eq!(effects(Sta2Classic, ShieldBeam::Inversion, now, |_| ()).len(), if now == 0 { 0 } else { 2 }, "{now}");
    }
    let def = WeaponDef::new("fixture", "beam", WeaponKind::Beam);
    let target = sta_content::UnitDef::new("t_target", "cruiser");
    assert_eq!(ShieldBeam::Converter.effects(Sta2Classic, &def, &shielded(0, 0), &target), vec![], "a craft without shields");
}

/// The Armada II family ends a flying shot on the raised shield and flies a shot that missed past its target; Armada
/// I is not read and keeps today's drawing; STA64's own content takes the miss rule only.
#[test]
fn the_armada_two_family_stops_shots_at_the_shield_and_flies_misses_past() {
    assert_eq!(games(rules::shots_stop_at_the_shield), [Fo4, FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(games(rules::missed_shots_fly_past), [Native, Fo4, FleetOps4, Fo3, Sta2Classic]);
    // In the Armada II family only a class with a miss of its own draws one.
    assert_eq!(games(rules::a_miss_of_any_class_is_drawn), [Native, Sta1Classic]);
}
