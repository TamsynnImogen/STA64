//! The class-object properties of MMM's loader (#2028 batch R7), as the Roots loader
//! (`mmm_loader.dll`, read from its source and binary, static) gives them.

use sta_content::{ContentDb, MapDef, Profile, UnitDef};

use super::*;

/// A unit `name` of `class` whose ODF holds `keys`.
fn unit(name: &str, class: &str, keys: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d.raw = Arc::new(sta_odf::resolve(name, &mut |_| Some(keys.to_owned())).unwrap());
    d
}

/// A Roots runtime over one unit of each test class (made-up names).
fn runtime() -> MissionRuntime {
    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .unit(unit("t_tender", "repairship", "repairRate = 0.5\n"))
            .unit(unit("t_bare_tender", "repairship", ""))
            .unit(unit("t_boat", "craft", "repairRate = 0.5\n"))
            .unit(unit("t_hole", "blackhole_obj", "GravityRadius = 75\nEventRadius = 12\nRotation = 0.5\nScaleSize = 2\n"))
            .unit(unit("t_ball", "u_ball_obj", "damageValue = 7\nRadius = 40\nlifeTimer = 9\n"))
            .unit(unit("t_cloud", "latinum", "lifeTimer = 30\nrotationSpeed = 0.5\n"))
            .build()
            .unwrap(),
    );
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    for (i, odf) in ["t_tender", "t_bare_tender", "t_boat", "t_hole", "t_ball", "t_cloud"].into_iter().enumerate() {
        let at = Vec3::from_f32([i as f32 * 500.0, 0.0, 0.0]);
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), at, (Fixed::ONE, Fixed::ZERO)).unwrap();
    }
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function classOf(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne().class end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

#[test]
fn a_repair_ship_class_reads_its_repair_rate_and_other_classes_have_none() {
    let rt = runtime();
    let read: (f64, f64, Option<f64>) =
        rt.eval("return classOf('t_tender').repairRate, classOf('t_bare_tender').repairRate, classOf('t_boat').repairRate").unwrap();
    assert_eq!(read, (0.5, f64::from(super::super::roots_objects::REPAIR_RATE_DEFAULT), None), "the ODF value, else the engine default; a craft class has none");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn terrain_class_properties_read_nil_because_the_loader_never_builds_those_classes() {
    let rt = runtime();
    let read: Vec<bool> = rt
        .eval(
            r#"
            local hole, ball, cloud = classOf('t_hole'), classOf('t_ball'), classOf('t_cloud')
            return {
                hole.radius == nil, hole.gravityRadius == nil, hole.eventRadius == nil, hole.gravityForce == nil,
                hole.rotation == nil, hole.scaleSize == nil, cloud.rotationSpeed == nil, ball.damage == nil,
                ball.radius == nil, ball.lifetime == nil, ball.scalingStepSize == nil, ball.scalingCount == nil,
                hole.label == 'blackhole_obj',
            }
            "#,
        )
        .unwrap();
    assert!(read.iter().all(|&nil| nil), "{read:?}");
    assert!(rt.unsupported().is_empty(), "the Roots answer, not an unbound name: {:?}", rt.unsupported());
}

#[test]
fn class_setters_are_counted_and_change_nothing() {
    let rt = runtime();
    rt.eval::<()>("local t = classOf('t_tender'); t.repairRate = 9; local h = classOf('t_hole'); h.gravityRadius = 9; h.radius = 9").unwrap();
    assert_eq!(rt.eval::<f64>("return classOf('t_tender').repairRate").unwrap(), 0.5, "no effect");
    assert!(rt.eval::<bool>("return classOf('t_hole').gravityRadius == nil").unwrap());
    let counted: Vec<String> = rt.unsupported().into_iter().map(|(k, _)| k).collect();
    for name in ["RepairShipClass.repairRate =", "GameObjectClass.gravityRadius =", "GameObjectClass.radius ="] {
        assert!(counted.iter().any(|k| k.starts_with(name) && k.contains("waits on a ruling")), "{name}: {counted:?}");
    }
}
