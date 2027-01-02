//! Tests of the Stock look's weapon shots. The definitions, sprite tables and textures are authored
//! here; time is stepped by hand (one sim tick per frame), never read from the clock of the machine.
use super::*;
use crate::app::configure_sets;
use crate::render::profile::RenderProfile;
use crate::sim_link::SimEntities;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::{ContentBuilder, ContentDb, DefRef, Hardpoint, ShotCfg, ShotLook, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{Fixed, PlayerId, TickOutput, WorldSource, WorldView};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// An invented table: flipbook sprites, a tiled one and an alpha-blended one.
const TABLE: &str = "sprite_table\n@referenceWidth=128\n@referenceHeight=128\n@tmaterial=additive\n\
beamspr tex_beam 0 0 32 32 @anim=flip4\n\
tilespr tex_tile 0 32 32 32 @tile_u\n\
pulsespr tex_pulse 0 64 32 32\n\
torpspr tex_torp 0 96 32 32 @anim=flip4\n\
@tmaterial=alpha\n\
alphaspr tex_alpha 0 0 32 32\n\
@animation flip4\noffset 4 1.0 step\n@auto=row\n@keyframes\n";

fn table() -> SpriteTable {
    // The flares' sprites too: a flare sprite of its own and the impact flare's constant one.
    let text = TABLE.replacen("@tmaterial=alpha", &format!("flarespr tex_flare 0 0 32 32 @anim=flip4\n{} tex_impact 0 32 32 32 @anim=flip4\n@tmaterial=alpha", stock_flares::IMPACT_SPRITE), 1);
    SpriteTable::parse(text.as_bytes())
}

fn look(sprite: &str) -> ShotLook {
    ShotLook { sprite: Some(sprite.into()), radius: Some(4.0), ..default() }
}

fn weapon(odf: &str, class: &str, kind: WeaponKind, look: ShotLook) -> WeaponDef {
    let mut w = WeaponDef::new(odf, class, kind);
    w.look = look;
    w.range = Fixed::from_int(1000);
    if kind == WeaponKind::Projectile {
        w.shot_speed = Fixed::from_int(300);
    }
    w
}

/// A phaser with a one-second life and a fifth of it to grow and to retract.
fn phaser() -> WeaponDef {
    let flare = sta_content::ShotFlare { sprite: "flarespr".into(), radius_multiplier: 2.0 };
    weapon("w_phaser", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), travel_time_fraction: Some(0.2), flare: Some(flare), ..look("beamspr") })
}
fn pulse() -> WeaponDef {
    weapon("w_pulse", "pphaser", WeaponKind::Projectile, ShotLook { length: Some(30.0), ..look("pulsespr") })
}
fn torpedo() -> WeaponDef {
    weapon("w_torp", "photontorpedo", WeaponKind::Projectile, look("torpspr"))
}
fn tractor() -> WeaponDef {
    weapon("w_tractor", "tractor_bm", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("beamspr") })
}
/// A hologram generator's ordnance: a projectile kind drawn as a model beam (`mining_beam`) for its two-second `lifeSpan`.
fn hologen() -> WeaponDef {
    let mut w = weapon("w_holo", "hologenerator", WeaponKind::Projectile, ShotLook { life_span: Some(2.0), ..look("torpspr") });
    w.fx = Some("t_hologram_beam.sod".into());
    w.look.geometry = Some("t_hologram_beam.sod".into());
    w.shot_scale = Some(sta_content::def::ShotScale { radius: Fixed::from_int(2), length: Fixed::from_int(7) });
    w
}

/// Under the Stock look the hologram generator's shot is a beam (its model, `mining_beam`) for its ordnance's
/// `lifeSpan`, however its recipe is shaped; the Remaster look keeps today's drawing.
#[test]
fn under_stock_a_model_beam_class_is_a_beam_for_its_life_span() {
    let setup = Setup::new(ShotCfg::default()).fire(4, "w_holo", 5);
    let holo = setup.db.key("w_holo").unwrap().0;
    let beams = |profile| {
        let mut app = setup.app(Some(profile));
        let mut lives = std::collections::BTreeSet::new();
        for _ in 0..20 {
            app.update();
            let mut q = app.world_mut().query::<&super::super::weapons::WeaponFx>();
            lives.extend(q.iter(app.world()).filter(|f| f.weapon.0 == holo && f.kind == super::super::weapons::FxKind::Beam).map(|f| f.life.to_bits()));
        }
        lives.into_iter().map(f32::from_bits).collect::<Vec<_>>()
    };
    assert_eq!(beams(RenderProfile::Stock), vec![2.0 * sta_sim::TICK_HZ as f32]);
    assert!(beams(RenderProfile::Refit).iter().all(|l| *l != 2.0 * sta_sim::TICK_HZ as f32), "the Remaster look keeps today's drawing");
}

/// The Armada II family draws the repulsion field's shot as a pulse streak (its sprite, `Radius`, `Length`); Armada I
/// and Native keep today's drawing.
#[test]
fn the_repulsion_field_shot_is_a_streak_in_the_armada_two_family_only() {
    use sta_content::Profile;
    let t = table();
    let field = weapon("w_field", "rfield", WeaponKind::Projectile, ShotLook { length: Some(30.0), ..look("pulsespr") });
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let spec = stock_spec_in(RenderProfile::Stock, profile, &field, &t).unwrap_or_else(|| panic!("{profile:?}"));
        assert_eq!((spec.path, spec.length), (ShotPath::Streak, 30.0), "{profile:?}");
        assert_eq!(stock_spec_in(RenderProfile::Refit, profile, &field, &t), None, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(stock_spec_in(RenderProfile::Stock, profile, &field, &t), None, "{profile:?}");
    }
    assert!(!takes_team_colour("rfield"), "no colour of its own");
}

#[test]
fn which_classes_take_the_stock_path_in_each_look() {
    let t = table();
    let cases = [
        (phaser(), Some(ShotPath::Ribbon)),
        (pulse(), Some(ShotPath::Streak)),
        (torpedo(), Some(ShotPath::Sprite)),
        (weapon("a", "artillery", WeaponKind::Projectile, look("torpspr")), Some(ShotPath::Sprite)),
        (weapon("b", "plasmacannon", WeaponKind::Projectile, look("torpspr")), Some(ShotPath::Sprite)),
        (weapon("c", "polerontorpedo", WeaponKind::Projectile, look("torpspr")), Some(ShotPath::Sprite)),
        (weapon("d", "shieldremovingtorpedo", WeaponKind::Projectile, look("torpspr")), Some(ShotPath::Sprite)),
        (weapon("e", "chainpulsar", WeaponKind::Projectile, look("torpspr")), Some(ShotPath::Sprite)),
        // Every other class keeps today's drawing, whatever keys it carries: special beams, the mining
        // beam, a class nothing here knows.
        (tractor(), None),
        (weapon("f", "minebm", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("beamspr") }), None),
        (weapon("g", "holding_bm", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("beamspr") }), None),
        (weapon("h", "pdlbeam", WeaponKind::Beam, ShotLook { life_span: Some(0.2), ..look("beamspr") }), None),
        (weapon("i", "somethingnew", WeaponKind::Projectile, look("torpspr")), None),
    ];
    for (def, path) in &cases {
        assert_eq!(stock_spec(RenderProfile::Stock, def, &t).map(|s| s.path), *path, "{} under Stock", def.class.0);
        assert_eq!(stock_spec(RenderProfile::Refit, def, &t), None, "{} under Refit", def.class.0);
    }
}

/// #1783: a shot built on the engine's phaser class (`drawn_as`, a Fleet Operations `unibeam`) is drawn as a phaser,
/// muzzle flare included; without it the class keeps today's drawing. Invented values.
#[test]
fn a_shot_drawn_as_a_phaser_takes_the_ribbon_and_the_muzzle_flare() {
    let t = table();
    let uni = |drawn_as: Option<&str>| WeaponDef { look: ShotLook { drawn_as: drawn_as.map(str::to_owned), ..phaser().look }, ..weapon("w_uni", "unibeam", WeaponKind::Beam, look("beamspr")) };
    // Before: no stock drawing and no muzzle flare for the class.
    assert_eq!(stock_spec(RenderProfile::Stock, &uni(Some("phaser")), &t).map(|s| s.path), Some(ShotPath::Ribbon));
    assert!(has_muzzle_flare(drawing_class(&uni(Some("phaser")))));
    assert_eq!(stock_spec(RenderProfile::Stock, &uni(None), &t), None);
    assert!(!has_muzzle_flare(drawing_class(&uni(None))));
    assert_eq!(stock_spec(RenderProfile::Refit, &uni(Some("phaser")), &t), None);
}

#[test]
fn a_shot_without_what_the_drawing_reads_keeps_todays_drawing() {
    let t = table();
    let stock = |d: &WeaponDef| stock_spec(RenderProfile::Stock, d, &t);
    assert!(stock(&phaser()).is_some());
    // No Sprite, a sprite the table lacks, a sprite that is not additive, no Radius.
    assert!(stock(&WeaponDef { look: ShotLook { sprite: None, ..phaser().look }, ..phaser() }).is_none());
    assert!(stock(&WeaponDef { look: ShotLook { sprite: Some("nosuchsprite".into()), ..phaser().look }, ..phaser() }).is_none());
    assert!(stock(&WeaponDef { look: ShotLook { sprite: Some("alphaspr".into()), ..phaser().look }, ..phaser() }).is_none());
    assert!(stock(&WeaponDef { look: ShotLook { radius: None, ..phaser().look }, ..phaser() }).is_none());
    // A beam needs lifeSpan, a pulse needs Length.
    assert!(stock(&WeaponDef { look: ShotLook { life_span: None, ..phaser().look }, ..phaser() }).is_none());
    assert!(stock(&WeaponDef { look: ShotLook { length: None, ..pulse().look }, ..pulse() }).is_none());
    // The sprite name is looked up as the table does, not case-sensitively.
    assert!(stock(&WeaponDef { look: ShotLook { sprite: Some("BeamSpr".into()), ..phaser().look }, ..phaser() }).is_some());
}

#[test]
fn only_the_phaser_class_has_a_muzzle_flare_and_the_team_colour_classes_are_listed() {
    assert!(has_muzzle_flare("phaser"));
    for c in ["pphaser", "photontorpedo", "artillery", "tractor_bm", "pdlbeam"] {
        assert!(!has_muzzle_flare(c), "{c}");
    }
    for c in ["phaser", "pphaser", "photontorpedo", "polerontorpedo", "shieldremovingtorpedo"] {
        assert!(takes_team_colour(c), "{c}");
    }
    for c in ["artillery", "plasmacannon", "chainpulsar", "tractor_bm"] {
        assert!(!takes_team_colour(c), "{c}");
    }
}

#[test]
fn the_shots_effect_is_registered_as_stock_and_the_weapons_effect_is_not() {
    let mut app = App::new();
    app.add_plugins(StockShotsPlugin);
    let e = app.world().resource::<ProfileEffects>();
    assert!(e.has_stock(Effect::Shots));
    assert!(!e.has_stock(Effect::Weapons), "a class without a stock drawing keeps Refit's in both looks");
    assert_eq!(e.implementation(RenderProfile::Stock, Effect::Shots), RenderProfile::Stock);
    assert_eq!(e.implementation(RenderProfile::Refit, Effect::Shots), RenderProfile::Refit);
    assert_eq!(e.implementation(RenderProfile::Stock, Effect::Weapons), RenderProfile::Refit);
}

#[test]
fn a_ribbon_is_the_full_radius_wide_with_its_side_from_the_eye() {
    // The eye above the middle of a beam along +X: the side vector is along Z.
    let c = ribbon_corners(Vec3::new(5.0, 10.0, 0.0), Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), 4.0);
    let expect = [Vec3::new(0.0, 0.0, 2.0), Vec3::new(10.0, 0.0, 2.0), Vec3::new(10.0, 0.0, -2.0), Vec3::new(0.0, 0.0, -2.0)];
    for (got, want) in c.iter().zip(expect) {
        assert!(got.distance(want) < 1e-5, "{got} against {want}");
    }
    assert!((c[0].distance(c[3]) - 4.0).abs() < 1e-5, "Radius is the full width");
    // From the other side the same ribbon turns with the eye.
    let c = ribbon_corners(Vec3::new(5.0, -10.0, 0.0), Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), 4.0);
    assert!(c[0].distance(Vec3::new(0.0, 0.0, -2.0)) < 1e-5);
    // An eye on the beam's own line still gives a ribbon.
    let c = ribbon_corners(Vec3::new(-5.0, 0.0, 0.0), Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), 4.0);
    assert!((c[0].distance(c[3]) - 4.0).abs() < 1e-5);
}

#[test]
fn a_streak_runs_from_its_head_back_by_the_shorter_of_its_length_and_the_distance_flown() {
    let (head, tail) = streak_ends(Vec3::ZERO, Vec3::X, Vec3::new(100.0, 0.0, 0.0), 30.0);
    assert_eq!((head, tail), (Vec3::new(100.0, 0.0, 0.0), Vec3::new(70.0, 0.0, 0.0)));
    let (head, tail) = streak_ends(Vec3::ZERO, Vec3::X, Vec3::new(20.0, 0.0, 0.0), 30.0);
    assert_eq!((head, tail), (Vec3::new(20.0, 0.0, 0.0), Vec3::ZERO), "no longer than it has flown");
    // The texture starts at the head: the ribbon is laid out head first.
    let c = ribbon_corners(Vec3::new(50.0, 10.0, 0.0), head, tail, 6.0);
    assert!(((c[0] + c[3]) * 0.5).distance(head) < 1e-5 && ((c[1] + c[2]) * 0.5).distance(tail) < 1e-5);
}

#[test]
fn a_billboard_is_a_screen_aligned_square_of_twice_its_half_size_never_rotated() {
    let c = billboard_corners(Vec3::new(1.0, 2.0, 3.0), Vec3::X, Vec3::Y, 8.0);
    assert_eq!(c[1] - c[0], Vec3::new(16.0, 0.0, 0.0));
    assert_eq!(c[0] - c[3], Vec3::new(0.0, 16.0, 0.0));
    assert_eq!((c[0] + c[2]) * 0.5, Vec3::new(1.0, 2.0, 3.0));
    // For a camera turned about, the square follows its right and up, and stays square.
    let (r, u) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0));
    let c = billboard_corners(Vec3::ZERO, r, u, 8.0);
    assert_eq!(c[1] - c[0], Vec3::new(0.0, 0.0, 16.0));
}

#[test]
fn the_beam_grows_stands_and_retracts_without_a_fade() {
    let (s, e) = (Vec3::ZERO, Vec3::new(0.0, 0.0, 100.0));
    let at = |f: f32| beam_segment(s, e, (1.0 - f) * 100.0, 100.0, 0.1);
    // f = 0.95: growing, half way out.
    let (a, b) = at(0.95);
    assert!(a.distance(s) < 1e-4 && b.distance(Vec3::new(0.0, 0.0, 50.0)) < 1e-3, "{a} {b}");
    // f = 0.5: full.
    assert_eq!(at(0.5), (s, e));
    // f = 0.05: retracting, the tail half way in.
    let (a, b) = at(0.05);
    assert!(b.distance(e) < 1e-4 && a.distance(Vec3::new(0.0, 0.0, 50.0)) < 1e-3, "{a} {b}");
    // The edges: nothing at the muzzle at the first instant, nothing at the target at the last.
    assert!(beam_segment(s, e, 0.0, 100.0, 0.1).1.distance(s) < 1e-4);
    assert!(beam_segment(s, e, 100.0, 100.0, 0.1).0.distance(e) < 1e-4);
    // It is full from the end of the grow to the start of the retract, and the grow is linear.
    for f in [0.9, 0.7, 0.3, 0.1] {
        assert_eq!(at(f), (s, e), "f = {f}");
    }
    assert!((at(0.975).1.z - 25.0).abs() < 1e-3);
    // No travel fraction: full from the first instant.
    assert_eq!(beam_segment(s, e, 0.0, 100.0, 0.0), (s, e));
}

fn body(centre: Vec3) -> Body {
    Body { centre, heading: Vec3::NEG_Z, a1_rotation: None, radius: 10.0, shield_hull: None, shields_up: false, planet: false, hardpoint: None, shield_scale: 1.0 }
}

#[test]
fn an_armada_one_beam_intersects_the_pitched_shield_surface() {
    let rotation = crate::render::units::flight_rotation([0.0, 1.0], [0.6, 0.4]);
    let forward = rotation * Vec3::NEG_Z;
    assert!(forward.y > 0.5);
    let hull = Body { shields_up: true, a1_rotation: Some(rotation), ..body(Vec3::ZERO) };
    let end = beam_end(forward * 200.0, &hull, false);
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, hull.radius);
    assert!(end.distance(forward * axes.z) < 1e-3, "{end}");
}

#[test]
fn a_beam_ends_on_the_shield_ellipsoid_while_shields_are_up_else_on_a_hardpoint_or_a_planets_sphere() {
    let start = Vec3::new(0.0, 0.0, 200.0);
    let centre = Vec3::ZERO;
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, 10.0);
    // Shields up, the ordnance does not ignore them: the ellipsoid, along the heading (z) on a line in z.
    let up = Body { shields_up: true, hardpoint: Some(Vec3::new(3.0, 0.0, 4.0)), ..body(centre) };
    let end = beam_end(start, &up, false);
    assert!(end.distance(Vec3::new(0.0, 0.0, axes.z)) < 1e-3, "{end}");
    // The same shield seen from the side: the shorter axis.
    let end = beam_end(Vec3::new(200.0, 0.0, 0.0), &up, false);
    assert!(end.distance(Vec3::new(axes.x, 0.0, 0.0)) < 1e-3, "{end}");
    // On the ellipsoid in any direction.
    let end = beam_end(Vec3::new(120.0, 80.0, -60.0), &up, false);
    let p = end / axes;
    assert!((p.length() - 1.0).abs() < 1e-3, "{p}");
    // Ordnance that ignores shields, or shields down: the chosen hardpoint, else the centre.
    assert_eq!(beam_end(start, &up, true), Vec3::new(3.0, 0.0, 4.0));
    assert_eq!(beam_end(start, &Body { shields_up: false, ..up.clone() }, false), Vec3::new(3.0, 0.0, 4.0));
    assert_eq!(beam_end(start, &body(centre), false), centre);
    // A planet: the bounding sphere towards the muzzle, shields or not.
    let planet = Body { planet: true, shields_up: true, radius: 50.0, ..body(centre) };
    assert!(beam_end(start, &planet, false).distance(Vec3::new(0.0, 0.0, 50.0)) < 1e-4);
    // A muzzle inside the shield has nothing to cross.
    assert_eq!(beam_end(Vec3::new(0.0, 0.0, 1.0), &up, false), Vec3::new(0.0, 0.0, 1.0));
}

/// Roots' `shieldScale` (the body's `shield_scale`) moves a beam's end out to the ellipsoid with its radii times the key,
/// about the same centre; 1 leaves it on the craft's own ellipsoid.
#[test]
fn a_beam_ends_on_the_ellipsoid_scaled_by_the_shield_scale() {
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, 10.0);
    let up = Body { shields_up: true, ..body(Vec3::ZERO) };
    let scaled = Body { shield_scale: 1.2, ..up.clone() };
    let end = beam_end(Vec3::new(0.0, 0.0, 200.0), &scaled, false);
    assert!(end.distance(Vec3::new(0.0, 0.0, axes.z * 1.2)) < 1e-3, "{end}");
    let start = Vec3::new(120.0, 80.0, -60.0);
    let (plain, big) = (beam_end(start, &up, false), beam_end(start, &scaled, false));
    assert!(big.distance(plain * 1.2) < 1e-3, "{plain} {big}");
    // Ignoring shields, the hull end does not move.
    assert_eq!(beam_end(start, &scaled, true), Vec3::ZERO);
}

/// A flying shot ends where its course to its hull node meets the raised shield, not on the line to the shield's
/// centre and not at the node; with the shields down, from inside the shape, at a planet or without the rule, at the
/// node.
#[test]
fn a_flying_shot_ends_where_its_course_to_the_node_meets_the_raised_shield() {
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, 10.0);
    let node = Vec3::new(3.0, 0.0, 4.0);
    let up = Body { shields_up: true, hardpoint: Some(node), ..body(Vec3::ZERO) };
    let start = Vec3::new(40.0, 20.0, 200.0);
    let end = projectile_end(start, &up, true);
    assert!(((end / axes).length() - 1.0).abs() < 1e-3, "on the shield shape: {end}");
    // On the straight course from the start to the node, before the node.
    let (course, to_end) = ((node - start).normalize(), end - start);
    assert!(to_end.cross(course).length() < 1e-2, "off the course: {end}");
    assert!(to_end.dot(course) > 0.0 && to_end.length() < start.distance(node), "{end}");
    // A beam from the same place ends elsewhere: on the line to the centre.
    assert!(end.distance(beam_end(start, &up, false)) > 0.1);
    assert_eq!(shield_crossing(start, node, &up), Some(end));
    // The radii times Roots' `shieldScale`: the shot ends sooner.
    let scaled = Body { shield_scale: 1.5, ..up.clone() };
    let sooner = projectile_end(start, &scaled, true);
    assert!(((sooner / (axes * 1.5)).length() - 1.0).abs() < 1e-3 && sooner.distance(start) < end.distance(start), "{sooner}");
    // No shield in the way: the node.
    assert_eq!(projectile_end(start, &Body { shields_up: false, ..up.clone() }, true), node);
    assert_eq!(projectile_end(start, &up, false), node, "ordnance that ignores shields, or a game without the rule");
    assert_eq!(projectile_end(Vec3::new(0.0, 0.0, 1.0), &up, true), node, "fired from inside the shape");
    assert_eq!(shield_crossing(Vec3::new(0.0, 0.0, 1.0), node, &up), None);
    // A course that stops short of the shape, or passes it by, does not meet it.
    assert_eq!(shield_crossing(start, start + (node - start) * 0.5, &up), None);
    assert_eq!(shield_crossing(start, start + Vec3::X * 500.0, &up), None);
    // A planet: its sphere towards the start, shields or not.
    let planet = Body { planet: true, shields_up: true, radius: 50.0, ..body(Vec3::ZERO) };
    assert_eq!(projectile_end(start, &planet, true), beam_end(start, &planet, true));
}

/// A shot that missed is aimed one radius beside its target's centre, across the line of fire, in any direction
/// about that line.
#[test]
fn a_missed_shot_is_aimed_one_radius_beside_the_centre_across_the_line_of_fire() {
    let (start, centre) = (Vec3::new(10.0, 5.0, 0.0), Vec3::new(10.0, 5.0, -600.0));
    let mut seen = Vec::new();
    for step in 0..8 {
        let aim = miss_aim(start, centre, 30.0, step as f32 / 8.0).unwrap();
        assert!((aim.distance(centre) - 30.0).abs() < 1e-3, "{aim}");
        assert!((aim - centre).dot((centre - start).normalize()).abs() < 1e-3, "across the line of fire: {aim}");
        assert!(seen.iter().all(|other: &Vec3| other.distance(aim) > 1.0), "each turn its own side");
        seen.push(aim);
    }
    assert_eq!(miss_aim(centre, centre, 30.0, 0.25), None, "no line of fire");
}

#[test]
fn a_flipbook_frame_follows_the_game_time_and_the_duration_override() {
    let t = table();
    let plain = ShotSprite::resolve(&t, "beamspr", None).unwrap();
    let fast = ShotSprite::resolve(&t, "beamspr", Some(0.5)).unwrap();
    let zero = ShotSprite::resolve(&t, "beamspr", Some(0.0)).unwrap();
    // Four frames along a row, each a rectangle wide (a quarter of the page), one second round.
    let u = |s: &ShotSprite, time: f32| s.rect_at(time)[0];
    assert!((u(&plain, 0.0) - 0.0).abs() < 1e-6 && (u(&plain, 0.3) - 0.25).abs() < 1e-6 && (u(&plain, 0.55) - 0.5).abs() < 1e-6);
    // 0.5 s round: the same time is a later frame.
    assert!((u(&fast, 0.3) - 0.5).abs() < 1e-6, "{}", u(&fast, 0.3));
    // A zero duration is no override.
    assert_eq!(zero.rect_at(0.3), plain.rect_at(0.3));
    // The rectangle keeps its size, and the loop wraps.
    assert_eq!(&plain.rect_at(0.3)[2..], &[0.25, 0.25]);
    assert_eq!(plain.rect_at(0.3), plain.rect_at(1.3));
    // A sprite without a flipbook stands.
    let still = ShotSprite::resolve(&t, "pulsespr", Some(2.0)).unwrap();
    assert_eq!(still.rect_at(0.0), still.rect_at(7.7));
    assert!(ShotSprite::resolve(&t, "nosuchsprite", None).is_none());
    assert!(ShotSprite::resolve(&t, "tilespr", None).unwrap().tile_u);
}

#[test]
fn every_flipbook_runs_on_the_game_clock_which_stands_while_paused() {
    let t = table();
    let s = ShotSprite::resolve(&t, "torpspr", None).unwrap();
    let mut clock = AnimClock::new(crate::clock::ClockMode::Wall, 0);
    let frame = |clock: &mut AnimClock, dt: f64| {
        for _ in 0..clock.begin_frame(dt) {
            clock.ticked();
        }
        clock.end_frame();
    };
    for _ in 0..10 {
        frame(&mut clock, 0.05);
    }
    let (now, wall) = (clock.now(), clock.wall());
    clock.set_paused(true);
    let frozen = s.rect_at(clock.now() as f32);
    for _ in 0..40 {
        frame(&mut clock, 0.05);
        assert_eq!(s.rect_at(clock.now() as f32), frozen, "the flipbook moved while paused");
    }
    assert_eq!(clock.now(), now);
    assert!(clock.wall() > wall, "the wall clock, which stock's flipbooks do not use, ran on");
    clock.set_paused(false);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..60 {
        frame(&mut clock, 0.05);
        seen.insert((s.rect_at(clock.now() as f32)[0] * 100.0) as i32);
    }
    assert_eq!(seen.len(), 4, "all four frames show again once it runs");
}

#[test]
fn the_material_adds_exactly_and_writes_no_depth() {
    use bevy::render::render_resource::{ColorTargetState, DepthStencilState, FragmentState, TextureFormat};
    let mut d = RenderPipelineDescriptor {
        fragment: Some(FragmentState {
            targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba8UnormSrgb, blend: Some(BlendState::ALPHA_BLENDING), write_mask: Default::default() })],
            ..default()
        }),
        depth_stencil: Some(DepthStencilState { format: TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(bevy::render::render_resource::CompareFunction::GreaterEqual), stencil: default(), bias: default() }),
        ..default()
    };
    additive_state(&mut d);
    let over = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
    let target = d.fragment.as_ref().unwrap().targets[0].as_ref().unwrap();
    assert_eq!(target.blend, Some(BlendState { color: over, alpha: over }), "premultiplied: an additive drawing outputs alpha 0 and so adds exactly");
    let ds = d.depth_stencil.as_ref().unwrap();
    assert_eq!(ds.depth_write_enabled, Some(false), "depth write off");
    assert_eq!(ds.depth_compare, Some(bevy::render::render_resource::CompareFunction::GreaterEqual), "the depth test stays as the pipeline has it");
    assert_eq!(d.primitive.cull_mode, None);
    assert_eq!(StockShotMaterial { params: default(), texture: default() }.alpha_mode(), AlphaMode::Premultiplied, "a blended pass, after the opaque ones");
}

/// The sparks of a hull hit, a dying hull and a repair are quads of the shots' own batches, so the depth test of
/// [`the_material_adds_exactly_and_writes_no_depth`] hides them behind a hull as it does a shot.
#[test]
fn sparks_are_drawn_in_the_shots_batches() {
    let sprites = ShotSprites::build(&table(), &ContentBuilder::default().weapon(phaser()).build().unwrap());
    for kind in [FlareKind::HullHit, FlareKind::DeathSpark, FlareKind::RepairSpark] {
        let spark = Flare {
            kind, object: EntityId(1), sprite: "flarespr".into(), half: 2.0, colour: Vec3::ONE, born: 0.0, life: 10.0,
            anchor: Anchor::Frame(Vec3::ZERO), at: Vec3::ZERO, shown: true,
        };
        let shot = PoseSprite { sprite: "flarespr".into(), at: Vec3::X, half: 2.0, colour: Vec3::ONE, anim: None };
        let geo = lay_out(std::iter::empty(), std::iter::once(&spark), std::iter::once(&shot), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y);
        assert_eq!(geo.iter().map(|(k, g)| (k.as_str(), g.idx.len() / 6)).collect::<Vec<_>>(), [("flarespr", 2)], "{kind:?}");
    }
}

/// A probe's streak is one ribbon in its sprite's batch, `Radius` wide; one without a known sprite has none.
#[test]
fn a_probe_is_laid_out_as_a_ribbon() {
    let mut sprites = ShotSprites::default();
    sprites.map.insert("flarespr".into(), ShotSprite::resolve(&table(), "flarespr", None).unwrap());
    let probe = |sprite: &str| super::super::probes::Streak { sprite: sprite.into(), head: Vec3::X * 10.0, tail: Vec3::ZERO, width: 4.0 };
    let mut geo = BTreeMap::new();
    lay_out_probes(&mut geo, &[probe("flarespr"), probe("unknown")], &sprites, Vec3::Z * 100.0);
    assert_eq!(geo.len(), 1);
    let corners = &geo.values().next().unwrap().pos;
    assert_eq!(corners.len(), 4);
    assert!(corners.iter().all(|c| (c[1].abs() - 2.0).abs() < 1e-3 && (c[0] == 0.0 || c[0] == 10.0)), "{corners:?}");
}

#[test]
fn the_shader_preserves_stock_colour_and_alpha_in_ldr() {
    let src = include_str!("stock_shots.wesl");
    super::super::validate_wgsl(&src.replace(
        "import bevy_pbr::render::mesh_view_bindings::view;",
        "struct TestView { world_position: vec4<f32> }; @group(0) @binding(0) var<uniform> view: TestView;",
    ));
    assert!(src.contains("let emission = texel.rgb * in.color.rgb * k.tint.rgb;"));
    assert!(src.contains("vec4<f32>(emission, 0.0)"));
    // Only the blend code (flags.w) makes a drawing other than additive: alpha 0 out, the frame's alpha untouched.
    assert!(src.contains("vec4<f32>(emission * texel.a, texel.a)"));
}

/// The Fleet Operations hooks draw their torpedo's sprite with the sprite's own material, whatever its blend (read
/// from the hooks, static): a hook torpedo of a blending sprite goes to a batch of that blend, while every other
/// drawing of the same sprite (a muzzle flare, any other shot) still adds. Invented names.
#[test]
fn a_hook_torpedo_sprite_is_drawn_with_its_own_blend_and_nothing_else_is() {
    let t = table();
    let db = ContentBuilder::default().profile(sta_content::Profile::Fo4).weapon(uni_torpedo("w", None, Some("alphaspr"))).weapon(uni_torpedo("w2", None, Some("torpspr"))).build().unwrap();
    let sprites = ShotSprites::build(&t, &db);
    assert_eq!(sprites.get("alphaspr").map(|s| s.blend), Some(SpriteBlend::Alpha));
    assert_eq!(sprites.get("torpspr").map(|s| s.blend), Some(SpriteBlend::Add));
    let shot = |sprite: &str, own_blend: bool| StockShot { own_blend, ..authored_shot(ShotPath::Sprite, Geom::Billboard { c: Vec3::ZERO }, 2.0, sprite) };
    let shots = [shot("alphaspr", true), shot("alphaspr", false), shot("torpspr", true)];
    let geo = lay_out(shots.iter(), std::iter::empty(), std::iter::empty(), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y);
    let blended = blend_key("alphaspr", SpriteBlend::Alpha);
    assert_eq!(geo[&blended].idx.len(), 6, "the hook torpedo's quad, in a batch of its blend");
    assert_eq!(geo["alphaspr"].idx.len(), 6, "the same sprite elsewhere adds");
    assert_eq!(geo["torpspr"].idx.len(), 6, "an additive sprite stays in its sprite's batch");
    assert_eq!(geo.len(), 3);
    assert_eq!(split_blend_key(&blended), ("alphaspr", SpriteBlend::Alpha));
    assert_eq!(split_blend_key(&blend_key("x", SpriteBlend::Cut)), ("x", SpriteBlend::Cut));
    assert_eq!(split_blend_key(&blend_key("x", SpriteBlend::Half)), ("x", SpriteBlend::Half));
    assert_eq!(split_blend_key(&blend_key("x", SpriteBlend::Solid)), ("x", SpriteBlend::Solid));
    assert_eq!(split_blend_key("x"), ("x", SpriteBlend::Add));
    assert_eq!([SpriteBlend::Add, SpriteBlend::Alpha, SpriteBlend::Cut, SpriteBlend::Half, SpriteBlend::Solid].map(blend_code), [0.0, 1.0, 2.0, 1.0, 1.0]);
}

// ---------------------------------------------------------------------------------------------
// In a world
// ---------------------------------------------------------------------------------------------

fn content(rules: ShotCfg) -> ContentDb {
    content_with(rules, false, false)
}

/// [`content`] as Roots', whose artillery rounds the sim follows, with a ground explosion for the artillery.
fn artillery_content() -> ContentDb {
    let base = content(ShotCfg::default());
    let mut builder = ContentBuilder::default().profile(sta_content::Profile::Fo4).features(sta_content::Features::default());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for mut w in base.weapons().cloned() {
        if w.odf == "w_art" {
            w.shot_speed = Fixed::from_int(300);
            w.ground_ordnance = Some(sta_content::def::GroundOrdnance { explosion: "blast".into(), radius: Fixed::from_int(80), life: 30, blast: None });
        }
        builder = builder.weapon(w);
    }
    let mut rules = sta_content::Rules::default();
    rules.shots = ShotCfg::default();
    builder.build().unwrap().with_rules(rules)
}

/// [`content`], with `beam_damage_at_end` on and the phaser a beam with a life of thirty ticks when `at_end`.
fn content_with(rules: ShotCfg, at_end: bool, flight: bool) -> ContentDb {
    with_pulse(rules, at_end, flight, pulse())
}

fn with_pulse(rules: ShotCfg, at_end: bool, flight: bool, pulse: WeaponDef) -> ContentDb {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![
        Hardpoint { weapon: DefRef::new("w_phaser"), node: "hp_phaser".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_pulse"), node: "hp_pulse".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_torp"), node: "hp_torp".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_tractor"), node: "hp_tractor".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_art"), node: "hp_art".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_holo"), node: "hp_holo".into(), arc: None },
    ];
    let mut target = UnitDef::new("t_target", "cruiser");
    // Every hit rolls engines, whose aim list names the node(s) a beam ends at.
    target.stats.system_target_hardpoints[0] = vec!["hull_a".into(), "hull_b".into()];
    target.casualty.system_hit_percent[0] = Fixed::from_int(100);
    target.system_hit_points[0] = Fixed::from_int(100);
    let mut r = sta_content::Rules::default();
    r.shots = rules;
    let mut features = sta_content::Features::default();
    features.beam_damage_at_end = at_end;
    features.ordnance_flight = flight;
    let phaser = move || {
        let mut w = phaser();
        if at_end {
            w.duration = 30;
        }
        w
    };
    ContentBuilder::default()
        .features(features)
        .weapon(phaser())
        .weapon({
            let mut w = phaser();
            w.odf = "w_phaser_ign".into();
            w.base.ignore_shield = Some(true);
            w
        })
        .weapon({
            let mut w = phaser();
            w.odf = "w_phaser_plain".into();
            w.look.flare = None;
            w
        })
        .weapon({
            let mut w = phaser();
            w.odf = "w_phaser_heal".into();
            w.base.beneficial = Some(true);
            w
        })
        .weapon(pulse)
        .weapon({
            // under `ordnance_flight` a torpedo needs a life of its own (`lifeSpan`, seconds)
            let mut w = torpedo();
            w.base.life_span = flight.then(|| Fixed::from_int(4));
            w
        })
        .weapon(tractor())
        .weapon(weapon("w_art", "artillery", WeaponKind::Projectile, look("torpspr")))
        .weapon(hologen())
        .unit(ship)
        .unit(target)
        .unit(UnitDef::new("t_planet", "planet"))
        .build()
        .unwrap()
        .with_rules(r)
}

type FlightPath = fn(i64) -> (f64, f64);

/// A scripted source whose units 2 and 3 show shields.
struct Shielded {
    inner: ScriptedSource,
    shields: bool,
    /// The shields show only before this tick (they drop then), when set.
    shields_until: Option<u64>,
    /// The views of these ticks (from, until) carry unit 1's beam at unit 2 as one the sim holds (#1068).
    held: Option<(u64, u64, sta_sim::ContentKey)>,
    attachment: Option<sta_sim::view::BeamAttachment>,
    /// From this tick on unit 1 (the shooter) carries the dying flag.
    dying_from: Option<u64>,
    /// The views of the ticks (from, until) carry a flown torpedo of unit 1 at unit 2 (shot 1) at the place the path
    /// gives for the ticks since `from` (x, z), heading along the next place.
    flown: Vec<(u64, u64, u32, sta_sim::ContentKey, FlightPath)>,
    /// The flown shots fly at a place: their rows have no target.
    at_place: bool,
    /// The views of these ticks (from, until) show unit 1's special in slot 0 running.
    special: Option<(u64, u64)>,
}

impl Shielded {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        if !self.shields && self.held.is_none() && self.dying_from.is_none() && self.flown.is_empty() && self.special.is_none() {
            return view;
        }
        let mut v = (*view).clone();
        if self.shields && self.shields_until.is_none_or(|t| v.tick < t) {
            for u in v.units.iter_mut().filter(|u| u.id.0 >= 2) {
                u.shields = [[Fixed::from_int(50), Fixed::from_int(50)]; 4];
            }
        }
        if let Some((from, until, weapon)) = self.held
            && (from..until).contains(&v.tick)
        {
            v.beam_rows = vec![sta_sim::view::BeamRow {
                shooter: EntityId(1), weapon, target: EntityId(2), ends: until, attachment: self.attachment,
            }];
        }
        let mut rows = Vec::new();
        for (from, until, id, weapon, path) in &self.flown {
            if !(*from..*until).contains(&v.tick) {
                continue;
            }
            let k = (v.tick - from) as i64;
            let ((x, z), (nx, nz)) = (path(k), path(k + 1));
            let heading = Vec3::new((nx - x) as f32, 0.0, (nz - z) as f32).normalize_or(Vec3::Z);
            let f = |v: f64| Fixed::from_f64(v);
            rows.push(sta_sim::view::ShotRow {
                id: *id,
                shooter: EntityId(1),
                weapon: *weapon,
                target: if self.at_place { EntityId::NONE } else { EntityId(2) },
                pos: sta_sim::Vec3 { x: f(x), y: Fixed::ZERO, z: f(z) },
                heading: (Fixed::from_f64(heading.x as f64), Fixed::from_f64(heading.z as f64)),
                heading_y: Fixed::ZERO,
            });
        }
        rows.sort_by_key(|r| r.id);
        v.shot_rows = rows;
        if let Some((from, until)) = self.special
            && (from..until).contains(&v.tick)
        {
            v.a1_specials.active = vec![(EntityId(1), 0)];
        }
        if let Some(from) = self.dying_from
            && v.tick >= from
        {
            for u in v.units.iter_mut().filter(|u| u.id.0 == 1) {
                u.flags = u.flags.with(sta_sim::view::UnitFlags::DYING, true);
            }
        }
        Arc::new(v)
    }
}

impl WorldSource for Shielded {
    sta_sim::stateless_source!();
    fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
        let mut o = self.inner.step(c);
        o.view = self.patch(o.view);
        o
    }
    fn view(&self) -> Arc<WorldView> {
        self.patch(self.inner.view())
    }
}

struct Setup {
    db: ContentDb,
    shields: bool,
    /// The shields drop at this tick, when set.
    shields_until: Option<u64>,
    /// Unit 2's def and a rail point (the target); `until` ends it.
    target_def: &'static str,
    target_z: i32,
    /// Where unit 2 is at tick 300 (it starts at x = 0): it moves along x.
    target_x: i32,
    target_until: Option<u64>,
    shooter_until: Option<u64>,
    events: Vec<(u64, &'static str, u8, u64)>,
    /// The ticks (from, until) whose views carry the phaser's beam as held by the sim.
    held: Option<(u64, u64)>,
    attachment: Option<sta_sim::view::BeamAttachment>,
    /// The shooter starts to die at this tick.
    shooter_dying: Option<u64>,
    /// A flown torpedo (ticks from, until, its path), under `ordnance_flight`.
    flown: Vec<(u64, u64, u32, FlightPath)>,
    /// Hits scripted at a tick: (at, weapon, hull).
    hits: Vec<(u64, &'static str)>,
    /// Unit 2's height.
    target_y: i32,
    /// The ticks (from, until) unit 1's special in slot 0 runs.
    special: Option<(u64, u64)>,
    /// The flown shots are artillery rounds.
    at_place: bool,
}

impl Setup {
    fn new(rules: ShotCfg) -> Setup {
        Setup { db: content(rules), shields: false, shields_until: None, target_def: "t_target", target_z: 600, target_x: 0, target_until: None, shooter_until: None, events: Vec::new(), held: None, attachment: None, shooter_dying: None, flown: Vec::new(), hits: Vec::new(), target_y: 0, special: None, at_place: false }
    }
    /// The content has `ordnance_flight` on (and the torpedo a life), and the views carry a flown torpedo on `path`
    /// from tick `from` until `until`.
    fn flight(mut self, rules: ShotCfg, from: u64, until: u64, path: FlightPath) -> Setup {
        self.db = content_with(rules, false, true);
        self.flown.push((from, until, 1, path));
        self
    }
    /// Another flown torpedo (shot number `id`).
    fn also_flown(mut self, from: u64, until: u64, id: u32, path: FlightPath) -> Setup {
        self.flown.push((from, until, id, path));
        self
    }
    /// The target is hit by `weapon` at tick `at`.
    fn hit(mut self, at: u64, weapon: &'static str) -> Self {
        self.hits.push((at, weapon));
        self
    }
    /// The phaser lands at the end of its life (`beam_damage_at_end`).
    fn at_end(mut self, rules: ShotCfg) -> Setup {
        self.db = content_with(rules, true, false);
        self
    }
    /// The views of ticks `from` up to `until` carry the beam as one the sim holds.
    fn held(mut self, from: u64, until: u64) -> Setup {
        self.held = Some((from, until));
        self
    }
    /// A beam fired at tick `at` at a place (the point the target unit stands at), not at a unit.
    fn fire_at_point(mut self, at: u64, weapon: &'static str, hardpoint: u8) -> Self {
        self.events.push((at, weapon, hardpoint, 0));
        self
    }
    /// A shot fired at tick `at`: weapon name, hardpoint, target unit.
    fn fire(mut self, at: u64, weapon: &'static str, hardpoint: u8) -> Self {
        self.events.push((at, weapon, hardpoint, 2));
        self
    }
    /// The same definitions under the rules of game `profile`.
    fn of_game(mut self, profile: sta_content::Profile) -> Setup {
        let mut builder = ContentBuilder::default().profile(profile).features(sta_content::Features::default());
        for unit in self.db.units() {
            builder = builder.unit(unit.clone());
        }
        for weapon in self.db.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        self.db = builder.build().unwrap().with_rules(sta_content::Rules::default());
        self
    }
    fn app(&self, profile: Option<RenderProfile>) -> App {
        let until = |u: Option<u64>| u.map_or(String::new(), |t| format!(", until: {t}"));
        let mut ev = String::new();
        for (at, w, hp, target) in &self.events {
            let k = self.db.key(w).unwrap().0;
            ev += &format!("{{ at: {at}, event: {{ Fired: {{ shooter: 1, weapon: {k}, hardpoint: {hp}, target: {} }} }} }},", if *target == 0 { "{ Point: { x: 0, y: 0, z: 600 } }".to_owned() } else { format!("{{ Entity: {target} }}") });
        }
        for (at, w) in &self.hits {
            let k = self.db.key(w).unwrap().0;
            ev += &format!("{{ at: {at}, event: {{ Hit: {{ target: 2, by: 1, weapon: {k}, facing: 0, shield: 0, hull: 10, at: {{ x: 0, y: 0, z: 600 }} }} }} }},");
        }
        let text = format!(
            "{{ units: [
                {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}, {{ at: 300, pos: {{ x: 60, y: 0, z: 0 }} }}]{} }},
                {{ id: 2, def: \"{}\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: {}, z: {} }} }}, {{ at: 300, pos: {{ x: {}, y: {}, z: {} }} }}]{} }},
            ], events: [{ev}] }}",
            until(self.shooter_until),
            self.target_def,
            self.target_y,
            self.target_z,
            self.target_x,
            self.target_y,
            self.target_z,
            until(self.target_until)
        );
        let inner = ScriptedSource::from_json5(&text, &self.db).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
            .add_plugins(SimLinkPlugin)
            .insert_resource(ContentRes(Arc::new(self.db.clone())))
            .insert_resource(SpriteTables(Arc::new(table())))
            .insert_resource(SimLink::new(Box::new(Shielded { inner, shields: self.shields, shields_until: self.shields_until, held: self.held.map(|(a, b)| (a, b, self.db.key("w_phaser").unwrap())), attachment: self.attachment, dying_from: self.shooter_dying, flown: self.flown.iter().map(|(a, b, id, p)| (*a, *b, *id, self.db.key(if self.at_place { "w_art" } else { "w_torp" }).unwrap(), *p)).collect(), at_place: self.at_place, special: self.special }), Box::new(LocalRouter::new()), PlayerId(0)));
        if let Some(p) = profile {
            app.insert_resource(p);
        }
        app.add_plugins(super::super::weapons::WeaponFxPlugin);
        configure_sets(&mut app);
        app
    }
}

fn shots(app: &mut App) -> Vec<StockShot> {
    let mut v: Vec<StockShot> = app.world_mut().query::<&StockShot>().iter(app.world()).cloned().collect();
    v.sort_by_key(|s| (s.fired, s.weapon.0));
    v
}

fn age(app: &App, s: &StockShot) -> f32 {
    (app.world().resource::<AnimClock>().now() * TICK_HZ as f64 - s.fired as f64) as f32
}

type FxRow = (u32, u32, super::super::weapons::FxKind, Tick, [u32; 3], [u32; 3], u32);

fn fx_rows(app: &mut App) -> Vec<FxRow> {
    let mut q = app.world_mut().query::<(&super::super::weapons::WeaponFx, &Transform, &super::super::weapons::FxAlpha)>();
    let b = |v: Vec3| v.to_array().map(f32::to_bits);
    let mut rows: Vec<_> = q.iter(app.world()).map(|(f, t, a)| (f.shooter.0, f.weapon.0, f.kind, f.fired, b(t.translation), b(t.scale), a.0.to_bits())).collect();
    rows.sort_by_key(|r| (r.0, r.1, r.2, r.3));
    rows
}

fn mixed_setup(rules: ShotCfg) -> Setup {
    let mut s = Setup::new(rules);
    s.events = vec![(5, "w_phaser", 0), (5, "w_pulse", 1), (5, "w_torp", 2), (5, "w_tractor", 3), (40, "w_phaser", 0), (40, "w_tractor", 3)]
        .into_iter()
        .map(|(a, w, h)| (a, w, h, 2))
        .collect();
    s
}

/// The stock path stays off under the Remaster look: with the profile resources set to Refit the effects
/// of a mixed scene are bit for bit those of the same code without them (today's path). What `main`
/// itself produces for the recipe colours is pinned in `weapons.rs`
/// (`the_recipe_colour_is_the_weapons_own_light_colour_as_on_main`).
#[test]
fn the_remaster_look_spawns_what_it_always_did() {
    let setup = mixed_setup(ShotCfg::default());
    let frames = 120;
    let mut today = setup.app(None);
    let mut refit = setup.app(Some(RenderProfile::Refit));
    let mut seen = 0;
    for _ in 0..frames {
        today.update();
        refit.update();
        let (a, b) = (fx_rows(&mut today), fx_rows(&mut refit));
        assert_eq!(a, b, "the Remaster look differs from today's");
        assert!(shots(&mut refit).is_empty(), "a stock shot under the Remaster look");
        seen = seen.max(a.len());
    }
    assert!(seen > 6, "the scene fired nothing ({seen})");
    // Today's muzzle flashes: one per shot of every class.
    let flashes = |app: &mut App| fx_rows(app).iter().filter(|r| r.2 == super::super::weapons::FxKind::Flash).count();
    let mut again = setup.app(Some(RenderProfile::Refit));
    let mut most = 0;
    for _ in 0..frames {
        again.update();
        most = most.max(flashes(&mut again));
    }
    assert!(most >= 4, "{most}");
}

#[test]
fn under_stock_a_class_with_a_drawing_is_a_stock_shot_and_nothing_else_gets_a_muzzle_flash() {
    let setup = mixed_setup(ShotCfg::default());
    let mut app = setup.app(Some(RenderProfile::Stock));
    let (mut max_stock, mut spawned, mut kinds) = (0, std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for _ in 0..120 {
        app.update();
        max_stock = max_stock.max(shots(&mut app).len());
        spawned.extend(shots(&mut app).iter().map(|s| (s.weapon.0, s.fired)));
        for r in fx_rows(&mut app) {
            kinds.insert((r.1, r.2));
        }
    }
    assert_eq!(spawned.len(), 4, "the phaser, the pulse and the torpedo fired together, the phaser again later");
    assert_eq!(max_stock, 3, "the first phaser has ended when the second is fired");
    let db = &setup.db;
    let tractor = db.key("w_tractor").unwrap().0;
    let todays: Vec<_> = kinds.iter().filter(|(w, _)| *w == tractor).map(|(_, k)| *k).collect();
    assert!(todays.contains(&super::super::weapons::FxKind::Beam), "a class without a stock drawing keeps today's: {todays:?}");
    assert!(!kinds.iter().any(|(_, k)| *k == super::super::weapons::FxKind::Flash), "no muzzle flash: the tractor has no flare in the original, the stock shots wait for the flare package");
    for w in ["w_phaser", "w_pulse", "w_torp"] {
        assert!(!kinds.iter().any(|(k, _)| *k == db.key(w).unwrap().0), "{w} was also drawn the Refit way");
    }
}

#[test]
fn the_beam_follows_the_timeline_from_the_hardpoint_node_which_tracks_the_ship() {
    let setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    let mut app = setup.app(Some(RenderProfile::Stock));
    // The shooter's model: a node 20 units ahead of the unit's origin (render space, -z ahead).
    let root = app.world_mut().spawn(GlobalTransform::default()).id();
    app.world_mut().spawn((Name::new("HP_Phaser"), GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -20.0)), ChildOf(root)));
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), root);
    let mut samples = Vec::new();
    for _ in 0..50 {
        app.update();
        for s in shots(&mut app) {
            samples.push((age(&app, &s), s.geom, s.life));
        }
    }
    assert!(samples.len() >= 25, "{} frames of the beam", samples.len());
    let life = samples[0].2;
    assert_eq!(life, 30.0, "lifeSpan 1 s: the data's life span from the fire event");
    let mut grew = false;
    let mut full = false;
    let mut retracted = false;
    for (a, g, _) in &samples {
        let Geom::Segment { a: p, b: q } = *g else { panic!("{g:?}") };
        // Start = the node, carried along the ship's own rail: the ship moves along +x, 60 units in 10 s.
        // (The rail time is the sim's; here only that the start sits 20 ahead and has moved with the ship.)
        assert!((p.z - -20.0).abs() < 1e-3 || *a > 24.0 || *a < 0.0, "start {p} at age {a}");
        let f = (life - a) / life;
        if f > 0.8 {
            grew = true;
            assert!(q.z < -20.0 || *a < 0.2, "growing, end {q}");
        } else if f > 0.2 {
            full = true;
            // The full length: from the node to the target's centre (600 ahead).
            assert!((q.z - -600.0).abs() < 1e-2, "full end {q} at age {a}");
            assert!((p.z - -20.0).abs() < 1e-3, "full start {p}");
        } else {
            retracted = true;
            assert!((q.z - -600.0).abs() < 1e-2, "retracting end {q}");
        }
    }
    assert!(grew && full && retracted);
    // After the life span nothing is left.
    assert!(shots(&mut app).is_empty());
    // And the start moves with the ship: the first sample's start is the ship's place then plus the node's offset.
    let first_x = samples.iter().find_map(|s| if let Geom::Segment { a, .. } = s.1 { Some(a.x) } else { None }).unwrap();
    let last_x = samples.iter().rev().find_map(|s| if let Geom::Segment { a, .. } = s.1 { Some(a.x) } else { None }).unwrap();
    assert!(last_x > first_x, "the start stood still while the ship moved ({first_x} to {last_x})");
}

#[test]
fn a_beam_stands_while_the_game_is_paused() {
    let setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    let mut app = setup.app(Some(RenderProfile::Stock));
    for _ in 0..10 {
        app.update();
    }
    app.world_mut().resource_mut::<AnimClock>().set_paused(true);
    app.update();
    let held = shots(&mut app);
    assert_eq!(held.len(), 1);
    for _ in 0..90 {
        app.update();
        let now = shots(&mut app);
        assert_eq!(now.len(), 1, "the beam ended while paused");
        assert_eq!(now[0].geom, held[0].geom, "the beam moved while paused");
    }
    app.world_mut().resource_mut::<AnimClock>().set_paused(false);
    for _ in 0..60 {
        app.update();
    }
    assert!(shots(&mut app).is_empty(), "it runs out once the game runs again");
}

#[test]
fn the_shield_ellipsoid_ends_the_beam_while_shields_are_up_else_the_hardpoint() {
    let end_after = |shields: bool, target: &'static str| {
        let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
        setup.shields = shields;
        setup.target_def = target;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut end = None;
        for _ in 0..25 {
            app.update();
            for s in shots(&mut app) {
                let f = (s.life - age(&app, &s)) / s.life;
                if let Geom::Segment { b, .. } = s.geom
                    && (0.3..0.7).contains(&f)
                {
                    end = Some(b);
                }
            }
        }
        end.expect("a full beam was seen")
    };
    // The target is 600 ahead of the shooter, at (0, 0, -600) in render space; its shield is the default-sized ellipsoid.
    let up = end_after(true, "t_target");
    let r = super::super::impacts::DEFAULT_RADIUS;
    let gap = (up - Vec3::new(0.0, 0.0, -600.0)).length();
    assert!(gap > 0.8 * r - 1.0 && gap < 1.5 * r + 1.0, "ended {gap} from the centre with shields up");
    // Down: the centre (this model has no hardpoint node to find).
    let down = end_after(false, "t_target");
    assert!((down - Vec3::new(0.0, 0.0, -600.0)).length() < 1e-2, "{down}");
    // A planet: its bounding sphere, with or without shields.
    let planet = end_after(false, "t_planet");
    let gap = (planet - Vec3::new(0.0, 0.0, -600.0)).length();
    assert!((gap - r).abs() < 1.0, "a planet's sphere ({gap})");
}

#[test]
fn a_lost_target_keeps_the_beam_to_its_range_for_the_miss_lifetime_then_ends_it() {
    let miss = ShotCfg { beam_miss_lifetime: Some(Fixed::from_f64(0.5)), normal_weapon_team_color: None, ..ShotCfg::default() };
    let run = |cfg: ShotCfg, until: Option<u64>| {
        let mut setup = Setup::new(cfg).fire(4, "w_phaser", 0);
        setup.target_until = until;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut rows = Vec::new();
        for _ in 0..60 {
            app.update();
            for s in shots(&mut app) {
                rows.push((age(&app, &s), s.geom));
            }
        }
        rows
    };
    // The target goes at tick 10: with 0.5 s (15 ticks) from the shot the beam stays until age 15, to its range (1000).
    let kept = run(miss, Some(10));
    let last_age = kept.iter().map(|r| r.0).fold(0.0, f32::max);
    assert!((14.0..16.0).contains(&last_age), "last drawn at age {last_age}");
    let Geom::Segment { b, .. } = kept.last().unwrap().1 else { panic!() };
    assert!((b.length() - 1000.0).abs() < 25.0, "the end {b} is at the weapon's range from the muzzle");
    // No miss lifetime in the header: lost means ended at once.
    let cut = run(ShotCfg::default(), Some(10));
    assert!(cut.iter().map(|r| r.0).fold(0.0, f32::max) < 8.0, "no timer, the beam ran on");
    // Lost after the timer has run: ended at once (the target goes at tick 30, the timer ran out at 5 + 15).
    let late = run(miss, Some(30));
    let late_last = late.iter().map(|r| r.0).fold(0.0, f32::max);
    assert!(late_last > 18.0 && late_last < 27.0, "lost after the timer, last drawn at {late_last}");
}

#[test]
fn a_target_the_shot_killed_on_the_fire_tick_is_held_for_the_beams_life() {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    setup.target_until = Some(4);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut longest = 0.0f32;
    for _ in 0..50 {
        app.update();
        for s in shots(&mut app) {
            longest = longest.max(age(&app, &s));
        }
    }
    assert!(longest > 25.0, "the beam ended at age {longest}");
}

#[test]
fn a_beam_ends_when_its_owner_is_gone_and_when_the_target_is_beyond_twice_the_range() {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    setup.shooter_until = Some(10);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut ended = None;
    for i in 0..40 {
        app.update();
        if ended.is_none() && i > 6 && shots(&mut app).is_empty() {
            ended = Some(i);
        }
    }
    assert!(ended.is_some_and(|i| i <= 12), "ended at frame {ended:?}, the owner went at tick 10");
    // Authored range 1000: the cut is at twice the range, so a target at 1900 is in and one at 2100 is out.
    let beams = |z: i32| {
        let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
        setup.target_z = z;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut n = 0;
        for _ in 0..12 {
            app.update();
            n = n.max(shots(&mut app).len());
        }
        n
    };
    assert_eq!(beams(1900), 1);
    assert_eq!(beams(2100), 0);
}

/// The frame (one per tick) a lone phaser beam fired at tick 4 is last drawn on, over `frames` frames.
fn last_drawn(setup: &Setup, frames: usize) -> Option<usize> {
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut last = None;
    for i in 0..frames {
        app.update();
        if !shots(&mut app).is_empty() {
            last = Some(i);
        }
    }
    last
}

#[test]
fn under_beam_damage_at_end_the_beam_is_drawn_while_the_sim_holds_it_and_not_after_it_loses_it() {
    // The sim holds the beam through its thirty ticks: drawn to the end of its life, as ever.
    let held = Setup::new(ShotCfg::default()).at_end(ShotCfg::default()).fire(4, "w_phaser", 0).held(4, 34);
    let full = last_drawn(&held, 60).expect("drawn");
    assert!((32..=36).contains(&full), "a held beam is drawn for its whole life: last frame {full}");
    // The sim loses it at tick 12 (its target out of range, say): the drawing ends within a few ticks, and never comes back.
    let lost = Setup::new(ShotCfg::default()).at_end(ShotCfg::default()).fire(4, "w_phaser", 0).held(4, 12);
    let cut = last_drawn(&lost, 60).expect("drawn");
    assert!(cut <= 16, "a beam the sim lost is still drawn at frame {cut}");
    assert!(cut >= 8, "and it was drawn while the sim held it (frame {cut})");
    // Every other profile reads the beam as before: the same view rows (or none) change nothing.
    let off = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0).held(4, 12);
    assert_eq!(last_drawn(&off, 60), last_drawn(&Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0), 60), "the switch off: the rows are not read");
    assert!(last_drawn(&off, 60).is_some_and(|f| f >= 28), "a beam without the switch lives its life");
}

#[test]
fn the_phaser_draws_the_simulated_attachments() {
    let mut setup = Setup::new(ShotCfg::default()).at_end(ShotCfg::default()).fire(4, "w_phaser", 0).held(4, 34);
    setup.attachment = Some(sta_sim::view::BeamAttachment {
        mount: 0,
        muzzle: sta_core::Vec3::from_f32([0.0, 16.0, 20.0]),
        target: sta_core::Vec3::from_f32([18.0, 12.0, -30.0]),
    });
    let mut app = setup.app(Some(RenderProfile::Stock));
    for _ in 0..20 {
        app.update();
    }
    let beam = shots(&mut app).remove(0);
    let Geom::Segment { a, b } = beam.geom else { panic!("expected full beam at age {}", age(&app, &beam)); };
    let clock = app.world().resource::<AnimClock>();
    let link = app.world().resource::<SimLink>();
    let shooter = point(link, EntityId(1), clock.alpha()).unwrap();
    // The source flies along +X and the stationary target faces +Z.
    assert!((a - shooter).distance(Vec3::new(20.0, 16.0, 0.0)) < 0.001, "muzzle {a}");
    assert!(b.distance(Vec3::new(18.0, 12.0, -570.0)) < 0.001, "target {b}");
}

#[test]
fn under_beam_damage_at_end_a_beam_the_sim_lost_is_drawn_on_to_its_range_while_the_miss_timer_runs_then_ends() {
    let miss = ShotCfg { beam_miss_lifetime: Some(Fixed::from_f64(0.5)), normal_weapon_team_color: None, ..ShotCfg::default() };
    // The last frame drawn and its end, for a beam the sim loses at tick 12.
    let run = |cfg: ShotCfg| {
        let setup = Setup::new(cfg).at_end(cfg).fire(4, "w_phaser", 0).held(4, 12);
        let mut app = setup.app(Some(RenderProfile::Stock));
        let (mut last, mut end) = (None, None);
        for i in 0..60 {
            app.update();
            if let Some(s) = shots(&mut app).first() {
                last = Some(i);
                end = Some(s.geom);
            }
        }
        (last.expect("drawn"), end)
    };
    // With a timer of fifteen ticks from the shot the beam runs on to the weapon's range, then ends: INTERIM, along the last aim line.
    let (last, end) = run(miss);
    assert!((17..=22).contains(&last), "drawn on to the end of the timer: last frame {last}");
    let Some(Geom::Segment { b, .. }) = end else { panic!("{end:?}") };
    assert!((b.length() - 1000.0).abs() < 25.0, "the end {b} is at the weapon's range from the muzzle");
    // No timer: it ends within a few ticks of the sim's loss, as before.
    assert!(run(ShotCfg::default()).0 <= 16);
    // The switch off: the rows are not read and the beam lives its life (the other profiles are unchanged).
    let off = Setup::new(miss).fire(4, "w_phaser", 0).held(4, 12);
    assert!(last_drawn(&off, 60).is_some_and(|f| f >= 28));
}

#[test]
fn under_beam_damage_at_end_a_dying_shooter_or_a_target_beyond_twice_the_range_ends_the_beam_at_once_and_a_lost_target_does_not() {
    let miss = ShotCfg { beam_miss_lifetime: Some(Fixed::from_f64(0.5)), normal_weapon_team_color: None, ..ShotCfg::default() };
    let base = || Setup::new(miss).at_end(miss).fire(4, "w_phaser", 0).held(4, 12);
    // The target is lost (phased, say) with the timer running: drawn on past the loss.
    assert!(last_drawn(&base(), 60).is_some_and(|f| f >= 17));
    // The shooter starts to die when the sim loses the beam: it ends within a few ticks, timer or not.
    let mut dying = base();
    dying.shooter_dying = Some(12);
    assert!(last_drawn(&dying, 60).is_some_and(|f| f <= 16), "a dying shooter's beam ran on");
    // The target is beyond twice the range (the authored range is 1000): it ends at once as without the switch.
    let mut far = base();
    far.target_z = 2100;
    assert!(last_drawn(&far, 60).is_some_and(|f| f <= 16), "a beam to a target beyond the break distance ran on");
}

#[test]
fn a_beam_the_sim_lost_stays_lost_to_the_end_of_its_life_with_a_timer_longer_than_the_life() {
    // A timer of two seconds outlasts the beam's life: the beam, lost at tick 12 with its target still in the view, is
    // drawn on to its range to the end and does not snap back to the target when the judging window ends.
    let long = ShotCfg { beam_miss_lifetime: Some(Fixed::from_f64(2.0)), normal_weapon_team_color: None, ..ShotCfg::default() };
    let setup = Setup::new(long).at_end(long).fire(4, "w_phaser", 0).held(4, 12);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut late = Vec::new();
    for i in 0..60 {
        app.update();
        if let Some(s) = shots(&mut app).first()
            && i >= 14
            && let Geom::Segment { b, .. } = s.geom
        {
            late.push(b.length());
        }
    }
    assert!(late.len() >= 10, "drawn on to the end of the life: {} frames", late.len());
    assert!(late.iter().all(|l| (l - 1000.0).abs() < 25.0), "{late:?}");
}

#[test]
fn the_drawing_breaks_a_beam_at_the_distance_the_sim_does() {
    // One source: the sim's factor, public, squared. An authored range of 1000: the sim holds a target at its limit and loses one beyond.
    let limit = (sta_sim::combat::weapons::BEAM_BREAK_RANGE_FACTOR * 1000) as f32;
    assert_eq!(break_distance_squared(1000.0), limit * limit);
    assert!(1900.0f32.powi(2) <= break_distance_squared(1000.0) && 2100.0f32.powi(2) > break_distance_squared(1000.0));
}

#[test]
fn a_torpedo_in_flight_keeps_one_line_to_its_node_when_the_targets_shields_drop() {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_torp", 2);
    setup.shields = true;
    setup.shields_until = Some(30);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let node = Vec3::new(5.0, 0.0, 0.0);
    let mut points = Vec::new();
    for i in 0..58 {
        app.update();
        if i == 0 {
            model(&mut app, 2, &[("hull_a", node), ("hull_b", node)]);
        }
        for s in shots(&mut app) {
            if let Geom::Billboard { c } = s.geom {
                points.push((i, c, s.muzzle));
            }
        }
    }
    assert!(points.iter().any(|p| p.0 < 28) && points.iter().any(|p| p.0 > 34), "drawn before and after the shields dropped");
    // One straight line from the muzzle: every drawn place is the same share of the way along it, to a fixed end.
    let (_, last, muzzle) = *points.last().unwrap();
    let dir = (last - muzzle).normalize();
    let worst = points.iter().map(|(_, c, m)| (*c - *m).cross(dir).length()).fold(0.0, f32::max);
    assert!(worst < 0.05, "a sideways step of {worst} across the flight");
    // The line goes to the node (five units off the target's centre), not the centre.
    let centre_dir = (Vec3::new(0.0, 0.0, -600.0) - muzzle).normalize();
    assert!(dir.distance(centre_dir) > 1e-3, "the flight aims at the centre");
}

#[test]
fn under_beam_damage_at_end_the_sims_break_distance_decides_not_the_drawings_own_reading() {
    // The drawing's own cut ends a beam whose target is beyond twice the range (the authored range is 1000), measured from
    // the muzzle: with the switch off a target at 2100 gets no beam. With the switch on the sim decides: it holds the beam
    // (its distance is the sim's own, centre to centre), so the beam is drawn.
    let mut setup = Setup::new(ShotCfg::default()).at_end(ShotCfg::default()).fire(4, "w_phaser", 0).held(4, 34);
    setup.target_z = 2100;
    assert!(last_drawn(&setup, 60).is_some_and(|f| f >= 30), "the sim holds it: drawn");
    let mut off = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    off.target_z = 2100;
    assert_eq!(last_drawn(&off, 60), None, "the switch off: the drawing's own cut, as before");
}

#[test]
fn a_shot_in_flight_flies_on_when_its_shooter_is_gone_and_a_beam_does_not() {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2).fire(4, "w_phaser", 0);
    setup.shooter_until = Some(10);
    let mut app = setup.app(Some(RenderProfile::Stock));
    for i in 0..40 {
        app.update();
        let paths: Vec<ShotPath> = shots(&mut app).iter().map(|s| s.path).collect();
        if i > 14 {
            // The owner went at tick 10: the beam is gone, the streak and the sprite still fly (flight is 60 ticks).
            assert!(!paths.contains(&ShotPath::Ribbon), "frame {i}: {paths:?}");
            assert!(paths.contains(&ShotPath::Streak) && paths.contains(&ShotPath::Sprite), "frame {i}: {paths:?}");
            assert!(shots(&mut app).iter().all(|s| s.geom != Geom::None));
        }
    }
}

#[test]
fn a_shot_with_a_light_colour_carries_its_point_light_at_its_head_while_drawn() {
    // Invented values: the pulse sets a light, the torpedo none; the beam's light hangs at its start.
    let light = sta_content::ShotLight { color: [0.2, 0.9, 0.4], falloff_start: 60.0, falloff_range: 7.0 };
    let mut lit = pulse();
    lit.look.light = Some(light.clone());
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2);
    setup.db = with_pulse(ShotCfg::default(), false, false, lit);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut seen = 0;
    for _ in 0..30 {
        app.update();
        let lights = app.world().resource::<crate::render::stock::nebula_light::PointLights>().shots.clone();
        let heads: Vec<Vec3> = shots(&mut app).iter().filter_map(|s| match s.geom {
            Geom::Segment { a, .. } => Some(a),
            _ => None,
        }).collect();
        assert_eq!(lights.len(), heads.len(), "one light per drawn pulse, none for the torpedo: {lights:?}");
        for (l, head) in lights.iter().zip(&heads) {
            assert_eq!((l.at, l.colour, l.falloff_start, l.falloff_range), (*head, Vec3::new(0.2, 0.9, 0.4), 60.0, 7.0));
            seen += 1;
        }
    }
    assert!(seen > 5, "the pulse was drawn with its light: {seen}");
    // A beam's light is at its start, not at the retracting end of its ribbon.
    let mut beam = authored_shot(ShotPath::Ribbon, Geom::Segment { a: Vec3::X, b: Vec3::Y }, 4.0, "beamspr");
    beam.light = Some(light);
    beam.origin = Vec3::Z;
    assert_eq!(beam.light_at().map(|(at, _)| at), Some(Vec3::Z));
    beam.geom = Geom::None;
    assert_eq!(beam.light_at(), None, "nothing drawn: no light");
}

#[test]
fn a_pulse_streak_and_a_torpedo_sprite_fly_to_their_target_and_end_on_the_hit() {
    let setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let (mut streaks, mut sprites) = (0, 0);
    for _ in 0..30 {
        app.update();
        for s in shots(&mut app) {
            let a = age(&app, &s);
            // The flight takes a whole number of ticks (its distance over 10 a tick, rounded up): the shot's own speed.
            let flown = s.muzzle.distance(s.to) / s.life * a;
            match s.geom {
                Geom::Segment { a: head, b: tail } => {
                    streaks += 1;
                    assert_eq!(s.path, ShotPath::Streak);
                    assert!((head.distance(s.muzzle) - (flown + 10.0)).abs() < 0.2, "head {head} after {a} ticks");
                    // min(Length = 30, distance flown) back along the path.
                    assert!((head.distance(tail) - 30.0f32.min(flown + 10.0)).abs() < 0.2, "{} long after {a} ticks", head.distance(tail));
                    assert_eq!(s.radius, 4.0);
                }
                Geom::Billboard { c } => {
                    sprites += 1;
                    assert_eq!(s.path, ShotPath::Sprite);
                    assert!((c.distance(s.muzzle) - flown).abs() < 0.2, "sprite at {c} after {a} ticks");
                }
                Geom::Model { .. } => panic!("no model shot in this scene"),
                Geom::None => {}
            }
        }
    }
    assert!(streaks > 10 && sprites > 10);
    // A Hit for the torpedo ends its sprite and not the pulse's streak.
    let mut hit = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2);
    let k = hit.db.key("w_torp").unwrap().0;
    let src = format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 2, def: \"t_target\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
        ], events: [
            {{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {w}, hardpoint: 1, target: {{ Entity: 2 }} }} }} }},
            {{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {k}, hardpoint: 2, target: {{ Entity: 2 }} }} }} }},
            {{ at: 14, event: {{ Hit: {{ target: 2, by: 1, weapon: {k}, facing: 0, shield: 0, hull: 60, at: {{ x: 0, y: 0, z: 590 }} }} }} }},
        ] }}",
        w = hit.db.key("w_pulse").unwrap().0
    );
    hit.events.clear();
    let inner = ScriptedSource::from_json5(&src, &hit.db).unwrap();
    let mut app = hit.app(Some(RenderProfile::Stock));
    *app.world_mut().resource_mut::<SimLink>() = SimLink::new(Box::new(Shielded { inner, shields: false, shields_until: None, held: None, attachment: None, dying_from: None, flown: Vec::new(), at_place: false, special: None }), Box::new(LocalRouter::new()), PlayerId(0));
    let mut after = Vec::new();
    for _ in 0..24 {
        app.update();
        after.push(shots(&mut app).iter().map(|s| s.path).collect::<Vec<_>>());
    }
    assert!(after.iter().any(|v| v.contains(&ShotPath::Sprite)));
    assert_eq!(after.last().unwrap(), &vec![ShotPath::Streak], "the torpedo's sprite ended at the hit, the pulse flies on");
}

/// [`content`] as the game `profile` (no feature switched on), every weapon a cannon.
fn content_as(profile: sta_content::Profile, shots: ShotCfg) -> ContentDb {
    content_launched_by(profile, shots, "cannon")
}

/// [`content_as`] with every weapon's own class `launcher` (its ordnance classes stay).
fn content_launched_by(profile: sta_content::Profile, shots: ShotCfg, launcher: &str) -> ContentDb {
    let base = content(ShotCfg::default());
    let mut builder = ContentBuilder::default().profile(profile).features(sta_content::Features::default());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for mut w in base.weapons().cloned() {
        w.launcher = sta_content::ClassLabel::new(launcher);
        builder = builder.weapon(w);
    }
    let mut rules = sta_content::Rules::default();
    rules.shots = shots;
    builder.build().unwrap().with_rules(rules)
}

/// `setup`'s app with the scripted `events` (JSON5 rows) in place of its own: the ship at the origin, the target (unit
/// 2) 600 ahead until `target_until`, and a second craft of the target's class (unit 3) 200 beside it.
fn app_with_events(setup: &Setup, events: &str, target_until: Option<u64>) -> App {
    let until = target_until.map_or(String::new(), |t| format!(", until: {t}"));
    let src = format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 2, def: \"t_target\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}]{until} }},
            {{ id: 3, def: \"t_target\", owner: 1, hull: 400, rails: [{{ at: 0, pos: {{ x: 200, y: 0, z: 600 }} }}] }},
        ], events: [{events}] }}"
    );
    let inner = ScriptedSource::from_json5(&src, &setup.db).unwrap();
    let mut app = setup.app(Some(RenderProfile::Stock));
    *app.world_mut().resource_mut::<SimLink>() = SimLink::new(Box::new(Shielded { inner, shields: setup.shields, shields_until: None, held: None, attachment: None, dying_from: None, flown: Vec::new(), at_place: false, special: None }), Box::new(LocalRouter::new()), PlayerId(0));
    app
}

/// The target's centre in the scenes of [`Setup`] and [`app_with_events`], render space.
const TARGET_AT: Vec3 = Vec3::new(0.0, 0.0, -600.0);

/// Armada II family: a pulse and a torpedo drawn along the straight line end on the raised shield, and the shot that
/// hit hands its end and its course to the impact effects. Armada I and STA64's own content keep the flight to the
/// node, as every game does with the shields down.
#[test]
fn in_the_armada_two_family_a_straight_shot_ends_on_the_raised_shield() {
    use sta_content::Profile;
    // The scene's craft have no model: the shield shape is the fallback ellipsoid about the default radius.
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, super::super::impacts::DEFAULT_RADIUS);
    let ends = |profile: Profile, shields: bool| {
        let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2).hit(30, "w_pulse");
        setup.db = content_as(profile, ShotCfg::default());
        setup.shields = shields;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let (mut to, mut handed) = (Vec::new(), Vec::new());
        for _ in 0..40 {
            app.update();
            // A shot the update has not placed yet still holds the end it was spawned with.
            to.extend(shots(&mut app).iter().filter(|s| s.geom != Geom::None).map(|s| (s.path, s.to, s.muzzle)));
            handed.extend(app.world().resource::<ShotEnds>().0.iter().copied());
        }
        (to, handed)
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (to, handed) = ends(profile, true);
        assert!(to.iter().any(|r| r.0 == ShotPath::Streak) && to.iter().any(|r| r.0 == ShotPath::Sprite), "{profile:?}");
        for (path, end, _) in &to {
            let from_centre = end.distance(TARGET_AT);
            assert!(from_centre > axes.min_element() - 0.1 && from_centre < axes.max_element() + 0.1, "{profile:?} {path:?}: ends {from_centre} from the centre");
        }
        // The pulse that hit: its end on the shield and its course from the muzzle to it.
        assert_eq!(handed.len(), 1, "{profile:?}");
        let (pulse_to, muzzle) = to.iter().find(|r| r.0 == ShotPath::Streak).map(|r| (r.1, r.2)).unwrap();
        assert_eq!((handed[0].by, handed[0].target), (EntityId(1), EntityId(2)));
        assert!(handed[0].at.unwrap().distance(pulse_to) < 1e-3, "{profile:?}: {:?}", handed[0].at);
        assert!(handed[0].course.distance((pulse_to - muzzle).normalize()) < 1e-3, "{profile:?}: {}", handed[0].course);
        // Shields down: on to the node (the centre of a craft without a model).
        let (to, _) = ends(profile, false);
        assert!(!to.is_empty() && to.iter().all(|r| r.1.distance(TARGET_AT) < 1e-3), "{profile:?}: shields down");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (to, _) = ends(profile, true);
        assert!(!to.is_empty() && to.iter().all(|r| r.1.distance(TARGET_AT) < 1e-3), "{profile:?}: the flight to the node stays");
    }
}

/// A flying shot that missed its hit roll is drawn past its target, one radius beside its centre, as far as its
/// weapon reaches, and no hit takes it; Armada I keeps today's drawing into the target.
#[test]
fn a_flying_shot_that_missed_flies_past_its_target() {
    use sta_content::Profile;
    let run = |profile: Profile, missed: bool| {
        let mut setup = Setup::new(ShotCfg::default());
        setup.db = content_as(profile, ShotCfg::default());
        let pulse = setup.db.key("w_pulse").unwrap().0;
        let mut events = format!("{{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {pulse}, hardpoint: 1, target: {{ Entity: 2 }} }} }} }},");
        if missed {
            events += &format!("{{ at: 4, event: {{ ShotMissed: {{ shooter: 1, weapon: {pulse}, hardpoint: 1, target: 2 }} }} }},");
        }
        // A hit of the same weapon on the target must not take a shot that missed.
        events += &format!("{{ at: 20, event: {{ Hit: {{ target: 2, by: 1, weapon: {pulse}, facing: 0, shield: 0, hull: 10, at: {{ x: 0, y: 0, z: 600 }} }} }} }},");
        let mut app = app_with_events(&setup, &events, None);
        let mut rows = Vec::new();
        for _ in 0..40 {
            app.update();
            rows.extend(shots(&mut app).iter().map(|s| (age(&app, s), s.clone())));
        }
        rows
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let rows = run(profile, true);
        let last_age = rows.iter().map(|r| r.0).fold(0.0, f32::max);
        assert!(last_age > 30.0, "{profile:?}: the hit took the shot that missed (last drawn at {last_age})");
        let s = &rows[0].1;
        assert!(matches!(s.target, Target::Point(_)) && s.missed && !s.flown, "{profile:?}: {:?}", s.target);
        // As far as the weapon reaches (no `lifeSpan`), on a line that passes the centre at about one radius.
        assert!((s.to.distance(s.muzzle) - 1000.0).abs() < 1.0, "{profile:?}: {}", s.to);
        let line = (s.to - s.muzzle).normalize();
        let beside = (TARGET_AT - s.muzzle).cross(line).length();
        let radius = super::super::impacts::DEFAULT_RADIUS;
        assert!(beside > radius - 1.0 && beside < radius + 0.1, "{profile:?}: passes {beside} from the centre");
        // A shot that hit is taken by its hit, at its target.
        let hit = run(profile, false);
        assert!(hit.iter().all(|r| r.1.target == Target::Entity(EntityId(2)) && !r.1.missed), "{profile:?}");
        assert!(hit.iter().map(|r| r.0).fold(0.0, f32::max) < 20.0, "{profile:?}: the hit ends the shot");
    }
    let rows = run(Profile::Sta1Classic, true);
    assert!(!rows.is_empty() && rows.iter().all(|r| r.1.target == Target::Entity(EntityId(2)) && !r.1.missed), "Armada I is not read");
}

/// Armada II family: only the cannon and launcher classes (the hooks' own cannon too) fire anything on a miss; a miss
/// of any other weapon class draws no shot. STA64's own content draws every miss flying past; Armada I keeps today's
/// drawing into the target.
#[test]
fn a_miss_of_a_class_without_one_draws_no_shot() {
    use sta_content::Profile;
    let drawn = |profile: Profile, launcher: &str| {
        let mut setup = Setup::new(ShotCfg::default());
        setup.db = content_launched_by(profile, ShotCfg::default(), launcher);
        let pulse = setup.db.key("w_pulse").unwrap().0;
        let events = format!(
            "{{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {pulse}, hardpoint: 1, target: {{ Entity: 2 }} }} }} }},
             {{ at: 4, event: {{ ShotMissed: {{ shooter: 1, weapon: {pulse}, hardpoint: 1, target: 2 }} }} }},"
        );
        let mut app = app_with_events(&setup, &events, None);
        let mut rows = Vec::new();
        for _ in 0..20 {
            app.update();
            rows.extend(shots(&mut app).iter().map(|s| s.missed));
        }
        rows
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let hooks = profile != Profile::Sta2Classic;
        for (launcher, fires) in [("cannon", true), ("launcher", true), ("cannonimp", hooks), ("tractorbeam", false)] {
            let rows = drawn(profile, launcher);
            assert_eq!(!rows.is_empty(), fires, "{profile:?} {launcher}");
            assert!(rows.iter().all(|missed| *missed), "{profile:?} {launcher}: drawn past its target");
        }
    }
    let rows = drawn(Profile::Native, "tractorbeam");
    assert!(!rows.is_empty() && rows.iter().all(|missed| *missed), "ours: every miss flies past");
    let rows = drawn(Profile::Sta1Classic, "tractorbeam");
    assert!(!rows.is_empty() && rows.iter().all(|missed| !*missed), "Armada I: into the target, as before");
}

/// A beam that missed keeps the direction it was fired in from wherever its hardpoint has moved to.
#[test]
fn a_missed_beam_ends_at_its_range_from_its_start() {
    let course = Vec3::new(0.0, 0.6, -0.8);
    assert_eq!(missed_beam_end(Vec3::ZERO, course, 1000.0), Vec3::new(0.0, 600.0, -800.0));
    let moved = Vec3::new(50.0, 0.0, 20.0);
    assert_eq!(missed_beam_end(moved, course, 1000.0) - moved, course * 1000.0, "the end moves with the start");
}

/// The hit that empties the shields: the view of its tick shows them down, but the shot ended on them. Its shield
/// explosion stands where the shot was last drawn to end, not at the hull node.
#[test]
fn the_shot_that_empties_the_shields_still_ended_on_them() {
    let (_, axes) = super::super::impacts::shield_axes(Vec3::NEG_Z, super::super::impacts::DEFAULT_RADIUS);
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).hit(30, "w_pulse");
    setup.db = content_as(sta_content::Profile::Sta2Classic, ShotCfg::default());
    setup.shields = true;
    setup.shields_until = Some(30);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut handed = Vec::new();
    for _ in 0..40 {
        app.update();
        handed.extend(app.world().resource::<ShotEnds>().0.iter().copied());
    }
    assert_eq!(handed.len(), 1);
    let from_centre = handed[0].at.unwrap().distance(TARGET_AT);
    assert!(from_centre > axes.min_element() - 0.1 && from_centre < axes.max_element() + 0.1, "ended {from_centre} from the centre");
}

/// A beam that missed is drawn beside its target to the weapon's range for the header's miss time, with no target,
/// and is not drawn at all without that time.
#[test]
fn a_beam_that_missed_is_drawn_to_its_range_for_the_miss_time() {
    let run = |cfg: ShotCfg| {
        let mut setup = Setup::new(cfg);
        setup.db = content_as(sta_content::Profile::Sta2Classic, cfg);
        setup.shields = true;
        let phaser = setup.db.key("w_phaser").unwrap().0;
        let events = format!(
            "{{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {phaser}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }},
             {{ at: 4, event: {{ ShotMissed: {{ shooter: 1, weapon: {phaser}, hardpoint: 0, target: 2 }} }} }},"
        );
        let mut app = app_with_events(&setup, &events, None);
        let mut rows = Vec::new();
        for _ in 0..60 {
            app.update();
            rows.extend(shots(&mut app).iter().map(|s| (age(&app, s), s.geom, s.missed, s.target)));
        }
        rows
    };
    let rows = run(ShotCfg { beam_miss_lifetime: Some(Fixed::from_f64(0.5)), ..ShotCfg::default() });
    let last_age = rows.iter().map(|r| r.0).fold(0.0, f32::max);
    assert!((14.0..16.0).contains(&last_age), "last drawn at age {last_age}");
    // It has no target: nothing of the target's (flare, shield hit) is raised where it ends.
    assert!(rows.iter().all(|r| r.2 && matches!(r.3, Target::Point(_))));
    // Past the grow (a fifth of thirty ticks) the end stands at the weapon's range, beside the target.
    let Geom::Segment { b, .. } = rows.iter().rev().find(|r| r.0 > 8.0).unwrap().1 else { panic!() };
    assert!((b.length() - 1000.0).abs() < 25.0, "the end {b} is at the weapon's range from the muzzle");
    // No miss time in the header: the engine's own short time (`ShotCfg::miss_lifetime`), a tenth of a second.
    let rows = run(ShotCfg::default());
    let last_age = rows.iter().filter(|r| r.1 != Geom::None).map(|r| r.0).fold(0.0, f32::max);
    assert!((2.0..4.5).contains(&last_age), "last drawn at age {last_age}");
}

/// A beam whose target is replaced follows the unit that took its place, as the sim's beam does.
#[test]
fn a_beam_follows_the_unit_that_replaced_its_target() {
    let setup = Setup::new(ShotCfg::default());
    let phaser = setup.db.key("w_phaser").unwrap().0;
    let fired = format!("{{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {phaser}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }},");
    let replaced = "{ at: 12, event: { Replaced: { old: 2, new: 3, select: false } } },";
    let run = |events: &str| {
        let mut app = app_with_events(&setup, events, Some(14));
        let mut rows = Vec::new();
        for _ in 0..40 {
            app.update();
            rows.extend(shots(&mut app).iter().map(|s| (age(&app, s), s.target, s.geom)));
        }
        rows
    };
    let rows = run(&format!("{fired}{replaced}"));
    let (last_age, target, geom) = *rows.last().unwrap();
    assert!(last_age > 25.0, "the beam ended with its first target (last drawn at age {last_age})");
    assert_eq!(target, Target::Entity(EntityId(3)));
    // At age 20 of 30 the beam stands at full length: its end is at the new unit, 200 beside the old one.
    let Geom::Segment { b, .. } = rows.iter().find(|r| r.0 >= 20.0).map_or(geom, |r| r.2) else { panic!() };
    assert!(b.distance(TARGET_AT + Vec3::X * 200.0) < 1.0, "{b}");
    // Without the replacement the target is simply gone: no miss time in the header, the beam ends at once.
    let gone = run(&fired);
    assert!(gone.iter().map(|r| r.0).fold(0.0, f32::max) < 14.0);
}

#[test]
fn white_unless_the_team_colour_flag_is_set_and_then_the_owners_for_the_listed_classes() {
    let palette = || crate::shared::team_colours::TeamColours(vec![("empty".into(), Color::srgb(0.5, 0.5, 0.5)), ("red".into(), Color::srgb(1.0, 0.0, 0.0))]);
    let colours = |flag: Option<bool>| {
        let cfg = ShotCfg { beam_miss_lifetime: None, normal_weapon_team_color: flag, ..ShotCfg::default() };
        let setup = Setup::new(cfg).fire(4, "w_phaser", 0).fire(4, "w_torp", 2).fire(4, "w_art", 4);
        let mut app = setup.app(Some(RenderProfile::Stock));
        app.insert_resource(palette());
        for _ in 0..8 {
            app.update();
        }
        shots(&mut app).into_iter().map(|s| (s.path, s.colour)).collect::<Vec<_>>()
    };
    for flag in [None, Some(false)] {
        assert!(colours(flag).iter().all(|c| c.1 == Vec3::ONE), "white without the flag");
    }
    let on = colours(Some(true));
    assert_eq!(on.len(), 3);
    // Seat 0 takes the first team entry; a class outside the list (artillery) stays white even with the flag.
    let red = Vec3::new(1.0, 0.0, 0.0);
    assert_eq!(on.iter().filter(|c| c.1 == red).count(), 2, "{on:?}");
    assert_eq!(on.iter().filter(|c| c.1 == Vec3::ONE).count(), 1, "{on:?}");
}

#[test]
fn sprites_resolve_with_the_ordnance_duration_of_their_content() {
    let mut fast = torpedo();
    fast.odf = "w_torp_fast".into();
    fast.look.sprite_duration = Some(0.5);
    let db = ContentBuilder::default().profile(sta_content::Profile::Native).weapon(phaser()).weapon(torpedo()).weapon(fast).build().unwrap();
    let sprites = ShotSprites::build(&table(), &db);
    assert!(sprites.get("BEAMSPR").is_some() && sprites.get("torpspr").is_some() && sprites.get("pulsespr").is_none(), "only the sprites the content names");
    // The torpedo sprite is shared and the one override wins for both.
    let at = |t: f32| sprites.get("torpspr").unwrap().rect_at(t)[0];
    assert!((at(0.3) - 0.5).abs() < 1e-6, "{}", at(0.3));
}

// ---------------------------------------------------------------------------------------------
// Flares
// ---------------------------------------------------------------------------------------------

fn flares(app: &mut App) -> Vec<Flare> {
    let mut v: Vec<Flare> = app.world_mut().query::<&Flare>().iter(app.world()).cloned().collect();
    v.sort_by(|a, b| (a.object.0, a.born).partial_cmp(&(b.object.0, b.born)).unwrap());
    v
}

fn of_kind(v: &[Flare], kind: FlareKind) -> Vec<Flare> {
    v.iter().filter(|f| f.kind == kind).cloned().collect()
}

/// Every flare of `kind` the app shows over `frames` frames, once each (by object and birth).
fn seen(app: &mut App, frames: usize, kind: FlareKind) -> Vec<Flare> {
    let mut all: Vec<Flare> = Vec::new();
    for _ in 0..frames {
        app.update();
        for f in of_kind(&flares(app), kind) {
            if !all.iter().any(|g| g.object == f.object && g.born == f.born) {
                all.push(f);
            }
        }
    }
    all
}

/// The model of unit `id`: a root and named nodes at given offsets (render space).
fn model(app: &mut App, id: u32, nodes: &[(&str, Vec3)]) -> Entity {
    let root = app.world_mut().spawn((GlobalTransform::default(), InheritedVisibility::VISIBLE)).id();
    for (name, at) in nodes {
        app.world_mut().spawn((Name::new(name.to_string()), GlobalTransform::from_translation(*at), ChildOf(root)));
    }
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), root);
    root
}

#[test]
fn the_muzzle_flare_lasts_the_part_of_the_life_after_the_grow_up_to_the_cap() {
    assert!((stock_flares::muzzle_life(1.0, 0.2) - 0.8).abs() < 1e-6);
    assert_eq!(stock_flares::muzzle_life(20.0, 0.1), stock_flares::MUZZLE_LIFE_CAP, "capped");
    assert_eq!(stock_flares::muzzle_life(1.0, 0.0), 1.0);
    assert_eq!(stock_flares::muzzle_life(1.0, 1.0), 0.0);
}

#[test]
fn only_the_ordnance_class_that_has_a_flare_raises_a_muzzle_flare_sized_and_timed_from_the_data() {
    let setup = Setup::new(ShotCfg::default())
        .fire(4, "w_phaser", 0)
        .fire(4, "w_pulse", 1)
        .fire(4, "w_torp", 2)
        .fire(4, "w_tractor", 3)
        .fire(4, "w_art", 4)
        .fire(4, "w_phaser_plain", 0);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let muzzle = seen(&mut app, 12, FlareKind::Muzzle);
    assert_eq!(muzzle.len(), 1, "{muzzle:?}");
    let f = &muzzle[0];
    assert_eq!(f.object, EntityId(1));
    assert_eq!(f.sprite, "flarespr");
    // Radius 4 times the multiplier 2; (1 - 0.2) of a 1 s life span, 24 ticks; the shot's colour (white).
    assert_eq!(f.half, 8.0);
    assert_eq!(f.life, 0.8 * TICK_HZ as f32);
    assert_eq!(f.colour, Vec3::ONE);
}

#[test]
fn the_impact_flare_appears_on_hull_hits_only() {
    // (shields up, target, weapon) and whether a hull hit.
    let cases = [
        (false, "t_target", "w_phaser", 1),
        (true, "t_target", "w_phaser", 0),
        (true, "t_target", "w_phaser_ign", 1),
        (true, "t_planet", "w_phaser", 1),
        (false, "t_planet", "w_phaser", 1),
    ];
    for (shields, target, weapon, want) in cases {
        let mut setup = Setup::new(ShotCfg::default()).fire(4, weapon, 0);
        setup.shields = shields;
        setup.target_def = target;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut impacts: Vec<Flare> = Vec::new();
        let mut fired = None;
        for _ in 0..45 {
            app.update();
            fired = fired.or_else(|| shots(&mut app).first().map(|s| s.fired));
            for f in of_kind(&flares(&mut app), FlareKind::Impact) {
                if !impacts.iter().any(|g| g.born == f.born) {
                    impacts.push(f);
                }
            }
        }
        assert_eq!(impacts.len(), want, "shields up {shields}, {target}, {weapon}");
        if let Some(f) = impacts.first() {
            // Radius 4 times 2, one second, white, on the target, born when the beam reaches it (a fifth of 30 ticks after the shot).
            assert_eq!((f.object, f.half, f.life, f.colour, f.sprite.as_str()), (EntityId(2), 8.0, TICK_HZ as f32, Vec3::ONE, stock_flares::IMPACT_SPRITE));
            let after = f.born - fired.unwrap() as f64;
            assert!((5.99..7.5).contains(&after), "born {after} ticks after the shot");
        }
    }
}

/// A beneficial beam draws no impact flare where no shield is up (Armada II family); Armada I, an ordinary beam
/// and a beneficial beam on a shielded target (a shield cap, never the flare) are as before.
#[test]
fn a_beneficial_beam_on_an_unshielded_target_draws_no_impact_flare() {
    use sta_content::Profile;
    let cases = [
        (Profile::Sta2Classic, false, "w_phaser_heal", 0),
        (Profile::Fo4, false, "w_phaser_heal", 0),
        (Profile::Native, false, "w_phaser_heal", 0),
        (Profile::Fo3, false, "w_phaser_heal", 0),
        (Profile::Sta2Classic, false, "w_phaser", 1),
        (Profile::Sta1Classic, false, "w_phaser_heal", 1),
        (Profile::Sta2Classic, true, "w_phaser_heal", 0),
    ];
    for (profile, shields, weapon, want) in cases {
        let mut setup = Setup::new(ShotCfg::default()).fire(4, weapon, 0);
        let db = content(ShotCfg::default());
        let mut r = sta_content::Rules::default();
        r.shots = ShotCfg::default();
        let mut builder = ContentBuilder::default().profile(profile);
        for w in ["w_phaser", "w_phaser_heal", "w_pulse", "w_torp", "w_tractor", "w_art", "w_holo"] {
            builder = builder.weapon(db.weapon(db.key(w).unwrap()).unwrap().clone());
        }
        for u in ["t_ship", "t_target"] {
            builder = builder.unit(db.unit(db.key(u).unwrap()).unwrap().clone());
        }
        setup.db = builder.build().unwrap().with_rules(r);
        setup.shields = shields;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut impacts: Vec<Flare> = Vec::new();
        for _ in 0..45 {
            app.update();
            for f in of_kind(&flares(&mut app), FlareKind::Impact) {
                if !impacts.iter().any(|g| g.born == f.born) {
                    impacts.push(f);
                }
            }
        }
        assert_eq!(impacts.len(), want, "{profile:?}, shields up {shields}, {weapon}");
    }
}

#[test]
fn a_beam_at_a_point_and_the_other_classes_raise_no_impact_flare() {
    let setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1).fire(4, "w_torp", 2).fire(4, "w_art", 4).fire(4, "w_tractor", 3).fire_at_point(4, "w_phaser", 0);
    let mut app = setup.app(Some(RenderProfile::Stock));
    // The phaser at a place is drawn (a stock beam), muzzle flare and all, but has no object to land on.
    let mut beam = false;
    let mut impacts = Vec::new();
    for _ in 0..90 {
        app.update();
        beam |= shots(&mut app).iter().any(|s| s.path == ShotPath::Ribbon);
        impacts.extend(of_kind(&flares(&mut app), FlareKind::Impact));
    }
    assert!(beam, "the beam at a point was not fired");
    assert!(impacts.is_empty());
}

#[test]
fn flares_follow_their_objects() {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    setup.target_x = 300;
    let mut app = setup.app(Some(RenderProfile::Stock));
    // The muzzle's node 20 ahead of the moving ship; the target's hull hardpoint 7 right and 2 ahead of its centre.
    model(&mut app, 1, &[("HP_Phaser", Vec3::new(0.0, 0.0, -20.0))]);
    model(&mut app, 2, &[("hull_a", Vec3::new(7.0, 0.0, -2.0)), ("hull_b", Vec3::new(7.0, 0.0, -2.0))]);
    let (mut muzzle_x, mut impact_x) = (Vec::new(), Vec::new());
    for _ in 0..40 {
        app.update();
        let centre = {
            let w = app.world();
            point(w.resource::<SimLink>(), EntityId(2), w.resource::<AnimClock>().alpha()).unwrap()
        };
        for f in flares(&mut app) {
            match f.kind {
                FlareKind::Muzzle => {
                    assert!((f.at.z - -20.0).abs() < 1e-3, "{}", f.at);
                    muzzle_x.push(f.at.x);
                }
                FlareKind::Impact => {
                    // In the target's frame: the same offset from its centre whatever it has moved.
                    assert!((f.at - centre).distance(Vec3::new(7.0, 0.0, -2.0)) < 1e-2, "{} from the target at {centre}", f.at);
                    impact_x.push(f.at.x);
                }
                FlareKind::HullHit | FlareKind::DeathSpark | FlareKind::RepairSpark => unreachable!("no sparks in this scene"),
            }
        }
    }
    assert!(muzzle_x.len() > 10 && impact_x.len() > 10, "{} / {}", muzzle_x.len(), impact_x.len());
    assert!(muzzle_x.last().unwrap() > muzzle_x.first().unwrap(), "the muzzle flare stood still while the ship moved");
    assert!(impact_x.last().unwrap() - impact_x.first().unwrap() > 5.0, "the impact flare stood still while the target moved");
}

#[test]
fn a_muzzle_flare_ends_before_its_beam_and_with_its_owner() {
    let mut app = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0).app(Some(RenderProfile::Stock));
    let mut muzzle_last = 0;
    let mut beam_last = 0;
    for i in 0..45 {
        app.update();
        if !of_kind(&flares(&mut app), FlareKind::Muzzle).is_empty() {
            muzzle_last = i;
        }
        if !shots(&mut app).is_empty() {
            beam_last = i;
        }
    }
    assert!(muzzle_last + 4 <= beam_last, "the flare lasts 24 ticks of the beam's 30 (flare {muzzle_last}, beam {beam_last})");
    assert!(app.world().resource::<NodeParticles>().total() == 0, "its slots are free again");
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0);
    setup.shooter_until = Some(10);
    let mut app = setup.app(Some(RenderProfile::Stock));
    for _ in 0..20 {
        app.update();
    }
    assert!(of_kind(&flares(&mut app), FlareKind::Muzzle).is_empty(), "the owner is gone");
}

#[test]
fn at_most_four_flares_live_per_object() {
    let mut setup = Setup::new(ShotCfg::default());
    for t in 4..10 {
        setup = setup.fire(t, "w_phaser", 0);
    }
    let mut app = setup.app(Some(RenderProfile::Stock));
    let (mut most_muzzle, mut most_impact) = (0, 0);
    let mut fired = Vec::new();
    for _ in 0..50 {
        app.update();
        let now = flares(&mut app);
        most_muzzle = most_muzzle.max(of_kind(&now, FlareKind::Muzzle).len());
        most_impact = most_impact.max(of_kind(&now, FlareKind::Impact).len());
        let store = app.world().resource::<NodeParticles>();
        assert!(store.live(EntityId(1)) <= 4 && store.live(EntityId(2)) <= 4);
        assert_eq!(store.total(), now.len(), "the store knows exactly the live flares");
        for s in shots(&mut app) {
            if !fired.contains(&s.fired) {
                fired.push(s.fired);
            }
        }
    }
    assert_eq!((most_muzzle, most_impact), (4, 4), "six beams, four flares of each kind");
    assert_eq!(fired.len(), 6);
    // The newest lose (INTERIM): the muzzle flares that were drawn are those of the first four beams.
    let mut app = {
        let mut s = Setup::new(ShotCfg::default());
        for t in 4..10 {
            s = s.fire(t, "w_phaser", 0);
        }
        s.app(Some(RenderProfile::Stock))
    };
    let muzzle = seen(&mut app, 12, FlareKind::Muzzle);
    let mut born: Vec<f64> = muzzle.iter().map(|f| f.born).collect();
    born.sort_by(f64::total_cmp);
    fired.sort_unstable();
    assert_eq!(born, fired[..4].iter().map(|t| *t as f64).collect::<Vec<_>>());
}

#[test]
fn the_cap_is_four_per_object_and_two_hundred_in_all_for_any_kind_of_particle() {
    let mut world = World::new();
    let mut store = NodeParticles::default();
    // Four on one object, the fifth is refused; another object has its own four.
    for _ in 0..4 {
        let e = world.spawn_empty().id();
        assert!(store.admit(EntityId(1), e));
    }
    let e = world.spawn_empty().id();
    assert!(!store.admit(EntityId(1), e) && !store.has_room(EntityId(1)));
    assert!(store.admit(EntityId(2), e));
    // Fifty objects of four fill it to two hundred; no object has room after that.
    for obj in 10..60 {
        for _ in 0..4 {
            let e = world.spawn_empty().id();
            if store.total() < stock_flares::MAX_TOTAL {
                assert!(store.admit(EntityId(obj), e), "object {obj}");
            }
        }
    }
    assert_eq!(store.total(), stock_flares::MAX_TOTAL);
    assert!(!store.has_room(EntityId(999)) && !store.admit(EntityId(999), e));
    // A slot given back is free again.
    let first = store.slots_for_test()[0];
    store.release(first);
    assert!(store.has_room(EntityId(999)));
}

/// #1145 (N2): the Stock path follows the same rule: a beam of a shooter the client does not draw is laid out only
/// where its origin is over ground in sight; its impact flare follows its target.
#[test]
fn a_stock_beam_of_a_hidden_shooter_is_not_laid_out_and_its_flare_follows_the_target() {
    let run = |shooter_drawn: bool, target_drawn: bool, seen_origin: bool| {
        let mut app = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0).app(Some(RenderProfile::Stock));
        let mut grid = crate::render::fog::FogGrid::new([-1000.0, -1000.0], [1000.0, 1000.0]);
        if seen_origin {
            let c = grid.cell_of(0.0, 0.0).unwrap();
            grid.set_cell_for_test(c % grid.w, c / grid.w, true, true);
        }
        app.insert_resource(crate::render::fog::FogState { grid, updates: 1 });
        for (id, on) in [(1, shooter_drawn), (2, target_drawn)] {
            if on {
                let e = app.world_mut().spawn(GlobalTransform::default()).id();
                app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), e);
            }
        }
        let (mut laid, mut flare_shown, mut flare_seen) = (false, false, false);
        for _ in 0..45 {
            app.update();
            laid |= shots(&mut app).iter().any(|s| !matches!(s.geom, Geom::None));
            // The flare's `shown` is set by the visibility system after it is made: read it at the end of its life.
            let now = of_kind(&flares(&mut app), FlareKind::Impact);
            if !now.is_empty() {
                flare_seen = true;
                flare_shown = now.iter().any(|f| f.shown);
            }
        }
        (laid, flare_seen, flare_shown)
    };
    // Hidden shooter, hidden target, nothing in sight: no beam, no shown flare.
    let (laid, seen, shown) = run(false, false, false);
    assert!(!laid && !shown, "nothing of unseen units over unseen ground: laid {laid}, flare exists {seen}, shown {shown}");
    // Hidden shooter, drawn target: the flare on the target shows, the beam (the shooter's place) does not.
    let (laid, seen, shown) = run(false, true, false);
    assert!(!laid, "the hidden shooter's place is not shown");
    assert!(seen && shown, "the flare on a unit the client draws shows");
    // The origin over ground in sight: the beam is laid out.
    assert!(run(false, false, true).0, "origin in sight: drawn");
    // A drawn shooter: always.
    assert!(run(true, true, false).0, "a drawn shooter's beam is laid out whatever the ground");
}

/// The frames a phaser fired at tick 4 is laid out in, in game `profile` over ground out of sight. `seen` lists the
/// units the client draws, each from the frame given on; `origin_seen`: the ground where the beam starts is in sight;
/// `camera`: how far the camera is from there, with an object culling distance of 1000.
fn beam_frames(profile: sta_content::Profile, seen: &[(u32, usize)], origin_seen: bool, camera: Option<f32>) -> Vec<usize> {
    let mut app = Setup::new(ShotCfg::default()).of_game(profile).fire(4, "w_phaser", 0).app(Some(RenderProfile::Stock));
    let mut grid = crate::render::fog::FogGrid::new([-1000.0, -1000.0], [1000.0, 1000.0]);
    if origin_seen {
        let c = grid.cell_of(0.0, 0.0).unwrap();
        grid.set_cell_for_test(c % grid.w, c / grid.w, true, true);
    }
    app.insert_resource(crate::render::fog::FogState { grid, updates: 1 });
    if let Some(height) = camera {
        app.insert_resource(crate::render::cull::CullParams { cull: 1000.0, object_culling: true, ..default() });
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_translation(Vec3::Y * height)));
    }
    let mut frames = Vec::new();
    for frame in 0..45 {
        for &(id, from) in seen {
            if from == frame {
                let e = app.world_mut().spawn(GlobalTransform::default()).id();
                app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), e);
            }
        }
        app.update();
        if shots(&mut app).iter().any(|s| !matches!(s.geom, Geom::None)) {
            frames.push(frame);
        }
    }
    frames
}

/// In the Armada II family a shot shows while its shooter or its target is in sight, asked every frame; failing both,
/// while its own place is in sight within the object culling distance.
#[test]
fn an_armada_two_shot_shows_while_its_shooter_or_its_target_is_in_sight() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let whole = beam_frames(profile, &[(1, 0), (2, 0)], false, None);
        assert!(whole.len() > 20, "{profile:?}: {whole:?}");
        assert_eq!(beam_frames(profile, &[(1, 0)], false, None), whole, "{profile:?}: the shooter alone");
        assert_eq!(beam_frames(profile, &[(2, 0)], false, None), whole, "{profile:?}: the target alone");
        assert!(beam_frames(profile, &[], false, None).is_empty(), "{profile:?}: nothing in sight");
        // The target comes into sight half way.
        let late: Vec<usize> = whole.iter().copied().filter(|&f| f >= 20).collect();
        assert_eq!(beam_frames(profile, &[(2, 20)], false, None), late, "{profile:?}: asked every frame");
        // Neither, but its own place.
        assert_eq!(beam_frames(profile, &[], true, Some(900.0)), whole, "{profile:?}: within the culling distance");
        assert!(beam_frames(profile, &[], true, Some(1100.0)).is_empty(), "{profile:?}: past the culling distance");
        assert_eq!(beam_frames(profile, &[(1, 0)], false, Some(1100.0)), whole, "{profile:?}: the distance is for a shot of nobody in sight");
    }
    // Armada I (not read) and Native ask for the shooter at the fire.
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(beam_frames(profile, &[(2, 0)], false, None).is_empty(), "{profile:?}: the target alone");
        assert!(beam_frames(profile, &[(1, 20)], false, None).is_empty(), "{profile:?}: the shooter too late");
        assert!(!beam_frames(profile, &[(1, 0)], false, None).is_empty(), "{profile:?}: the shooter");
    }
}

#[test]
fn flares_are_drawn_only_while_their_object_is_visible() {
    let mut app = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0).app(Some(RenderProfile::Stock));
    let root = model(&mut app, 1, &[("HP_Phaser", Vec3::new(0.0, 0.0, -20.0))]);
    app.world_mut().entity_mut(root).insert(InheritedVisibility::HIDDEN);
    for _ in 0..12 {
        app.update();
    }
    let hidden = of_kind(&flares(&mut app), FlareKind::Muzzle);
    assert_eq!(hidden.len(), 1, "a hidden object's flare still exists and holds its slot");
    assert!(!hidden[0].shown);
    let sprites = ShotSprites::build(&table(), app.world().resource::<ContentRes>().0.as_ref());
    let quads = |v: &[Flare]| lay_out(std::iter::empty(), v.iter(), std::iter::empty(), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y).values().map(|g| g.idx.len() / 6).sum::<usize>();
    assert_eq!(quads(&hidden), 0);
    app.world_mut().entity_mut(root).insert(InheritedVisibility::VISIBLE);
    app.update();
    let shown = of_kind(&flares(&mut app), FlareKind::Muzzle);
    assert!(shown[0].shown);
    assert_eq!(quads(&shown), 1);
    // The quad is a screen-aligned square of twice the half size about the flare.
    let g = &lay_out(std::iter::empty(), shown.iter(), std::iter::empty(), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y)["flarespr"];
    let (min, max) = g.pos.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(Vec3::from(*p)), b.max(Vec3::from(*p))));
    assert!((max - min - Vec3::new(16.0, 16.0, 0.0)).length() < 1e-3);
}

#[test]
fn the_remaster_look_raises_no_flares_and_the_flare_sprites_are_resolved_for_the_stock_one() {
    let setup = mixed_setup(ShotCfg::default());
    for profile in [None, Some(RenderProfile::Refit)] {
        let mut app = setup.app(profile);
        for _ in 0..120 {
            app.update();
            assert!(flares(&mut app).is_empty());
        }
        assert_eq!(app.world().resource::<NodeParticles>().total(), 0);
    }
    // Under Stock the same scene raises them; the sprites table of the content holds the flares' sprites.
    let mut app = setup.app(Some(RenderProfile::Stock));
    assert!(!seen(&mut app, 120, FlareKind::Muzzle).is_empty());
    let sprites = ShotSprites::build(&table(), &setup.db);
    assert!(sprites.get("flarespr").is_some() && sprites.get(stock_flares::IMPACT_SPRITE).is_some());
}

// ---------------------------------------------------------------------------------------------
// Against the mounted files
// ---------------------------------------------------------------------------------------------

/// With an install variable (docs/GATED_TESTS.md): every shot definition with a stock path names a
/// sprite of the mounted sprite table whose texture exists in the mounted files. The texture is demanded of the
/// weapons some object mounts or a mounted weapon hands out (`extraWeapon`); an install may keep any other
/// definition without its art, which is only printed.
/// Skips without an install.
#[test]
fn install_every_stock_shot_resolves_its_sprite_and_texture() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), m.as_deref()).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let table = sta_assets::load_sprite_table(&vfs);
    let mut mounted: std::collections::BTreeSet<_> = db.units().flat_map(|u| &u.hardpoints).map(|h| h.weapon.key).collect();
    loop {
        let handed_out: Vec<_> = db.weapons()
            .filter(|w| mounted.contains(&w.key))
            .filter_map(|w| db.key(w.uni_ordnance.as_ref()?.extra_weapon.as_deref()?))
            .filter(|key| !mounted.contains(key))
            .collect();
        if handed_out.is_empty() {
            break;
        }
        mounted.extend(handed_out);
    }
    let (mut with_path, mut drawn, mut bad) = (0, 0, Vec::new());
    let mut fallbacks: BTreeMap<&'static str, usize> = BTreeMap::new();
    for w in db.weapons().filter(|w| class_path(&w.class.0).is_some()) {
        with_path += 1;
        if let Some(name) = w.look.sprite.as_deref()
            && let Some(s) = table.sprite(name)
            && sta_assets::find_texture(&vfs, &s.texture).is_none()
        {
            let missing = format!("{}: the texture of sprite {name} is not in the install", w.odf);
            if mounted.contains(&w.key) {
                bad.push(missing);
            } else {
                eprintln!("no object mounts it or is handed it: {missing}");
            }
        }
        match shot_spec_or_reason(w, &table) {
            Ok(_) => drawn += 1,
            Err(why) => {
                *fallbacks.entry(why).or_default() += 1;
                eprintln!("fallback: {} ({}): {why}", w.odf, w.class.0);
                if why == "its Sprite is in no sprite table" {
                    bad.push(format!("{}: sprite is in no sprite table", w.odf));
                }
            }
        }
    }
    eprintln!("{with_path} shot definitions with a stock path, {drawn} drawn the stock way, fallbacks by reason: {fallbacks:?}");
    assert!(db.weapons().any(|w| mounted.contains(&w.key) && class_path(&w.class.0).is_some()), "no object mounts a weapon with a stock path");
    assert!(with_path > 0 && drawn > 0, "no shot definition took the stock path ({with_path} with a class path, {drawn} drawn)");
    assert!(bad.is_empty(), "{bad:#?}");
}

/// With an install variable (docs/GATED_TESTS.md): every shot definition with a muzzle flare resolves its
/// flare sprite in the mounted sprite table and finds its texture, and so does the impact flare's.
#[test]
fn install_every_flare_resolves_its_sprite_and_texture() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.active_mod.clone();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), m.as_deref()).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let table = sta_assets::load_sprite_table(&vfs);
    let usable = |name: &str| -> Result<(), String> {
        let s = table.sprite(name).ok_or(format!("sprite {name} is in no sprite table"))?;
        if spr_anim::sprite_blend(&s.material) != SpriteBlend::Add {
            return Err(format!("sprite {name} is not additive"));
        }
        sta_assets::find_texture(&vfs, &s.texture).map(|_| ()).ok_or(format!("texture of sprite {name} is not mounted"))
    };
    let (mut with_flare, mut bad) = (0, Vec::new());
    for w in db.weapons() {
        let Some(f) = w.look.flare.as_ref() else { continue };
        with_flare += 1;
        if let Err(e) = usable(&f.sprite) {
            bad.push(format!("{}: {e}", w.odf));
        }
    }
    if let Err(e) = usable(stock_flares::IMPACT_SPRITE) {
        bad.push(format!("the impact flare: {e}"));
    }
    eprintln!("{with_flare} shot definitions with a muzzle flare");
    assert!(with_flare > 0, "no definition has a flare");
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---------------------------------------------------------------------------------------------
// On the GPU
// ---------------------------------------------------------------------------------------------

/// With `STA64_GPU_TESTS=1` and a hardware adapter: a shot drawn with the material over a bright
/// background adds to it, the texture's alpha darkens nothing, and an opaque surface in front of it
/// hides it (depth test on). Prints SKIP and passes otherwise.
#[test]
fn gpu_a_shot_adds_to_the_frame_and_the_texture_alpha_does_not_darken_it() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::render::RenderPlugin;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::window::ExitCondition;
    use std::sync::Mutex;

    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to draw a stock shot");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .set(ImagePlugin::default_linear())
            // The global logger is set once per process; the tests that read shader errors from it need it for themselves.
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::winit::WinitPlugin>(),
    );
    if let Some(info) = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        && crate::shared::adapter::is_software_adapter(info.device_type, &info.name)
    {
        eprintln!("SKIP: only a software adapter is available ({})", info.name);
        return;
    }
    app.add_plugins(StockShotsMaterialPlugin).insert_resource(ClearColor(Color::BLACK));
    // A 2 x 1 texture, every texel the same grey; the left one opaque, the right one with alpha 0.
    let grey = 64u8;
    let texture = Image::new(
        Extent3d { width: 2, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![grey, grey, grey, 255, grey, grey, grey, 0],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let texture = app.world_mut().resource_mut::<Assets<Image>>().add(texture);
    let mut target = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    // The shot: a ribbon 2 wide from x = -1 to 1 at z = 1 (nearer the camera than the background at z = 0).
    let mut g = Geo::default();
    g.quad([Vec3::new(-2.0, 2.0, 1.0), Vec3::new(2.0, 2.0, 1.0), Vec3::new(2.0, -2.0, 1.0), Vec3::new(-2.0, -2.0, 1.0)], 1.0, Vec3::ONE);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, g.pos.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, g.uv.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, g.col.clone())
        .with_inserted_indices(Indices::U32(g.idx.clone()));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let shot = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial {
        params: ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec4::ONE },
        texture,
    });
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(shot), Transform::IDENTITY));
    // A background of linear 0.2 grey, and an opaque green surface in front of the shot over the upper half.
    let flat = |c: Color| StandardMaterial { base_color: c, unlit: true, ..default() };
    let bg = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(flat(Color::linear_rgb(0.2, 0.2, 0.2)));
    let green = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(flat(Color::linear_rgb(0.0, 0.5, 0.0)));
    let plane = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(40.0, 40.0));
    let upper = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(40.0, 20.0));
    app.world_mut().spawn((Mesh3d(plane), MeshMaterial3d(bg), Transform::IDENTITY));
    app.world_mut().spawn((Mesh3d(upper), MeshMaterial3d(green), Transform::from_xyz(0.0, 10.0, 2.0)));
    app.world_mut().spawn((
        Camera3d::default(),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.finish();
    app.cleanup();
    // The shader is an asset loaded in the background: give it frames before the capture.
    for _ in 0..90 {
        app.update();
    }
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let out = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| out.lock().unwrap().push(shot.image.clone()));
    for _ in 0..60 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let frame = frames.lock().unwrap().first().cloned().expect("no capture");
    let rgba = frame.try_into_dynamic().unwrap().to_rgba8();
    let px = |x: u32, y: u32| rgba.get_pixel(x, y).0;
    let srgb = |lin: f32| (Color::from(LinearRgba::new(lin, lin, lin, 1.0)).to_srgba().red * 255.0).round() as i32;
    let close = |got: u8, want: i32| (i32::from(got) - want).abs() <= 4;
    // The camera is 10 away, the shot 9: about 8.6 pixels a unit, so the shot covers pixels 15 to 49. Left and right halves of the shot, below the middle.
    let sum = 0.2 + f32::from(grey) / 255.0;
    let (left, right, outside) = (px(24, 41), px(40, 41), px(5, 41));
    eprintln!("left {left:?}, right {right:?}, outside {outside:?}, hidden {:?}", px(24, 23));
    assert!(close(outside[0], srgb(0.2)), "the background {outside:?}");
    assert!(close(left[0], srgb(sum)), "the opaque texel adds: {left:?} against {}", srgb(sum));
    assert!(close(right[0], srgb(sum)), "a texel with alpha 0 adds as much, it does not darken: {right:?}");
    // Behind the green surface the shot is not seen at all (red stays 0 where the shot would add grey).
    let hidden = px(24, 23);
    assert!(hidden[0] <= 3 && hidden[2] <= 3, "the shot shows through an opaque surface in front: {hidden:?}");
}

/// A shot whose sprite's picture is in no mounted file is still drawn, with the white default picture, which leaves
/// its plain colour.
#[test]
fn a_shot_without_a_picture_is_drawn_in_its_plain_colour() {
    use bevy::ecs::system::RunSystemOnce;
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@tmaterial=additive\nbolt tex_nowhere 0 0 32 32\n");
    let db = ContentBuilder::default().weapon(weapon("w_bolt", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("bolt") })).build().unwrap();
    let mut world = World::new();
    world.insert_resource(ShotSprites::build(&table, &db));
    world.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()));
    world.init_resource::<crate::render::textures::TextureCache>();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<StockShotMaterial>>();
    world.init_resource::<ShotBatches>();
    world.spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, 100.0)));
    world.spawn(authored_shot(ShotPath::Sprite, Geom::Billboard { c: Vec3::ZERO }, 2.0, "bolt"));
    world.run_system_once(draw_shots).unwrap();
    let batch = world.resource::<ShotBatches>().map.get("bolt").expect("the shot is drawn");
    let material = world.resource::<Assets<StockShotMaterial>>().get(&batch.material).unwrap();
    assert_eq!(material.texture, Handle::default());
}

/// A tiled sprite repeats by the length of the drawn edge over its rectangle's width, as a square too; a posed
/// sprite that needs its picture gets no batch without it.
#[test]
fn a_tiled_square_repeats_by_its_edge_and_a_glow_can_need_its_picture() {
    use bevy::ecs::system::RunSystemOnce;
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@tmaterial=additive\nband tex_nowhere 0 0 32 32 @tile_u\n");
    let db = ContentBuilder::default().weapon(weapon("w_band", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("band") })).build().unwrap();
    let sprites = ShotSprites::build(&table, &db);
    let shot = authored_shot(ShotPath::Sprite, Geom::Billboard { c: Vec3::ZERO }, 40.0, "band");
    let geo = lay_out(std::iter::once(&shot), std::iter::empty(), std::iter::empty(), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y);
    let u = geo["band"].uv.iter().map(|uv| uv[0]).fold(0.0, f32::max);
    assert_eq!(u, 80.0 / sprites.get_lower("band").unwrap().rect_width);

    let mut world = World::new();
    world.insert_resource(sprites);
    world.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()));
    world.init_resource::<crate::render::textures::TextureCache>();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<StockShotMaterial>>();
    world.init_resource::<ShotBatches>();
    world.spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, 100.0)));
    world.spawn((PoseSprite { sprite: "band".into(), at: Vec3::ZERO, half: 1.0, colour: Vec3::ONE, anim: None }, OnlyWithPicture));
    world.run_system_once(draw_shots).unwrap();
    assert!(world.resource::<ShotBatches>().map.is_empty(), "no picture, no glow");
}

/// A stock shot as the update system leaves it, for the layout and the frame tests.
fn authored_shot(path: ShotPath, geom: Geom, radius: f32, sprite: &str) -> StockShot {
    StockShot {
        path,
        shooter: EntityId(1),
        weapon: ContentKey(0),
        target: Target::Entity(EntityId(2)),
        fired: 0,
        life: 100.0,
        sprite: sprite.to_owned(),
        radius,
        length: 0.0,
        colour: Vec3::ONE,
        own_blend: false,
        light: None,
        origin: Vec3::ZERO,
        travel: 0.0,
        range: 1000.0,
        ignore_shield: false,
        stops_at_shield: false,
        missed: false,
        course: Vec3::Z,
        beneficial: false,
        miss: None,
        node: None,
        native_mount: None,
        target_node: None,
        a1_attachment: None,
        muzzle: Vec3::ZERO,
        per_tick: 0.0,
        to: Vec3::ZERO,
        last_body: None,
        last_end: Vec3::ZERO,
        shield_end: Vec3::ZERO,
        pinned: false,
        hidden_shooter: false,
        muzzle_flare: None,
        impact_flare: None,
        arrived: false,
        hook_explosion: false,
        flown: false,
        bound: None,
        start_distance: 0.0,
        progress: 0.0,
        muzzle_offset: Vec3::ZERO,
        aim_offset: Vec3::ZERO,
        unbound_fallback: false,
        end_height: None,
        sim_lost: false,
        colour_from: ShotColour::Sprite,
        fixed_end: false,
        shield_beam: None,
        standing_raised: false,
        sustained_slot: None,
        model_flight: ModelFlight::TargetLerp,
        geom,
    }
}

/// With `STA64_GPU_TESTS=1` and a hardware adapter: an AUTHORED atlas (one flat colour per flipbook frame, and a
/// white marker in the top left corner of every cell) drawn through the shot layout and material that
/// `draw_shots` uses, for a ribbon, a streak and a billboard, read back from the frame:
/// - the cell: only the frame's colour (and the marker) shows, none of its neighbours;
/// - the texture's start: at the beam's muzzle end for the ribbon, at the head for the streak;
/// - no flipped axis: the marker is at the texture's top left, which a ribbon puts on its + side (the side
///   the eye-relative cross product gives), the billboard at the screen's top left;
/// - the frame order at a given game time: the colour at four times a quarter of the flipbook apart.
///
/// Prints SKIP and passes otherwise.
#[test]
fn gpu_the_atlas_is_drawn_in_its_cell_the_right_way_round_and_in_frame_order() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::image::ImageSampler;
    use bevy::render::RenderPlugin;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::window::ExitCondition;
    use std::sync::Mutex;

    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to draw the atlas test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .set(ImagePlugin::default_linear())
            // The global logger is set once per process; the tests that read shader errors from it need it for themselves.
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::winit::WinitPlugin>(),
    );
    if let Some(info) = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>() {
        eprintln!("adapter: {} ({:?})", info.name, info.device_type);
        if crate::shared::adapter::is_software_adapter(info.device_type, &info.name) {
            eprintln!("SKIP: only a software adapter is available ({})", info.name);
            return;
        }
    }
    app.add_plugins(StockShotsMaterialPlugin).insert_resource(ClearColor(Color::BLACK));

    // The atlas: a 2 x 2 grid of 32 x 32 cells, frame k at column k % 2, row k / 2 (frames 2 and 3 are in the second
    // row). Cell k is one flat colour, its top left 8 x 8 texels are white.
    let frame_colour = [[255u8, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
    let mut data = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let c = if x % 32 < 8 && y % 32 < 8 { [255, 255, 255] } else { frame_colour[x / 32 + 2 * (y / 32)] };
            data.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut atlas = Image::new(Extent3d { width: 64, height: 64, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    atlas.sampler = ImageSampler::nearest();
    let texture = app.world_mut().resource_mut::<Assets<Image>>().add(atlas);

    // Its sprite table and content, resolved the way the game resolves them: one sprite, four frames in a second, row by row.
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\natlas tex_atlas 0 0 32 32 @anim=flip4\nband tex_atlas 16 0 32 32 @tile_u\n@animation flip4\noffset 4 1.0 step\n@auto=square\n@keyframes\n");
    let db = ContentBuilder::default().weapon(weapon("w_atlas", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("atlas") })).build().unwrap();
    let sprites = ShotSprites::build(&table, &db);
    let sprite = sprites.get("atlas").expect("the authored sprite resolves").clone();

    // The camera 1 pixel per world unit at z = 0: a 128 x 128 target, a 45 degree view, the eye at 64 / tan(22.5 degrees).
    let eye = Vec3::new(0.0, 0.0, 64.0 / (std::f32::consts::FRAC_PI_8).tan());
    // Ribbon: from the muzzle (-60, -20) to (0, -20), 16 wide. Streak: head (55, 40), tail (15, 40), 24 wide. Billboard: centre (-40, 30), half 12.
    let ribbon = authored_shot(ShotPath::Ribbon, Geom::Segment { a: Vec3::new(-60.0, -20.0, 0.0), b: Vec3::new(0.0, -20.0, 0.0) }, 16.0, "atlas");
    let streak = authored_shot(ShotPath::Streak, Geom::Segment { a: Vec3::new(55.0, 40.0, 0.0), b: Vec3::new(15.0, 40.0, 0.0) }, 24.0, "atlas");
    let billboard = authored_shot(ShotPath::Sprite, Geom::Billboard { c: Vec3::new(-40.0, 30.0, 0.0) }, 12.0, "atlas");
    let shots = [ribbon, streak, billboard];
    let g = &lay_out(shots.iter(), std::iter::empty(), std::iter::empty(), &sprites, eye, Vec3::X, Vec3::Y)["atlas"];
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, g.pos.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; g.pos.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, g.uv.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, g.col.clone())
        .with_inserted_indices(Indices::U32(g.idx.clone()));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let params_at = |t: f32| ShotParams { rect: Vec4::from(sprite.rect_at(t)), flags: Vec4::new(f32::from(sprite.tile_u), 0.0, 0.0, 0.0), tint: Vec4::ONE };
    let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: params_at(0.0), texture: texture.clone() });
    let material_texture = texture;
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), Transform::IDENTITY));
    // A tiled ribbon two repeats long (a repeat is the rectangle's raw width, 32): each repeat shows the whole page
    // across, from the rectangle's left edge at texel 16.
    let band = ShotSprite::resolve(&table, "band", None).unwrap();
    assert!(band.tile_u);
    let mut tiled = Geo::default();
    tiled.ribbon(eye, Vec3::new(-60.0, -44.0, 0.0), Vec3::new(4.0, -44.0, 0.0), 16.0, 64.0 / band.rect_width, Vec3::ONE);
    let tiled = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, tiled.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, tiled.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, tiled.col)
        .with_inserted_indices(Indices::U32(tiled.idx));
    let tiled = app.world_mut().resource_mut::<Assets<Mesh>>().add(tiled);
    let params = ShotParams { rect: Vec4::from(band.rect_at(0.0)), flags: Vec4::new(1.0, 0.0, 0.0, 0.0), tint: Vec4::ONE };
    let tiled_material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params, texture: material_texture.clone() });
    app.world_mut().spawn((Mesh3d(tiled), MeshMaterial3d(tiled_material), Transform::IDENTITY));
    let mut target = Image::new_target_texture(128, 128, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    app.world_mut().spawn((
        Camera3d::default(),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.finish();
    app.cleanup();
    for _ in 0..90 {
        app.update();
    }
    let capture = |app: &mut App| {
        let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
        let out = Arc::clone(&frames);
        app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| out.lock().unwrap().push(shot.image.clone()));
        for _ in 0..60 {
            app.update();
            if !frames.lock().unwrap().is_empty() {
                break;
            }
        }
        let frame = frames.lock().unwrap().first().cloned().expect("no capture");
        frame.try_into_dynamic().unwrap().to_rgba8()
    };
    // Game time (seconds) at the middle of each frame of the flipbook, whose first channel is a second long.
    for (k, t) in [0.125f32, 0.375, 0.625, 0.875].into_iter().enumerate() {
        app.world_mut().resource_mut::<Assets<StockShotMaterial>>().get_mut(&material).unwrap().params = params_at(t);
        for _ in 0..3 {
            app.update();
        }
        let rgba = capture(&mut app);
        let px = |x: u32, y: u32| {
            let p = rgba.get_pixel(x, y).0;
            [p[0], p[1], p[2]]
        };
        let (want, white, black) = (frame_colour[k], [255u8, 255, 255], [0u8, 0, 0]);
        let near = |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(g, w)| (i32::from(*g) - i32::from(w)).abs() <= 12);
        let check = |what: &str, x: u32, y: u32, want: [u8; 3]| {
            let got = px(x, y);
            assert!(near(got, want), "frame {k} (game time {t}): {what} at ({x}, {y}) is {got:?}, expected {want:?}");
        };
        // Billboard, a 24 px square at x 12..36, y 22..46: the marker at its top left (a quarter of a side, 6 px), nothing else white.
        check("billboard marker", 14, 24, white);
        check("billboard, marker's right", 20, 24, want);
        check("billboard, marker's below", 14, 30, want);
        check("billboard top right", 33, 24, want);
        check("billboard bottom left", 14, 43, want);
        check("billboard bottom right", 33, 43, want);
        check("billboard middle", 24, 34, want);
        for (x, y) in [(8, 34), (40, 34), (24, 18), (24, 50)] {
            check("outside the billboard", x, y, black);
        }
        // Ribbon, x 4..64 (the texture stretched once from the muzzle at the left to the end), rows 76..92, its + side below
        // (the cross product of the muzzle's and the end's directions from the eye points down): the marker at the muzzle's bottom.
        check("ribbon marker (muzzle end, + side)", 8, 90, white);
        check("ribbon, muzzle end, - side", 8, 79, want);
        check("ribbon, beside the marker", 24, 90, want);
        check("ribbon, far end, - side", 58, 79, want);
        check("ribbon, far end, + side", 58, 90, want);
        check("ribbon middle", 30, 84, want);
        check("beyond the ribbon's muzzle end", 1, 84, black);
        check("beyond the ribbon's far end", 68, 84, black);
        // Streak, x 79..119 with its head at the right, rows 12..36, its + side above: the marker at the head's top.
        let (red, green) = ([255u8, 0, 0], [0u8, 255, 0]);
        for (x, colour) in [(8, red), (24, green), (32, red), (56, green)] {
            check("tiled ribbon: the whole page across, from the rectangle's left edge", x, 104, colour);
        }
        check("streak marker (head, + side)", 115, 14, white);
        check("streak, head, - side", 115, 30, want);
        check("streak, tail, + side", 85, 14, want);
        check("streak, tail, - side", 85, 30, want);
        check("streak middle", 100, 24, want);
        check("beyond the streak's head", 123, 24, black);
        check("beyond the streak's tail", 75, 24, black);
    }
}

/// The debug guard runs in an ordinary stock-effect scene (#1418): a mesh without the vertex colour, drawn with the stock
/// shot material in the scene of the stock shots, fails the scene (debug builds and tests).
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "lacks")]
fn the_mesh_guard_runs_in_a_stock_effect_scene() {
    let mut app = Setup::new(ShotCfg::default()).app(Some(RenderProfile::Stock));
    app.add_plugins(AssetPlugin::default()).init_asset::<Mesh>().init_asset::<Image>().init_asset::<StockShotMaterial>();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 3]);
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let material = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: ShotParams::default(), texture: Handle::default() });
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), Visibility::Inherited));
    app.update();
}

// ---------------------------------------------------------------------------------------------
// Flown torpedoes (#1068): drawn where the view's shot row says
// ---------------------------------------------------------------------------------------------

/// A path that leaves the shooter sideways and comes back to the target: not the straight line.
fn bent(k: i64) -> (f64, f64) {
    let k = k as f64;
    (100.0 * (60.0 - k) / 60.0 * (k.min(10.0) / 10.0), 10.0 * k)
}

fn drawn(app: &mut App) -> Vec<Vec3> {
    shots(app).iter().filter_map(|s| if let Geom::Billboard { c } = s.geom { Some(c) } else { None }).collect()
}

#[test]
fn a_flown_torpedo_is_drawn_where_the_views_row_puts_it_not_on_the_line_to_its_target() {
    let setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 64, bent).fire(4, "w_torp", 2);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let (mut off_line, mut frames) = (0.0f32, 0);
    for _ in 0..60 {
        app.update();
        for s in shots(&mut app) {
            if let Geom::Billboard { c } = s.geom {
                frames += 1;
                // the straight line from the muzzle to the target's centre
                let dir = (Vec3::new(0.0, 0.0, -600.0) - s.muzzle).normalize();
                off_line = off_line.max((c - s.muzzle).cross(dir).length());
            }
        }
    }
    assert!(frames > 30, "drawn through the flight: {frames} frames");
    assert!(off_line > 40.0, "the path bends away from the straight line by {off_line}");
}

#[test]
fn a_flown_torpedo_the_sim_no_longer_holds_vanishes_with_no_hit_effect() {
    // The rows stop at tick 40 and no hit comes: the shot expired.
    let setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 40, bent).fire(4, "w_torp", 2);
    let mut app = setup.app(Some(RenderProfile::Stock));
    for i in 0..60 {
        app.update();
        if i >= 42 {
            assert!(shots(&mut app).is_empty(), "frame {i}: gone");
        }
    }
    assert!(app.world().resource::<super::super::stock_hull_hits::HullHitPoints>().0.is_empty(), "no hull hit spark for an expired shot");
}

/// Roots: an artillery round the ordnance defence takes leaves the view, and its drawing goes with it, short of the
/// place it was aimed at.
#[test]
fn an_artillery_round_shot_down_is_no_longer_drawn() {
    let mut setup = Setup::new(ShotCfg::default());
    setup.db = artillery_content();
    setup.at_place = true;
    let setup = setup.also_flown(4, 24, 1, |k| (0.0, 10.0 * k as f64)).fire_at_point(4, "w_art", 4);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut seen = 0;
    for i in 0..60 {
        app.update();
        let now = drawn(&mut app);
        seen += now.len();
        assert!(now.iter().all(|c| c.z > -260.0), "frame {i}: where the row is: {now:?}");
        if i >= 26 {
            assert!(shots(&mut app).is_empty(), "frame {i}: gone");
        }
    }
    assert!(seen > 10, "drawn while it flew: {seen}");
}

#[test]
fn a_flown_torpedo_whose_target_is_gone_flies_on_where_the_row_goes() {
    let mut setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 64, bent).fire(4, "w_torp", 2);
    setup.target_until = Some(20);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut after = Vec::new();
    for i in 0..60 {
        app.update();
        if i > 25 {
            after.extend(drawn(&mut app));
        }
    }
    assert!(after.len() > 20, "still drawn after the target went: {}", after.len());
    assert!(after.windows(2).all(|w| w[0].distance(w[1]) < 40.0), "a continuous flight");
}

#[test]
fn a_flown_torpedos_last_place_is_within_one_step_of_the_hull_node_its_spark_sits_on() {
    let setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 64, bent).fire(4, "w_torp", 2);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let node = Vec3::new(5.0, 0.0, 0.0);
    let mut last = None;
    for i in 0..80 {
        app.update();
        if i == 0 {
            model(&mut app, 2, &[("hull_a", node), ("hull_b", node)]);
        }
        if let Some(c) = drawn(&mut app).last() {
            last = Some(*c);
        }
    }
    // The target stands at (0, 0, -600) in render space; the shot's last row is one step (10) short of its centre.
    let aim = Vec3::new(0.0, 0.0, -600.0) + node;
    let last = last.expect("drawn");
    assert!(last.distance(aim) <= 12.0, "last drawn place {last} against the node {aim}");
}

#[test]
fn a_flown_torpedo_without_a_row_in_the_view_is_drawn_as_without_the_switch() {
    // The content has the switch on but the view has no rows: after the slack the old line is drawn.
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_torp", 2);
    setup.db = content_with(ShotCfg::default(), false, true);
    let mut app = setup.app(Some(RenderProfile::Stock));
    for _ in 0..20 {
        app.update();
    }
    let s = shots(&mut app);
    assert_eq!(s.len(), 1);
    assert!(matches!(s[0].geom, Geom::Billboard { .. }), "drawn along the line");
}

#[test]
fn a_hit_takes_the_torpedo_whose_row_is_gone_not_the_earliest_fired() {
    // Two torpedoes at one target: the first (shot 1) is slow, the second (shot 2) arrives first and hits at tick 50.
    fn slow(k: i64) -> (f64, f64) {
        (0.0, 5.0 * k as f64)
    }
    fn fast(k: i64) -> (f64, f64) {
        (0.0, 20.0 * k as f64)
    }
    let setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 120, slow).also_flown(6, 30, 2, fast).fire(4, "w_torp", 2).fire(6, "w_torp", 2).hit(31, "w_torp");
    let mut app = setup.app(Some(RenderProfile::Stock));
    for _ in 0..24 {
        app.update();
    }
    assert_eq!(shots(&mut app).len(), 2, "both in flight");
    for _ in 0..30 {
        app.update();
    }
    let left = shots(&mut app);
    assert_eq!(left.len(), 1, "the one that hit is gone");
    assert_eq!(left[0].fired, 4, "the slow, earlier torpedo flies on; the second one hit");
}

#[test]
fn a_flown_torpedo_ends_on_the_node_in_height_too_when_shooter_and_target_differ() {
    let mut setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 4, 64, bent).fire(4, "w_torp", 2);
    setup.target_y = 100;
    let mut app = setup.app(Some(RenderProfile::Stock));
    let node = Vec3::new(5.0, 0.0, 0.0);
    let mut last = None;
    for i in 0..80 {
        app.update();
        if i == 0 {
            model(&mut app, 2, &[("hull_a", node), ("hull_b", node)]);
        }
        if let Some(c) = drawn(&mut app).last() {
            last = Some(*c);
        }
    }
    let aim = Vec3::new(0.0, 100.0, -600.0) + node;
    let last = last.expect("drawn");
    assert!(last.distance(aim) <= 14.0, "last drawn place {last} against the node {aim}");
    assert!((last.y - 100.0).abs() < 4.0, "the height follows the target's: {}", last.y);
}

#[test]
fn a_flown_torpedo_waits_for_its_row_hidden_and_then_draws_from_the_row() {
    // The rows begin three ticks after the shot: until then it is not drawn (no jump from the old line).
    let setup = Setup::new(ShotCfg::default()).flight(ShotCfg::default(), 6, 64, bent).fire(4, "w_torp", 2);
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut seen = Vec::new();
    for _ in 0..12 {
        app.update();
        seen.push(shots(&mut app).iter().any(|s| s.geom != Geom::None));
    }
    let first = seen.iter().position(|d| *d).expect("drawn once bound");
    assert!(seen[..first].iter().all(|d| !d), "hidden before it binds");
    assert!(first >= 1);
}
#[test]
fn cannon_shift_avoids_the_previous_node_even_when_target_direction_changes() {
    let mut world = World::new();
    let a = world.spawn_empty().id();
    let b = world.spawn_empty().id();
    let c = world.spawn_empty().id();
    let points = [(a, Vec3::X), (b, Vec3::ZERO), (c, -Vec3::X)];
    let selected = |direction, previous| choose_cannon_muzzle(points.into_iter(), direction, previous).map(|(node, _)| node);
    assert_eq!(selected(Vec3::X * 100.0, None), Some(a));
    assert_eq!(selected(Vec3::X * 100.0, Some(a)), Some(b));
    assert_eq!(selected(Vec3::X * 100.0, Some(b)), Some(a));
    assert_eq!(selected(-Vec3::X * 100.0, Some(a)), Some(c), "the new target can be on the other side");
    assert_eq!(choose_cannon_muzzle([(a, Vec3::X)].into_iter(), Vec3::X, Some(a)), Some((a, Vec3::X)));
}

#[test]
fn authored_muzzle_flash_needs_module_sprite_and_node_but_the_shot_does_not() {
    for (enabled, node, sprite, expected) in [
        (true, true, "AlphaSpr", true),
        (true, true, "no_such_sprite", false),
        (true, false, "AlphaSpr", false),
        (false, true, "AlphaSpr", false),
    ] {
        let mut w = pulse();
        let text = format!(
            r#"muzzleFlashSprite = "{sprite}"
muzzleFlashSize = 6
muzzleFlashDuration = 0.4
muzzleFlashColor = "0 0.25 1"
"#
        );
        w.raw = Arc::new(sta_odf::resolve("fixture", &mut |_| Some(text.clone())).unwrap());
        let db = with_pulse(ShotCfg::default(), false, false, w);
        let rules = db.rules().clone().with_a2fo_muzzle_flashes(enabled);
        let hash = db.hash();
        let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_pulse", 1);
        setup.db = db.with_rules(rules);
        assert_eq!(setup.db.hash(), hash);
        let mut app = setup.app(Some(RenderProfile::Stock));
        let offset = Vec3::new(0.0, 5.0, -18.0);
        if node {
            model(&mut app, 1, &[("hp_pulse", offset)]);
        }
        let flashes = seen(&mut app, 8, FlareKind::Muzzle);
        assert_eq!(shots(&mut app).len(), 1);
        assert_eq!(flashes.len(), usize::from(expected), "{enabled} {node} {sprite}");
        if let Some(f) = flashes.first() {
            assert_eq!(f.sprite, "alphaspr");
            assert_eq!(f.half, 6.0);
            assert_eq!(f.colour, Vec3::new(0.0, 0.25, 1.0));
            assert_eq!(f.life, 0.4 * TICK_HZ as f32);
            assert_eq!(f.at.y, offset.y);
            assert!(f.shown);
            assert!(matches!(f.anchor, stock_flares::Anchor::Node(Some(_))));
            for _ in 0..16 {
                app.update();
            }
            assert!(of_kind(&flares(&mut app), FlareKind::Muzzle).is_empty());
        }
    }
}

/// The flight rotation keeps the heading at a vertical pitch, matches a look-at with world up
/// below it, and banks about the nose.
#[test]
fn the_flight_rotation_keeps_the_heading_at_a_vertical_pitch() {
    use crate::render::units::flight_rotation;
    for h in [[0.0, 1.0], [1.0, 0.0], [-0.6, -0.8]] {
        for pitch in [0.0f32, 0.5, -1.2] {
            let (sin, cos) = pitch.sin_cos();
            let look = Transform::IDENTITY.looking_to(Vec3::new(h[0] * cos, sin, -h[1] * cos), Vec3::Y).rotation;
            let q = flight_rotation(h, [pitch, 0.0]);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!((q * axis - look * axis).length() < 1e-4, "{h:?} {pitch} {axis}");
            }
        }
        for pitch in [std::f32::consts::FRAC_PI_2, -std::f32::consts::FRAC_PI_2] {
            let q = flight_rotation(h, [pitch, 0.3]);
            assert!((q * Vec3::NEG_Z - Vec3::Y * pitch.signum()).length() < 1e-4, "{h:?}: nose straight up or down");
            // The craft's top (up at level flight) points along the heading's back or front.
            let top = flight_rotation(h, [pitch, 0.0]) * Vec3::Y;
            let along = Vec3::new(h[0], 0.0, -h[1]) * -pitch.signum();
            assert!((top - along).length() < 1e-4, "{h:?} {pitch}: heading kept, {top}");
        }
    }
    let banked = flight_rotation([0.0, 1.0], [0.0, 0.4]);
    assert!((banked * Vec3::NEG_Z - Vec3::NEG_Z).length() < 1e-5, "the bank turns about the nose");
}

/// A posed sprite on its own clock (a build spark) shows its own flipbook frame, carried in its vertices, in a batch of
/// its own; one on the shared clock keeps the sprite's batch and the unit square.
#[test]
fn a_posed_sprite_on_its_own_clock_carries_its_own_frame() {
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\natlas tex_atlas 0 0 32 32 @anim=flip4\n@animation flip4\noffset 4 1.0 step\n@auto=square\n@keyframes\n");
    let db = ContentBuilder::default().weapon(weapon("w_atlas", "phaser", WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("atlas") })).build().unwrap();
    let sprites = ShotSprites::build(&table, &db);
    let sprite = sprites.get("atlas").unwrap().clone();
    let pose = |anim| PoseSprite { sprite: "atlas".into(), at: Vec3::ZERO, half: 2.0, colour: Vec3::ONE, anim };
    let poses = [pose(Some(0.0)), pose(Some(0.5)), pose(None)];
    let geo = lay_out(std::iter::empty(), std::iter::empty(), poses.iter(), &sprites, Vec3::Z * 100.0, Vec3::X, Vec3::Y);
    assert_eq!(geo["atlas"].uv[..4], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let own = &geo[&own_clock_key("atlas")];
    assert_eq!(own.idx.len(), 12);
    for (quad, t) in [(0, 0.0), (1, 0.5)] {
        let [u, v, w, h] = sprite.rect_at(t);
        assert_eq!(own.uv[quad * 4], [u, v]);
        assert_eq!(own.uv[quad * 4 + 2], [u + w, v + h]);
    }
    assert_ne!(own.uv[0], own.uv[4], "two sparks born apart show different frames");
}

/// A Fleet Operations hook torpedo (#2214): invented names.
fn uni_torpedo(odf: &str, geometry: Option<&str>, sprite: Option<&str>) -> WeaponDef {
    let look = ShotLook { sprite: sprite.map(str::to_owned), geometry: geometry.map(str::to_owned), radius: Some(4.0), ..default() };
    weapon(odf, UNI_TORPEDO_CLASS, WeaponKind::Projectile, look)
}

const HOOK_PROFILES: [sta_content::Profile; 3] = [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

/// #2214: under the Fleet Operations hooks a torpedo of the hooks' class without a sprite of the table is drawn as its
/// own `shotGeometry` model, so two such torpedoes with different models draw differently; without the hooks the class
/// keeps today's drawing. Before: no stock drawing for the class in any game (one class-coloured bolt for all).
#[test]
fn a_hook_torpedo_without_a_sprite_is_drawn_as_its_own_model_under_every_fleet_operations_hook() {
    let t = table();
    let (a, b) = (uni_torpedo("w_uni_a", Some("Wuni_A.SOD"), None), uni_torpedo("w_uni_b", Some("wuni_b.sod"), None));
    for profile in HOOK_PROFILES {
        let spec = |d: &WeaponDef| stock_spec_in(RenderProfile::Stock, profile, d, &t);
        let (sa, sb) = (spec(&a).expect("a model shot"), spec(&b).expect("a model shot"));
        assert_eq!((sa.path, sa.model.as_deref()), (ShotPath::Model, Some("wuni_a")), "{profile:?}");
        assert_eq!((sb.path, sb.model.as_deref()), (ShotPath::Model, Some("wuni_b")), "{profile:?}");
        // The Remaster look draws by class, as it always did.
        assert_eq!(stock_spec_in(RenderProfile::Refit, profile, &a, &t), None, "{profile:?}");
    }
    for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic, sta_content::Profile::Native] {
        assert_eq!(stock_spec_in(RenderProfile::Stock, profile, &a, &t), None, "{profile:?}: no hooks, no such class");
        assert_eq!(hook_spec(profile, &a, &t), None, "{profile:?}");
    }
}

/// #2214: the hooks draw the torpedo's sprite when its `Sprite` names an entry of the table (white, half size
/// `Radius`), its model only when it does not, and nothing when it has neither. Invented names.
#[test]
fn a_hook_torpedo_takes_its_sprite_over_its_model_and_draws_nothing_without_either() {
    let t = table();
    for profile in HOOK_PROFILES {
        let spec = |d: &WeaponDef| stock_spec_in(RenderProfile::Stock, profile, d, &t);
        let sprite = spec(&uni_torpedo("w", Some("wuni_a.sod"), Some("TorpSpr"))).expect("a sprite shot");
        assert_eq!((sprite.path, sprite.sprite.as_str(), sprite.radius, sprite.model), (ShotPath::Sprite, "TorpSpr", 4.0, None), "{profile:?}");
        // A sprite name the table lacks counts as none.
        let model = spec(&uni_torpedo("w", Some("wuni_a.sod"), Some("nosuchsprite"))).expect("a model shot");
        assert_eq!((model.path, model.model.as_deref()), (ShotPath::Model, Some("wuni_a")), "{profile:?}");
        let nothing = spec(&uni_torpedo("w", None, None)).expect("a shot that draws nothing");
        assert_eq!((nothing.path, nothing.model), (ShotPath::Model, None), "{profile:?}");
        // A sprite whose material is not additive is still the hooks' drawing (with its own blend, `lay_out`).
        let blended = spec(&uni_torpedo("w", Some("wuni_a.sod"), Some("alphaspr"))).expect("a sprite shot");
        assert_eq!((blended.path, blended.sprite.as_str()), (ShotPath::Sprite, "alphaspr"), "{profile:?}");
        // The engine's own torpedo class draws its sprite and never its model, also under the hooks.
        let photon = WeaponDef { look: ShotLook { geometry: Some("wuni_a.sod".into()), ..torpedo().look }, ..torpedo() };
        assert_eq!(spec(&photon).map(|s| (s.path, s.model)), Some((ShotPath::Sprite, None)), "{profile:?}");
    }
}

#[test]
fn a_model_faces_its_flight() {
    for dir in [Vec3::NEG_Z, Vec3::X, Vec3::new(1.0, 0.5, -2.0)] {
        let r = model_facing(dir, Quat::IDENTITY);
        assert!((r * Vec3::NEG_Z).distance(dir.normalize()) < 1e-5, "{dir:?}: the model's front (-z) runs along the flight");
    }
    assert_eq!(model_facing(Vec3::ZERO, Quat::from_rotation_y(1.0)), Quat::from_rotation_y(1.0), "no flight: as it was");
}

fn uni_db(profile: sta_content::Profile) -> ContentDb {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_uni"), node: "hp_uni".into(), arc: None }];
    ContentBuilder::default()
        .profile(profile)
        .weapon(uni_torpedo("w_uni", Some("Wuni_A.SOD"), None))
        .unit(ship)
        .unit(UnitDef::new("t_target", "cruiser"))
        .build()
        .unwrap()
}

/// #2214: a fired hook torpedo flies as a stock shot carrying its model, placed at the shot and facing its flight while
/// it flies; without the hooks it is not a stock shot. Invented content.
#[test]
fn a_fired_hook_torpedo_carries_its_model_along_its_flight() {
    for profile in [sta_content::Profile::Fo4, sta_content::Profile::Sta2Classic] {
        let setup = Setup { db: uni_db(profile), events: vec![(4, "w_uni", 0, 2)], ..Setup::new(ShotCfg::default()) };
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut posed = 0;
        for _ in 0..12 {
            app.update();
            let mut q = app.world_mut().query::<(&StockShot, &super::super::a1::OrdnanceModel, &Transform, &Visibility)>();
            for (s, m, tf, vis) in q.iter(app.world()) {
                assert_eq!((s.path, m.name.as_str(), m.field), (ShotPath::Model, "wuni_a", None), "{profile:?}");
                if let Geom::Model { c, dir } = s.geom {
                    assert_eq!((tf.translation, *vis), (c, Visibility::Inherited), "{profile:?}");
                    assert!((tf.rotation * Vec3::NEG_Z).distance(dir.normalize()) < 1e-4, "{profile:?}: faces its flight");
                    posed += 1;
                } else {
                    assert_eq!(*vis, Visibility::Hidden, "{profile:?}");
                }
            }
        }
        if profile.has_fo_hook() {
            assert!(posed > 0, "{profile:?}: the model was never placed");
        } else {
            assert_eq!(posed, 0, "{profile:?}");
            assert!(shots(&mut app).is_empty(), "{profile:?}: no stock shot without the hooks");
        }
    }
}

/// #2214: a hook torpedo whose ordnance leaves `Radius` out takes the engine's ordnance default for its sprite; one
/// of no size shows nothing. Before: it fell back to the bolt.
#[test]
fn a_hook_torpedo_sprite_without_radius_takes_the_engine_default() {
    let t = table();
    for profile in HOOK_PROFILES {
        let mut d = uni_torpedo("w", None, Some("torpspr"));
        d.look.radius = None;
        let spec = stock_spec_in(RenderProfile::Stock, profile, &d, &t).expect("a sprite shot");
        assert_eq!((spec.path, spec.radius), (ShotPath::Sprite, UNI_TORPEDO_DEFAULT_RADIUS), "{profile:?}");
        d.look.radius = Some(0.0);
        let spec = stock_spec_in(RenderProfile::Stock, profile, &d, &t).expect("a shot that draws nothing");
        assert_eq!((spec.path, spec.model), (ShotPath::Model, None), "{profile:?}");
    }
}

/// Leaving the match drops every stock shot and its model: none outlives its match into the next one.
#[test]
fn leaving_the_match_drops_the_shots_and_their_models() {
    let setup = Setup { db: uni_db(sta_content::Profile::Fo4), events: vec![(4, "w_uni", 0, 2)], ..Setup::new(ShotCfg::default()) };
    let mut app = setup.app(Some(RenderProfile::Stock));
    let models = |app: &mut App| app.world_mut().query_filtered::<Entity, With<super::super::a1::OrdnanceModel>>().iter(app.world()).count();
    for _ in 0..8 {
        app.update();
    }
    assert!(models(&mut app) > 0, "the torpedo is in flight");
    app.world_mut().run_schedule(OnExit(crate::app::AppState::InGame));
    assert_eq!(models(&mut app), 0);
    assert!(shots(&mut app).is_empty());
}

/// Content for the Fleet Operations beam explosion: the phaser lands at its end (thirty ticks), its ordnance names an
/// authored hull explosion (`explosionHit`) and has the hooks' impact particle duration.
fn hooked_content() -> ContentDb {
    let mut phaser = phaser();
    phaser.duration = 30;
    phaser.hull_impact = Some("t_boom".into());
    phaser.look.impact_duration = Some(0.5);
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_phaser"), node: "hp_phaser".into(), arc: None }];
    let mut features = sta_content::Features::default();
    features.beam_damage_at_end = true;
    let boom = sta_content::ExplosionDef {
        name: "t_boom".into(),
        class: "fireballexplode".into(),
        sound: Some("t_boom.wav".into()),
        model: Some("t_boom_model".into()),
        length: Some(Fixed::from_int(10)),
        shockwave: None,
        shockwave_delay: None,
        shockwave_minimum: None,
        rumble: None,
    };
    ContentBuilder::default()
        .features(features)
        .weapon(phaser)
        .unit(ship)
        .unit(UnitDef::new("t_target", "cruiser"))
        .unit(UnitDef::new("t_planet", "planet"))
        .build()
        .unwrap()
        .with_explosions(sta_content::ExplosionTable::from_parts([boom], [], sta_content::ChunkCfg::default()))
}

#[derive(Resource, Default)]
struct BuiltSeen(Vec<super::super::stock_explosions::BeamImpactBuilt>);

fn record_built(mut built: MessageReader<super::super::stock_explosions::BeamImpactBuilt>, mut seen: ResMut<BuiltSeen>) {
    seen.0.extend(built.read().copied());
}

/// The explosions built on unit 2 (their birth ticks) and the `BeamImpactBuilt` messages, over 70 frames of a phaser
/// fired at tick 4 that lands at tick 34 (its `Hit`), with the app's impacts and explosions plugins.
fn hooked_run(shields: bool, shields_until: Option<u64>, target: &'static str) -> (Vec<u64>, Vec<super::super::stock_explosions::BeamImpactBuilt>) {
    let mut setup = Setup::new(ShotCfg::default()).fire(4, "w_phaser", 0).hit(34, "w_phaser").held(4, 34);
    setup.db = hooked_content();
    setup.shields = shields;
    setup.shields_until = shields_until;
    setup.target_def = target;
    let mut app = setup.app(Some(RenderProfile::Stock));
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<crate::render::fx::quad::FxQuadMaterial>>()
        .init_resource::<Assets<crate::render::fx::shield::ShieldMaterial>>()
        .init_resource::<Assets<crate::render::fx::fire::FireMaterial>>()
        .add_plugins(super::super::impacts::ImpactFxPlugin)
        .init_resource::<BuiltSeen>()
        .add_systems(Update, record_built);
    configure_sets(&mut app);
    let mut born = std::collections::BTreeSet::new();
    for _ in 0..70 {
        app.update();
        let mut q = app.world_mut().query::<&super::super::stock_explosions::StockExplosion>();
        born.extend(q.iter(app.world()).filter(|e| e.unit == EntityId(2)).map(|e| e.born as u64));
    }
    let built = std::mem::take(&mut app.world_mut().resource_mut::<BuiltSeen>().0);
    (born.into_iter().collect(), built)
}

#[test]
fn a_hooked_beam_builds_its_hull_explosion_once_after_the_shields_drop_and_none_at_its_hit() {
    // Shields up until tick 20, the beam held from 4 to its hit at 34: one explosion, built after the drop and before
    // the hit, with one message for its sound at the place it was built; the hit itself builds none.
    let (born, built) = hooked_run(true, Some(20), "t_target");
    assert_eq!(born.len(), 1, "explosions born at {born:?}");
    assert!((20..34).contains(&born[0]), "born at {}", born[0]);
    assert_eq!(built.len(), 1);
    assert_eq!(built[0].target, EntityId(2));
    // The explosion goes on the target, 600 ahead (map space).
    assert!((built[0].at.z.to_f32() - 600.0).abs() < 50.0, "sound at {:?}", built[0].at);
    // Shields up the whole time: none, at the hit neither.
    let (born, built) = hooked_run(true, None, "t_target");
    assert!(born.is_empty() && built.is_empty(), "{born:?}");
    // A planet: never.
    let (born, built) = hooked_run(false, None, "t_planet");
    assert!(born.is_empty() && built.is_empty(), "{born:?}");
    // Shields down from the start: one, on arrival, well before the hit.
    let (born, built) = hooked_run(false, None, "t_target");
    assert_eq!((born.len(), built.len()), (1, 1), "{born:?}");
    assert!(born[0] < 20, "born at {}", born[0]);
}

/// #2334: the Armada II family draws each special-weapon ordnance class from its `Sprite` as the engine does: which
/// path, which timeline, which colour and which ends; Armada I and Native keep today's drawing. Invented sprites.
#[test]
fn special_weapon_ordnance_takes_its_own_drawing_in_the_armada_two_family() {
    use sta_content::Profile;
    use BeamTimeline::*;
    let family = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
    type Case = (&'static str, ShotPath, Option<BeamTimeline>, ShotColour, bool, bool, bool);
    let cases: [Case; 16] = [
        // class, path, ribbon timeline, colour, fixed end, no shield in the way, end on the target's shield shape
        ("remodulation", ShotPath::Ribbon, Some(Phaser), ShotColour::Sprite, false, false, false),
        ("psychonicblast", ShotPath::Ribbon, Some(Phaser), ShotColour::Sprite, false, false, false),
        ("utribeam", ShotPath::Ribbon, Some(Constant), ShotColour::Sprite, true, false, false),
        ("pdlbeam", ShotPath::Ribbon, Some(Constant), ShotColour::Sprite, true, false, false),
        ("colonybm", ShotPath::Ribbon, Some(Constant), ShotColour::Sprite, false, false, false),
        ("psidisrupt", ShotPath::Ribbon, Some(Constant), ShotColour::Sprite, false, true, false),
        ("cvoyantlink", ShotPath::Ribbon, Some(Constant), ShotColour::Sprite, false, true, false),
        ("accelcannon", ShotPath::Ribbon, Some(Toggled), ShotColour::Sprite, false, false, false),
        ("esconverter", ShotPath::Ribbon, Some(Toggled), ShotColour::TargetShields, false, false, true),
        ("shieldinv", ShotPath::Ribbon, Some(Toggled), ShotColour::OwnerShields, false, false, true),
        ("rfield", ShotPath::Streak, None, ShotColour::Sprite, false, false, false),
        ("ionstorm_tp", ShotPath::Streak, None, ShotColour::Sprite, false, false, false),
        ("nebulaflux", ShotPath::Streak, None, ShotColour::Sprite, false, false, false),
        ("override", ShotPath::Sprite, None, ShotColour::Sprite, false, false, false),
        // Already drawn by the common table: no special look of its own.
        ("phaser", ShotPath::Ribbon, None, ShotColour::Sprite, false, false, false),
        ("photontorpedo", ShotPath::Sprite, None, ShotColour::Sprite, false, false, false),
    ];
    for (class, path, timeline, colour, fixed, skips, own) in cases {
        for profile in family {
            assert_eq!(class_path_in(profile, class), Some(path), "{class} {profile:?}");
            let look = special_look(profile, class);
            if class_path(class).is_some() {
                assert_eq!(look, None, "{class}");
                continue;
            }
            let look = look.unwrap_or_else(|| panic!("{class} {profile:?}"));
            assert_eq!(look.path, path, "{class}");
            if let Some(t) = timeline {
                assert_eq!(look.timeline, t, "{class}");
            }
            assert_eq!((look.colour, look.fixed_end, look.skips_shield, look.shield_beam.is_some()), (colour, fixed, skips, own), "{class}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(special_look(profile, class), None, "{class} {profile:?}");
            assert_eq!(class_path_in(profile, class), class_path(class), "{class} {profile:?}");
        }
    }
    for class in ["tractor_bm", "holding_bm", "minebm", "clairvoyance", "fedrepairteam", "somethingnew"] {
        assert_eq!(special_look(Profile::Fo4, class), None, "{class}");
    }
}

/// #2334: a special ribbon's sizes and times: `Radius` its full width; on the phaser's timeline `lifeSpan` with its
/// grow and retract fraction, for `lifeSpan` with no grow or retract, and toggled with no `lifeSpan` needed. A pulse
/// streak takes `Length`, the override shot `Radius` as its half size. Invented values.
#[test]
fn special_weapon_ordnance_reads_its_size_and_time_keys_by_timeline() {
    use sta_content::Profile;
    let t = table();
    let spec = |class: &str, kind, look: ShotLook| stock_spec_in(RenderProfile::Stock, Profile::Fo4, &weapon("w", class, kind, look), &t);
    let timed = ShotLook { life_span: Some(3.0), travel_time_fraction: Some(0.25), radius: Some(7.0), ..look("beamspr") };
    let remod = spec("remodulation", WeaponKind::Projectile, timed.clone()).unwrap();
    assert_eq!((remod.path, remod.radius, remod.life, remod.travel), (ShotPath::Ribbon, 7.0, 3.0, 0.25));
    let ultritium = spec("utribeam", WeaponKind::Projectile, timed.clone()).unwrap();
    assert_eq!((ultritium.path, ultritium.radius, ultritium.life, ultritium.travel), (ShotPath::Ribbon, 7.0, 3.0, 0.0));
    assert_eq!(spec("utribeam", WeaponKind::Projectile, ShotLook { life_span: None, ..timed.clone() }), None, "a beam for its life needs one");
    let converter = spec("esconverter", WeaponKind::Projectile, ShotLook { life_span: None, ..timed.clone() }).unwrap();
    assert_eq!((converter.path, converter.radius, converter.life, converter.travel), (ShotPath::Ribbon, 7.0, 0.0, 0.0));
    let storm = spec("ionstorm_tp", WeaponKind::Projectile, ShotLook { length: Some(12.0), ..look("pulsespr") }).unwrap();
    assert_eq!((storm.path, storm.radius, storm.length), (ShotPath::Streak, 4.0, 12.0));
    let override_shot = spec("override", WeaponKind::Projectile, look("torpspr")).unwrap();
    assert_eq!((override_shot.path, override_shot.radius), (ShotPath::Sprite, 4.0));
    // The Remaster look and a sprite the table lacks or does not add keep today's drawing.
    assert_eq!(stock_spec_in(RenderProfile::Refit, Profile::Fo4, &weapon("w", "utribeam", WeaponKind::Projectile, timed.clone()), &t), None);
    assert_eq!(spec("utribeam", WeaponKind::Projectile, ShotLook { sprite: Some("alphaspr".into()), ..timed }), None);
}

/// #2334: the energy-shield converter and shield inversion colour their ribbon (1 - s, s, 0) from a shield fraction:
/// green at full shields, red at none; a pool whose maximum is below a hundredth counts as empty.
#[test]
fn a_shield_coloured_ribbon_runs_from_green_to_red_with_the_shield_fraction() {
    assert_eq!(shield_colour(1.0), Vec3::new(0.0, 1.0, 0.0));
    assert_eq!(shield_colour(0.0), Vec3::new(1.0, 0.0, 0.0));
    assert_eq!(shield_colour(0.25), Vec3::new(0.75, 0.25, 0.0));
    assert_eq!(shield_colour(2.0), Vec3::new(0.0, 1.0, 0.0));
    let pool = |now: f32, max: f32| [[now, max]; 4];
    assert_eq!(shield_fraction_of(&pool(50.0, 200.0)), 0.25);
    assert_eq!(shield_fraction_of(&pool(0.001, 0.002)), 0.0);
    assert_eq!(shield_fraction_of(&[[10.0, 10.0], [0.0, 10.0], [0.0, 10.0], [10.0, 10.0]]), 0.5);
}


/// #2334: a toggled ribbon is drawn at most for its weapon's duration where it has one, else for as long as its
/// special runs (a sustained one) or its `lifeSpan`; every other ribbon for its `lifeSpan`.
#[test]
fn a_toggled_ribbon_is_capped_by_its_weapons_duration() {
    let hz = TICK_HZ as f32;
    assert_eq!(ribbon_life(BeamTimeline::Toggled, true, 90, 2.0), 90.0, "capped: a channel recast on the same slot cannot keep it");
    assert_eq!(ribbon_life(BeamTimeline::Toggled, true, 0, 2.0), f32::MAX);
    assert_eq!(ribbon_life(BeamTimeline::Toggled, false, 0, 2.0), 2.0 * hz);
    assert_eq!(ribbon_life(BeamTimeline::Constant, true, 90, 2.0), 2.0 * hz);
    assert_eq!(ribbon_life(BeamTimeline::Phaser, false, 0, 1.0), hz);
}

/// Content of game `profile` with an invented shield beam of ordnance class `class` (a toggled, sustained special) on
/// the shooter's first hardpoint.
fn shield_beam_db(profile: sta_content::Profile, class: &str, edit: impl Fn(&mut WeaponDef)) -> ContentDb {
    let mut conv = weapon("w_conv", class, WeaponKind::Beam, ShotLook { life_span: Some(1.0), ..look("beamspr") });
    conv.a2_special = Some(sta_content::A2SpecialDef {
        target: sta_content::A2Target::Entity,
        effect: sta_content::A2Effect::ShieldProjector(Fixed::ZERO),
        duration: 0,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    edit(&mut conv);
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_conv"), node: "hp_conv".into(), arc: None }];
    ContentBuilder::default()
        .profile(profile)
        .weapon(conv)
        .unit(ship)
        .unit(UnitDef::new("t_target", "cruiser"))
        .build()
        .unwrap()
}

fn converter_db() -> ContentDb {
    shield_beam_db(sta_content::Profile::Fo4, "esconverter", |_| ())
}

/// The converter ribbon's colour and presence per frame: (tick, colour) while it is drawn.
fn converter_run(setup: Setup) -> Vec<(u64, Vec3)> {
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut seen = Vec::new();
    for _ in 0..70 {
        app.update();
        let tick = app.world().resource::<AnimClock>().tick();
        seen.extend(shots(&mut app).iter().map(|s| (tick, s.colour)));
    }
    seen
}

/// #2334: a toggled special ribbon stands while its special runs and ends the moment it stops or its shooter is
/// gone; the energy-shield converter's colour follows its target's shield fraction (green at full, red at none).
#[test]
fn a_toggled_ribbon_follows_its_special_and_its_targets_shields() {
    let base = || Setup { db: converter_db(), events: vec![(4, "w_conv", 0, 2)], special: Some((4, 40)), shields: true, shields_until: Some(20), ..Setup::new(ShotCfg::default()) };
    let seen = converter_run(base());
    assert!(seen.iter().any(|(t, c)| *t < 20 && *c == Vec3::new(0.0, 1.0, 0.0)), "green while the shields are full: {seen:?}");
    assert!(seen.iter().any(|(t, c)| (24..38).contains(t) && *c == Vec3::new(1.0, 0.0, 0.0)), "red once they are gone: {seen:?}");
    assert!(seen.iter().all(|(t, _)| *t <= 41), "ends with its special: {seen:?}");
    assert!(seen.iter().any(|(t, _)| *t >= 36), "stands past its lifeSpan while the special runs: {seen:?}");
    let gone = converter_run(Setup { shooter_until: Some(25), special: Some((4, 70)), ..base() });
    assert!(!gone.is_empty() && gone.iter().all(|(t, _)| *t <= 26), "ends with its shooter: {gone:?}");
}

/// The shield effects of a shield beam fired at tick 4 whose special runs until tick 60: `(craft, model)` of each, and
/// the ticks it was there.
fn standing_effects(db: ContentDb) -> BTreeMap<(u32, Option<String>), Vec<u64>> {
    let setup = Setup { db, events: vec![(4, "w_conv", 0, 2)], special: Some((4, 60)), shields: true, ..Setup::new(ShotCfg::default()) };
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut seen: BTreeMap<(u32, Option<String>), Vec<u64>> = BTreeMap::new();
    for _ in 0..80 {
        app.update();
        let tick = app.world().resource::<AnimClock>().tick();
        for cap in app.world_mut().query::<&stock_shield_hits::ShieldCap>().iter(app.world()) {
            seen.entry((cap.target.0, cap.model.clone())).or_default().push(tick);
        }
    }
    seen
}

/// Read from the executables, static: the converter keeps the add effect on its target; shield inversion the sub effect
/// on its target and the add effect on its owner. Each stands as long as the beam, far past a hit's time.
#[test]
fn a_shield_beam_keeps_a_shield_effect_at_its_ends_for_as_long_as_it_stands() {
    use sta_content::Profile::*;
    for (profile, add, sub) in [(Sta2Classic, "wshldadd", "wshldsub"), (Fo3, "shield_add", "shield_sub"), (FleetOps4, "shield_add", "shield_sub"), (Fo4, "shield_add", "shield_sub")] {
        for (class, expected) in [("esconverter", vec![(2, Some(add.to_owned()))]), ("shieldinv", vec![(1, Some(add.to_owned())), (2, Some(sub.to_owned()))])] {
            let seen = standing_effects(shield_beam_db(profile, class, |_| ()));
            assert_eq!(seen.keys().cloned().collect::<Vec<_>>(), expected, "{profile:?} {class}");
            for (key, ticks) in seen {
                assert!(ticks[0] <= 6 && (58..=62).contains(ticks.last().unwrap()), "{profile:?} {class} {key:?}: {ticks:?}");
                assert!(ticks.windows(2).all(|t| t[1] - t[0] <= 2), "{profile:?} {class} {key:?}: without a gap");
                assert!(ticks.len() as u64 <= ticks.last().unwrap() - ticks[0] + 3, "{profile:?} {class} {key:?}: only one");
            }
        }
    }
    for profile in [Native, Sta1Classic] {
        assert!(standing_effects(shield_beam_db(profile, "shieldinv", |_| ())).is_empty(), "{profile:?}");
    }
}

/// In Roots damage on shield inversion's ordnance makes the effect at its target the plain hit, and `ignoreShield`
/// leaves the converter without one; its beam ends on the shield shape all the same.
#[test]
fn roots_ordnance_keys_change_the_standing_effects() {
    let roots = sta_content::Profile::Fo4;
    let hurting = standing_effects(shield_beam_db(roots, "shieldinv", |w| w.damage = Fixed::from_int(1)));
    assert_eq!(hurting.into_keys().collect::<Vec<_>>(), [(1, Some("shield_add".to_owned())), (2, None)]);
    let ignoring = || shield_beam_db(roots, "esconverter", |w| w.base.ignore_shield = Some(true));
    assert!(standing_effects(ignoring()).is_empty());
    let end = |db: ContentDb, shields: bool| {
        let mut app = Setup { db, events: vec![(4, "w_conv", 0, 2)], special: Some((4, 60)), shields, ..Setup::new(ShotCfg::default()) }.app(Some(RenderProfile::Stock));
        (0..20).for_each(|_| app.update());
        shots(&mut app)[0].last_end
    };
    let on_shape = end(converter_db(), true);
    assert!(on_shape.distance(Vec3::new(0.0, 0.0, -600.0)) > 1.0, "{on_shape}");
    assert!(end(ignoring(), true).distance(on_shape) < 1e-3, "ignoreShield does not move the beam's end");
    assert!(end(converter_db(), false).distance(on_shape) < 1e-3, "nor do shields that are down");
}

/// Read from the executable, static: fired from inside the target's shield shape, both shield beams run on to the
/// target's centre.
#[test]
fn a_shield_beam_from_inside_the_shield_shape_ends_at_the_targets_centre() {
    for class in ["esconverter", "shieldinv"] {
        let db = shield_beam_db(sta_content::Profile::Fo4, class, |_| ());
        let setup = Setup { db, events: vec![(4, "w_conv", 0, 2)], special: Some((4, 60)), shields: true, target_z: 5, ..Setup::new(ShotCfg::default()) };
        let mut app = setup.app(Some(RenderProfile::Stock));
        (0..12).for_each(|_| app.update());
        let end = shots(&mut app)[0].last_end;
        assert!(end.distance(Vec3::new(0.0, 0.0, -5.0)) < 1e-2, "{class}: {end}");
    }
}

/// The target's effect faces the firing hardpoint; the owner's the target's centre, where the line back enters
/// the owner's shield shape.
#[test]
fn the_standing_effects_face_each_other_along_the_beam() {
    let at = |centre: Vec3| Body { heading: Vec3::X, radius: 10.0, ..Body::point(centre) };
    let (owner, target) = (at(Vec3::ZERO), at(Vec3::new(0.0, 0.0, -100.0)));
    let mut beam = authored_shot(ShotPath::Ribbon, Geom::None, 1.0, "beamspr");
    beam.origin = Vec3::ZERO;
    beam.last_body = Some(target.clone());
    let world = |beam: &StockShot, end, body: &Body| {
        let (_, rot, axes) = body.shield_frame();
        (rot * (beam.standing_dir(end, body).unwrap() * axes)).normalize()
    };
    assert!((world(&beam, BeamEnd::Target, &target) - Vec3::Z).length() < 1e-4);
    assert!((world(&beam, BeamEnd::Owner, &owner) - Vec3::NEG_Z).length() < 1e-4);
    // Two shapes that overlap: the beam's end lies inside the owner's shape, the target's centre does not, and the
    // owner still has its effect.
    let (owner_reach, target_reach) = (
        shield_entry(Vec3::new(0.0, 0.0, -100.0), Vec3::ZERO, &owner).unwrap().length(),
        shield_entry(Vec3::ZERO, target.centre, &target).unwrap().distance(target.centre),
    );
    let near = at(Vec3::new(0.0, 0.0, -(owner_reach + 0.5 * target_reach)));
    beam.last_body = Some(near.clone());
    beam.last_end = shield_beam_end(Vec3::new(0.0, 0.0, -0.1 * owner_reach), &near);
    assert!(beam.last_end.length() < owner_reach, "the end is inside the owner's shape");
    assert!(beam.standing_dir(BeamEnd::Owner, &owner).is_some());
    // From inside the shape, or past it, there is no crossing.
    assert_eq!(shield_entry(target.centre, Vec3::ZERO, &target), None);
    assert_eq!(shield_entry(Vec3::new(500.0, 0.0, 0.0), Vec3::new(500.0, 0.0, -200.0), &target), None);
}

/// #2333: a tractor model beam (`tractor_bm`) ends on the target hardpoint its weapon picked (falling back to the
/// target's centre when the model has none); the other model beams (`holding_bm`) stay on the target's centre.
#[test]
fn tractor_beam_model_ends_on_target_hardpoint_and_holding_beam_on_centre() {
    let beam_def = |odf: &str, class: &str| {
        let mut w = weapon(odf, class, WeaponKind::Beam, ShotLook { life_span: Some(1.0), geometry: Some("t_beam.sod".into()), ..ShotLook::default() });
        w.duration = 20;
        w.shot_scale = Some(sta_content::def::ShotScale { radius: Fixed::from_int(2), length: Fixed::from_int(5) });
        w
    };
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![
        Hardpoint { weapon: DefRef::new("w_trac"), node: "hp_trac".into(), arc: None },
        Hardpoint { weapon: DefRef::new("w_hold"), node: "hp_hold".into(), arc: None },
    ];
    let mut target = UnitDef::new("t_target", "cruiser");
    target.stats.system_target_hardpoints[0] = vec!["hull_a".into(), "hull_b".into()];
    target.casualty.system_hit_percent[0] = Fixed::from_int(100);
    target.system_hit_points[0] = Fixed::from_int(100);
    let db = ContentBuilder::default()
        .profile(sta_content::Profile::Fo4)
        .weapon(beam_def("w_trac", "tractor_bm"))
        .weapon(beam_def("w_hold", "holding_bm"))
        .unit(ship)
        .unit(target)
        .build()
        .unwrap();

    let offset = Vec3::new(7.0, 3.0, -2.0);
    let run_beam = |w_name: &'static str, hp: u8, with_nodes: bool| {
        let mut setup = Setup { db: db.clone(), events: vec![(4, w_name, hp, 2)], ..Setup::new(ShotCfg::default()) };
        setup.target_x = 300;
        let mut app = setup.app(Some(RenderProfile::Stock));
        if with_nodes {
            model(&mut app, 2, &[("hull_a", offset), ("hull_b", offset)]);
        }
        let mut deltas = Vec::new();
        for _ in 0..16 {
            app.update();
            let centre = {
                let w = app.world();
                point(w.resource::<SimLink>(), EntityId(2), w.resource::<AnimClock>().alpha()).unwrap()
            };
            let mut q = app.world_mut().query::<&super::super::weapons::WeaponFx>();
            for fx in q.iter(app.world()).filter(|f| f.kind == super::super::weapons::FxKind::Beam) {
                deltas.push(fx.end() - centre);
            }
        }
        assert!(!deltas.is_empty(), "{w_name} never spawned a beam");
        deltas
    };

    for delta in run_beam("w_trac", 0, true) {
        assert!((delta - offset).length() < 1e-2, "tractor beam ended at {delta}, expected {offset}");
    }
    for delta in run_beam("w_trac", 0, false) {
        assert!(delta.length() < 1e-2, "tractor beam without nodes ended at {delta}");
    }
    for delta in run_beam("w_hold", 1, true) {
        assert!(delta.length() < 1e-2, "holding beam must stay on target centre, got {delta}");
    }
}

/// #2333: the micro drain shot (`micro`) in the Armada II family (Stock look) flies as its `shotGeometry` model at
/// unit scale from the firing hardpoint at `shotSpeed` (along a straight line at a target that stays put), ending at
/// `lifeSpan` or on `Hit`.
#[test]
fn micro_drain_flies_as_its_model_along_a_straight_line_until_life_span_or_hit() {
    use sta_content::Profile;
    let t = table();
    let mut micro = weapon("w_micro", MICRO_CLASS, WeaponKind::Projectile, ShotLook {
        geometry: Some("Xdrain.SOD".into()),
        life_span: Some(0.5),
        ..ShotLook::default()
    });
    micro.shot_speed = Fixed::from_int(200);

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let spec = stock_spec_in(RenderProfile::Stock, profile, &micro, &t).unwrap_or_else(|| panic!("{profile:?}"));
        assert_eq!((spec.path, spec.model.as_deref(), spec.life), (ShotPath::Model, Some("xdrain"), 0.5), "{profile:?}");
        assert_eq!(stock_spec_in(RenderProfile::Refit, profile, &micro, &t), None, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(stock_spec_in(RenderProfile::Stock, profile, &micro, &t), None, "{profile:?}");
    }
    let mut bare = micro.clone();
    bare.look.geometry = None;
    assert_eq!(stock_spec_in(RenderProfile::Stock, Profile::Fo4, &bare, &t), None);

    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_micro"), node: "hp_micro".into(), arc: None }];
    let db = ContentBuilder::default()
        .profile(Profile::Fo4)
        .weapon(micro)
        .unit(ship)
        .unit(UnitDef::new("t_target", "cruiser"))
        .build()
        .unwrap();

    // Without a hit: leaves the firing hardpoint at shotSpeed (10 u/tick) in a straight line and ends at lifeSpan (10 ticks).
    let setup = Setup { db: db.clone(), events: vec![(4, "w_micro", 0, 2)], ..Setup::new(ShotCfg::default()) };
    let mut app = setup.app(Some(RenderProfile::Stock));
    model(&mut app, 1, &[("hp_micro", Vec3::new(0.0, 5.0, -20.0))]);
    let mut samples: Vec<(u64, Vec3, Vec3)> = Vec::new();
    for _ in 0..25 {
        app.update();
        let tick = app.world().resource::<AnimClock>().tick();
        let mut q = app.world_mut().query::<(&StockShot, &super::super::a1::OrdnanceModel, &Transform, &Visibility)>();
        for (s, m, tf, vis) in q.iter(app.world()) {
            assert_eq!((s.path, m.name.as_str(), m.field), (ShotPath::Model, "xdrain", None));
            assert_eq!(tf.scale, Vec3::ONE, "unit scale");
            if let Geom::Model { c, dir } = s.geom {
                assert_eq!((tf.translation, *vis), (c, Visibility::Inherited));
                assert!((tf.rotation * Vec3::NEG_Z).distance(dir.normalize()) < 1e-4);
                samples.push((tick, c, dir));
            }
        }
    }
    let expected_ticks = (0.5 * TICK_HZ as f32) as usize;
    assert!((expected_ticks - 2..=expected_ticks + 1).contains(&samples.len()), "expected ~{expected_ticks} ticks of lifeSpan, got {}", samples.len());
    let first = samples.first().unwrap();
    let last = samples.last().unwrap();
    let dt = (last.0 - first.0) as f32;
    let moved = last.1 - first.1;
    let expected = first.2.normalize() * (200.0 / TICK_HZ as f32 * dt);
    assert!((moved - expected).length() < 0.5, "moved {moved}, expected {expected}");

    // With an early Hit at tick 8: despawns before its 10-tick lifeSpan.
    let setup_hit = Setup { db, events: vec![(4, "w_micro", 0, 2)], hits: vec![(8, "w_micro")], ..Setup::new(ShotCfg::default()) };
    let mut app_hit = setup_hit.app(Some(RenderProfile::Stock));
    let mut last_tick = 0;
    for _ in 0..25 {
        app_hit.update();
        if !shots(&mut app_hit).is_empty() {
            last_tick = app_hit.world().resource::<AnimClock>().tick();
        }
    }
    assert!(last_tick > 0 && last_tick < 9, "hit at tick 8 should end the shot early, last seen at {last_tick}");
}

/// #2333: the transwarp drive ordnance (`transwarpdrive`) in the Armada II family (Stock look) places its
/// `shotGeometry` model at unit scale `initialDistance` ahead of the shooter, facing the destination, for `lifeSpan`.
/// Under the Fleet Operations hooks the destination is the target object's place when there is one, else the target
/// point; stock Armada II uses the target point only, the world origin for an object launch.
#[test]
fn transwarp_drive_places_its_model_ahead_of_the_shooter_facing_the_destination() {
    use sta_content::Profile;
    let t = table();
    let mut drive = weapon("w_twarp", TRANSWARP_DRIVE_CLASS, WeaponKind::Projectile, ShotLook {
        geometry: Some("Xjump.SOD".into()),
        life_span: Some(0.5),
        ..ShotLook::default()
    });
    drive.a2_special = Some(sta_content::A2SpecialDef {
        target: sta_content::A2Target::Point,
        effect: sta_content::A2Effect::TranswarpDrive { initial: Fixed::from_int(40) },
        duration: 0,
        flight: 10,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let spec = stock_spec_in(RenderProfile::Stock, profile, &drive, &t).unwrap_or_else(|| panic!("{profile:?}"));
        assert_eq!((spec.path, spec.model.as_deref(), spec.life), (ShotPath::Model, Some("xjump"), 0.5), "{profile:?}");
        assert_eq!(stock_spec_in(RenderProfile::Refit, profile, &drive, &t), None, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(stock_spec_in(RenderProfile::Stock, profile, &drive, &t), None, "{profile:?}");
    }
    let mut no_life = drive.clone();
    no_life.look.life_span = Some(0.0);
    assert_eq!(stock_spec_in(RenderProfile::Stock, Profile::Fo4, &no_life, &t), None);

    let run_drive = |profile: Profile, target_id: u64| {
        let mut ship = UnitDef::new("t_ship", "cruiser");
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_twarp"), node: "hp_twarp".into(), arc: None }];
        let db = ContentBuilder::default()
            .profile(profile)
            .weapon(drive.clone())
            .unit(ship)
            .unit(UnitDef::new("t_target", "cruiser"))
            .build()
            .unwrap();
        let mut setup = Setup { db, events: vec![(4, "w_twarp", 0, target_id)], ..Setup::new(ShotCfg::default()) };
        // Shooter moves along +X (heading +X); place target entity at z = 600 sim (-Z render), perpendicular to +X.
        setup.target_z = 600;
        setup.target_x = 0;
        let mut app = setup.app(Some(RenderProfile::Stock));
        let mut poses = Vec::new();
        for _ in 0..25 {
            app.update();
            let mut q = app.world_mut().query::<(&StockShot, &super::super::a1::OrdnanceModel, &Transform, &Visibility)>();
            for (s, m, tf, vis) in q.iter(app.world()) {
                assert_eq!((s.path, m.name.as_str(), m.field), (ShotPath::Model, "xjump", None));
                assert_eq!(tf.scale, Vec3::ONE, "unit scale");
                if let Geom::Model { c, dir } = s.geom {
                    assert_eq!((tf.translation, *vis), (c, Visibility::Inherited));
                    poses.push((c, dir.normalize()));
                }
            }
        }
        poses
    };

    // Target::Point at (0, 0, 600) sim -> (0, 0, -600) render; shooter heading is +X.
    let expected_ticks = (0.5 * TICK_HZ as f32) as usize;
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let poses = run_drive(profile, 0);
        assert!((expected_ticks - 2..=expected_ticks + 1).contains(&poses.len()), "{profile:?}: expected ~{expected_ticks} ticks, got {}", poses.len());
        let (first_pos, first_dir) = poses[0];
        // Placed 40 ahead of the shooter along its forward (+X in render space) and stays fixed there.
        assert!((first_pos.x - 40.8).abs() < 1.0 && first_pos.z.abs() < 1e-2, "{profile:?}: placed at {first_pos}");
        let expected_dir = (Vec3::new(0.0, 0.0, -600.0) - first_pos).normalize();
        assert!((first_dir - expected_dir).length() < 1e-3, "{profile:?}: facing {first_dir}, expected {expected_dir}");
        for &(pos, dir) in &poses {
            assert!((pos - first_pos).length() < 1e-4, "{profile:?}: transwarp drive moved from {first_pos} to {pos}");
            assert!((dir - first_dir).length() < 1e-4, "{profile:?}: transwarp drive turned");
        }
    }

    // Target::Entity(2) at (0, 0, -600): under Fleet Operations hooks faces the target entity (-Z); in stock A2 faces
    // the world origin, behind the drive (-X).
    let fo_poses = run_drive(Profile::Fo4, 2);
    assert!(!fo_poses.is_empty());
    assert!(fo_poses[0].1.z < -0.9, "FO hook transwarp drive should face the target entity (-Z), got {:?}", fo_poses[0].1);

    let a2_poses = run_drive(Profile::Sta2Classic, 2);
    assert!(!a2_poses.is_empty());
    let to_origin = (Vec3::ZERO - a2_poses[0].0).normalize();
    assert!((a2_poses[0].1 - to_origin).length() < 1e-3, "stock A2 transwarp drive at an object should face the world origin, got {:?}", a2_poses[0].1);
}

/// One special-weapon model shot of `w` from unit 1's hardpoint 0 at unit 2, fired at tick 4: per update the tick and
/// the drawn shots' (position, front); plus whether anything else (today's drawing) was drawn for it.
fn run_model_shot(db: &ContentDb, w: &'static str, target_x: i32, hits: Vec<(u64, &'static str)>, updates: usize) -> (Vec<(u64, Vec3, Vec3)>, bool) {
    let mut setup = Setup { db: db.clone(), events: vec![(4, w, 0, 2)], hits, ..Setup::new(ShotCfg::default()) };
    setup.target_x = target_x;
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut samples = Vec::new();
    let mut other = false;
    for _ in 0..updates {
        app.update();
        let tick = app.world().resource::<AnimClock>().tick();
        let mut q = app.world_mut().query::<(&StockShot, &super::super::a1::OrdnanceModel, &Transform, &Visibility)>();
        for (s, _, tf, vis) in q.iter(app.world()) {
            assert_eq!(tf.scale, Vec3::ONE, "unit scale");
            if let Geom::Model { c, dir } = s.geom {
                assert_eq!((tf.translation, *vis), (c, Visibility::Inherited));
                assert!((tf.rotation * Vec3::NEG_Z).distance(dir.normalize()) < 1e-4);
                samples.push((tick, c, dir));
            }
        }
        other |= !fx_rows(&mut app).is_empty();
    }
    (samples, other)
}

fn model_shot_db(profile: sta_content::Profile, name: &str, w: WeaponDef) -> ContentDb {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new(name), node: "hp_a".into(), arc: None }];
    ContentBuilder::default().profile(profile).weapon(w).unit(ship).unit(UnitDef::new("t_target", "cruiser")).build().unwrap()
}

/// #2333 (B10b): in the Armada II family a micro drain whose `lifeSpan` gives no tick expires at its first update:
/// nothing is drawn for it, with or without a model, and not today's drawing either.
#[test]
fn micro_with_zero_life_span_draws_nothing() {
    use sta_content::Profile;
    let t = table();
    for (life, geometry) in [(0.0, Some("Xpod.SOD")), (-1.0, Some("Xpod.SOD")), (0.0, None), (0.001, Some("Xpod.SOD"))] {
        let mut micro = weapon("w_micro", MICRO_CLASS, WeaponKind::Projectile, ShotLook {
            geometry: geometry.map(Into::into),
            life_span: Some(life),
            ..ShotLook::default()
        });
        micro.shot_speed = Fixed::from_int(600);
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let spec = stock_spec_in(RenderProfile::Stock, profile, &micro, &t).unwrap_or_else(|| panic!("{profile:?} {life}"));
            assert_eq!((spec.path, spec.model.as_deref(), spec.life), (ShotPath::Model, None, 0.0), "{profile:?} {life}");
        }
        let db = model_shot_db(Profile::Fo4, "w_micro", micro.clone());
        let mut setup = Setup { db, events: vec![(4, "w_micro", 0, 2)], ..Setup::new(ShotCfg::default()) };
        setup.target_x = 0;
        let mut app = setup.app(Some(RenderProfile::Stock));
        for _ in 0..20 {
            app.update();
            assert!(shots(&mut app).is_empty(), "lifeSpan {life}: a shot was drawn");
            assert!(fx_rows(&mut app).is_empty(), "lifeSpan {life}: today's drawing was drawn");
        }
    }
}

/// #2333 (B10b): in the Armada II family a micro drain without `lifeSpan` is drawn until its hit, past the time its
/// flight takes to where its target was at launch. It leads a target crossing its path and waits on the target's aim
/// point for the hit; with its target gone and no hit it flies straight on along its last front, with no time limit
/// (read from the executable, static).
#[test]
fn micro_without_life_span_is_drawn_until_the_hit() {
    use sta_content::Profile;
    let t = table();
    let mut micro = weapon("w_micro", MICRO_CLASS, WeaponKind::Projectile, ShotLook {
        geometry: Some("Xpod.SOD".into()),
        life_span: None,
        ..ShotLook::default()
    });
    // 600 units to the target at launch in half a second.
    micro.shot_speed = Fixed::from_int(1200);
    let per_tick = 1200.0 / TICK_HZ as f32;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let spec = stock_spec_in(RenderProfile::Stock, profile, &micro, &t).unwrap();
        assert_eq!((spec.path, spec.model.as_deref()), (ShotPath::Model, Some("xpod")), "{profile:?}");
        assert!(spec.life.is_infinite(), "{profile:?}");
    }
    let db = model_shot_db(Profile::Fo4, "w_micro", micro);
    // The target crosses the shot's path along x; the hit comes at tick 60.
    let (samples, other) = run_model_shot(&db, "w_micro", 3000, vec![(60, "w_micro")], 80);
    assert!(!other, "only the model is drawn");
    let last = samples.last().unwrap().0;
    assert!((55..=60).contains(&last), "drawn until the hit at tick 60, last seen at {last}");
    // It turns after its moving target (the lead itself: `micro_drain_flight_leads_stops_on_its_target_and_stays_lost`).
    assert!(samples.iter().any(|(_, _, d)| (d.normalize() - samples[0].2.normalize()).length() > 1e-3), "it turns");

    // No hit: drawn on past its target's end (tick 50), straight along its last front at shotSpeed.
    let mut setup = Setup { db, events: vec![(4, "w_micro", 0, 2)], target_until: Some(50), ..Setup::new(ShotCfg::default()) };
    setup.target_x = 3000;
    let mut app = setup.app(Some(RenderProfile::Stock));
    let mut after: Vec<(u64, Vec3, Vec3)> = Vec::new();
    for _ in 0..80 {
        app.update();
        let tick = app.world().resource::<AnimClock>().tick();
        let mut q = app.world_mut().query::<&StockShot>();
        for s in q.iter(app.world()) {
            if let Geom::Model { c, dir } = s.geom && tick > 55 {
                after.push((tick, c, dir));
            }
        }
    }
    assert!(after.last().is_some_and(|(tick, ..)| *tick >= 75), "drawn on after its target is gone: {:?}", after.last());
    let (first, last) = (after.first().unwrap(), after.last().unwrap());
    assert!(after.iter().all(|(_, _, d)| (*d - first.2).length() < 1e-4), "straight on");
    let moved = last.1 - first.1;
    let expected = first.2 * (per_tick * (last.0 - first.0) as f32);
    assert!((moved - expected).length() < 1.0, "moved {moved}, expected {expected}");
}

/// The micro drain's drawn flight: it leads a moving aim point, stops on it once within a step, and once its target is
/// lost flies straight on and never takes it back (read from the executable, static).
#[test]
fn micro_drain_flight_leads_stops_on_its_target_and_stays_lost() {
    let start = ModelFlight::Seek { at: Vec3::ZERO, dir: Vec3::Z, age: 0.0, last_to: None, lost: false };
    // A target 100 units ahead moving 5 units a tick along x; the shot flies 10 units a tick.
    let one = start.sought(Some(Vec3::new(0.0, 0.0, 100.0)), 10.0, 1.0);
    let two = one.sought(Some(Vec3::new(5.0, 0.0, 100.0)), 10.0, 2.0);
    let ModelFlight::Seek { at, dir, lost, .. } = two else { panic!() };
    assert!(!lost);
    // The target crosses the course at half the shot's speed: the front leans ahead of the course.
    let course = (Vec3::new(5.0, 0.0, 100.0) - Vec3::new(0.0, 0.0, 10.0)).normalize();
    assert!(dir.x > course.x + 0.3, "front {dir}, course {course}");
    assert!((at - Vec3::new(0.0, 0.0, 10.0) - dir * 10.0).length() < 1e-4);
    // Within a step of its aim point it waits on it.
    let near = ModelFlight::Seek { at: Vec3::new(0.0, 0.0, 95.0), dir: Vec3::Z, age: 5.0, last_to: Some(Vec3::new(0.0, 0.0, 100.0)), lost: false };
    let ModelFlight::Seek { at, .. } = near.sought(Some(Vec3::new(0.0, 0.0, 100.0)), 10.0, 6.0) else { panic!() };
    assert_eq!(at, Vec3::new(0.0, 0.0, 100.0));
    // Lost: straight on, and a target that comes back is not taken again.
    let gone = one.sought(None, 10.0, 2.0);
    let back = gone.sought(Some(Vec3::new(500.0, 0.0, 0.0)), 10.0, 3.0);
    let ModelFlight::Seek { at, dir, lost, .. } = back else { panic!() };
    assert!(lost);
    assert_eq!(dir, Vec3::Z);
    assert!((at - Vec3::new(0.0, 0.0, 30.0)).length() < 1e-4, "{at}");
}

/// #2333 (B10a): in Armada I and the Armada II family the commando team in flight is its `shotGeometry` model at unit scale (no
/// bolt), stepping at its target's aim point at `shotSpeed` with its front along each step, until the hit; without a
/// model, or in Native, it keeps today's drawing. Its hit says where it was drawn last and on which course.
#[test]
fn commando_team_flies_as_its_model_facing_its_flight() {
    use sta_content::Profile;
    let t = table();
    let mut team = weapon("w_team", COMMANDO_CLASS, WeaponKind::Projectile, ShotLook {
        geometry: Some("Xcrew.SOD".into()),
        life_span: Some(5.0),
        ..ShotLook::default()
    });
    team.shot_speed = Fixed::from_int(300);
    let per_tick = 300.0 / TICK_HZ as f32;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let spec = stock_spec_in(RenderProfile::Stock, profile, &team, &t).unwrap_or_else(|| panic!("{profile:?}"));
        assert_eq!((spec.path, spec.model.as_deref(), spec.life), (ShotPath::Model, Some("xcrew"), 5.0), "{profile:?}");
        assert_eq!(stock_spec_in(RenderProfile::Refit, profile, &team, &t), None, "{profile:?}");
    }
    assert_eq!(stock_spec_in(RenderProfile::Stock, Profile::Native, &team, &t), None);
    let mut bare = team.clone();
    bare.look.geometry = None;
    assert_eq!(stock_spec_in(RenderProfile::Stock, Profile::Sta2Classic, &bare, &t), None);

    let db = model_shot_db(Profile::Sta2Classic, "w_team", team);
    // The target crosses along x (3000 units in 300 ticks): the team turns after it. The hit comes at tick 40.
    let (samples, other) = run_model_shot(&db, "w_team", 3000, vec![(40, "w_team")], 60);
    assert!(!other, "no bolt");
    assert!(samples.len() > 20, "drawn in flight: {} frames", samples.len());
    assert!(samples.last().unwrap().0 <= 40, "ended on the hit");
    for pair in samples.windows(2) {
        let ((t0, a, _), (t1, b, dir)) = (pair[0], pair[1]);
        if t1 == t0 {
            continue;
        }
        // Each step is `shotSpeed` long and the front is along it.
        let step = b - a;
        assert!((step.length() - per_tick * (t1 - t0) as f32).abs() < 0.05, "step {step} over {} ticks", t1 - t0);
        assert!((step.normalize() - dir).length() < 1e-3, "front {dir} along the step {step}");
    }
    let (first, last) = (samples.first().unwrap().2, samples.last().unwrap().2);
    assert!(last.x > first.x + 0.05, "turned after the target: {first} -> {last}");

    let mut app = Setup { db, events: vec![(4, "w_team", 0, 2)], hits: vec![(40, "w_team")], ..Setup::new(ShotCfg::default()) }.app(Some(RenderProfile::Stock));
    let (mut drawn, mut end) = (None, None);
    for _ in 0..60 {
        app.update();
        end = end.or(app.world().resource::<ShotEnds>().0.first().copied());
        let mut q = app.world_mut().query::<&StockShot>();
        if let Some(Geom::Model { c, dir }) = q.iter(app.world()).next().map(|s| s.geom) {
            drawn = Some((c, dir));
        }
    }
    let (Some(end), Some((_, dir))) = (end, drawn) else { panic!("{end:?} {drawn:?}") };
    assert!(end.at.is_some(), "the team rests where its flight ended");
    assert!(end.course.distance(dir) < 0.05, "{} facing its course {dir}", end.course);
}

/// What a batch says about its corners is what `sprites/facing.wesl` lays them out from: from the point and kind of a
/// corner and its offset, an eye where the map camera stands finds the corner the CPU wrote, also after the batch is
/// moved to its centroid; a plain quad says nothing.
#[test]
fn a_shot_batch_says_how_its_corners_face_the_camera() {
    let eye = Vec3::new(30.0, 40.0, 90.0);
    let right = Vec3::new(0.0, 0.0, -1.0);
    let up = Vec3::Y;
    let (a, b) = (Vec3::new(5.0, -3.0, 2.0), Vec3::new(25.0, 4.0, -6.0));
    let centre_of_board = Vec3::new(-8.0, 12.0, 3.0);
    let mut g = Geo::default();
    g.board(centre_of_board, right, up, 3.0, [0.0, 0.0, 1.0, 1.0], Vec3::ONE);
    g.ribbon(eye, a, b, 4.0, 1.0, Vec3::ONE);
    g.quad([Vec3::ZERO, Vec3::X, Vec3::ONE, Vec3::Y], 1.0, Vec3::ONE);
    let (centre, pos, lay) = g.about_centre();
    assert_eq!((g.lay.len(), g.along.len(), g.off.len()), (12, 12, 12));
    for i in 0..12 {
        let at = Vec3::from(pos[i]) + centre;
        assert!(at.distance(Vec3::from(g.pos[i])) < 1e-4);
        if i >= 8 {
            assert_eq!(lay[i], [0.0; 4], "a plain quad");
            continue;
        }
        let anchor = Vec3::new(lay[i][0], lay[i][1], lay[i][2]) + centre;
        let [x, y] = g.off[i];
        let want = if i < 4 {
            assert_eq!(lay[i][3], facing::BATCH_BOARD);
            assert!(anchor.distance(centre_of_board) < 1e-4);
            anchor + right * x + up * y
        } else {
            assert_eq!(lay[i][3], facing::RIBBON);
            assert!(anchor.distance(a) < 1e-4 || anchor.distance(b) < 1e-4);
            assert!(Vec3::from(g.along[i]).distance(b - a) < 1e-4);
            anchor + (anchor - eye).cross(Vec3::from(g.along[i])).normalize() * x
        };
        assert!(at.distance(want) < 1e-3, "corner {i}: {at} and {want}");
    }
}
