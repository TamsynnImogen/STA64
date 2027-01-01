//! Tests of the special ordnance's lights. Invented content.
use super::*;
use crate::app::configure_sets;
use crate::render::fx::weapons::WeaponFxPlugin;
use crate::render::profile::RenderProfile;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::stock_special::Beam;
use sta_content::{A2SpecialDef, A2Target, ContentBuilder, ContentDb, DefRef, Hardpoint, Profile, ShotLook, UnitDef, WeaponKind};
use sta_sim::command::{Command, LocalRouter};
use sta_sim::fake::ScriptedSource;
use sta_sim::{Fixed, PlayerId, TickOutput, WorldSource, WorldView};
use std::sync::Arc;
use std::time::Duration;

const COLOUR: Vec3 = Vec3::new(0.5, 0.25, 1.0);

/// A weapon of ordnance class `class` whose ordnance sets a light.
fn lit(class: &str, kind: WeaponKind) -> WeaponDef {
    let mut w = WeaponDef::new("w_lit", class, kind);
    w.range = Fixed::from_int(1000);
    w.look = ShotLook {
        light: Some(ShotLight { color: COLOUR.to_array(), falloff_start: 60.0, falloff_range: 7.0 }),
        ..default()
    };
    w
}

/// The scripted world, whose views show unit 1's special in slot 0 running and a nebula creator's cloud in some ticks.
struct Patched {
    inner: ScriptedSource,
    special: std::ops::Range<u64>,
    cloud: Option<(std::ops::Range<u64>, sta_sim::ContentKey)>,
}

impl Patched {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        if self.special.contains(&v.tick) {
            v.a1_specials.active = vec![(EntityId(1), 0)];
        }
        if let Some((ticks, weapon)) = &self.cloud
            && ticks.contains(&v.tick)
        {
            let at = sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(40) };
            v.appearance.nebula_creators = vec![sta_sim::appearance::ScaledShotRow { weapon: *weapon, owner: PlayerId(1), at, opened: ticks.start, ends: ticks.end }];
        }
        Arc::new(v)
    }
}

impl WorldSource for Patched {
    sta_sim::stateless_source!();
    fn step(&mut self, commands: &[Command]) -> TickOutput {
        let mut out = self.inner.step(commands);
        out.view = self.patch(out.view);
        out
    }
    fn view(&self) -> Arc<WorldView> {
        self.patch(self.inner.view())
    }
}

/// Unit 1 stands still at the origin and fires `weapon` at tick 4 at unit 2, 600 ahead; for each of 100 frames, one
/// tick each: the tick and the places of the lights this module gives.
fn run(profile: Profile, weapon: WeaponDef, special: std::ops::Range<u64>, cloud: Option<std::ops::Range<u64>>) -> Vec<(u64, Vec<Vec3>)> {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("w_lit"), node: "hp_lit".into(), arc: None }];
    let db: ContentDb = ContentBuilder::default().profile(profile).weapon(weapon).unit(ship).unit(UnitDef::new("t_target", "cruiser")).build().unwrap();
    let key = db.key("w_lit").unwrap();
    let events = if cloud.is_some() { String::new() } else {
        format!("{{ at: 4, event: {{ Fired: {{ shooter: 1, weapon: {}, hardpoint: 0, target: {{ Entity: 2 }} }} }} }}", key.0)
    };
    let text = format!(
        "{{ units: [
            {{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 2, def: \"t_target\", owner: 1, hull: 100, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 600 }} }}] }},
        ], events: [{events}] }}"
    );
    let inner = ScriptedSource::from_json5(&text, &db).unwrap();
    let source = Patched { inner, special, cloud: cloud.map(|ticks| (ticks, key)) };
    let table = sta_assets::a2fmt::spr::SpriteTable::parse(b"sprite_table\n@referenceWidth=128\n@referenceHeight=128\n@tmaterial=additive\n\nbeamspr tex_beam 0 0 32 32\n");
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(TICK_HZ))))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(crate::render::sprites::SpriteTables(Arc::new(table)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(RenderProfile::Stock)
        .add_plugins(WeaponFxPlugin);
    configure_sets(&mut app);
    (0..100)
        .map(|_| {
            app.update();
            let lights = &app.world().resource::<PointLights>().carried;
            assert!(lights.iter().all(|l| (l.colour, l.falloff_start, l.falloff_range) == (COLOUR, 60.0, 7.0)));
            (app.world().resource::<AnimClock>().tick(), lights.iter().map(|l| l.at).collect())
        })
        .collect()
}

/// The first and last tick with a light, and whether every frame between has one.
fn span(seen: &[(u64, Vec<Vec3>)]) -> Option<(u64, u64, bool)> {
    let first = seen.iter().position(|(_, at)| !at.is_empty())?;
    let last = seen.iter().rposition(|(_, at)| !at.is_empty())?;
    Some((seen[first].0, seen[last].0, seen[first..=last].iter().all(|(_, at)| !at.is_empty())))
}

/// The psionic disruption's and the clairvoyant link's light stands at the shooter after their ribbon's `lifeSpan`, for
/// as long as the special runs; the colony beam's does not.
#[test]
fn the_psionic_disruption_and_the_clairvoyant_link_leave_their_light_while_they_run() {
    let ribbon = |class: &str| {
        let mut w = lit(class, WeaponKind::Beam);
        w.look = ShotLook { sprite: Some("beamspr".into()), radius: Some(4.0), life_span: Some(1.0), ..w.look };
        w.a2_special = Some(A2SpecialDef {
            target: A2Target::Entity,
            effect: A2Effect::Stock(StockSpecial::Beam { effect: Beam::PsionicDisruption, drain: Fixed::ZERO, reach: Fixed::ZERO }),
            duration: sta_sim::Tick::MAX,
            flight: 0,
            max_targets: 1,
            hit_condition: 0,
            projectile: false,
        });
        w
    };
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        for class in ["psidisrupt", "cvoyantlink"] {
            let seen = run(profile, ribbon(class), 4..70, None);
            let (first, last, steady) = span(&seen).unwrap_or_else(|| panic!("{profile:?} {class}: no light"));
            assert!((32..38).contains(&first), "{profile:?} {class}: from the end of the ribbon's second: {first}");
            assert!((67..73).contains(&last) && steady, "{profile:?} {class}: until the special ends: {last}, {steady}");
            assert!(seen.iter().flat_map(|(_, at)| at).all(|at| at.length() < 1e-3), "{profile:?} {class}: at the shooter");
        }
        assert_eq!(span(&run(profile, ribbon("colonybm"), 4..70, None)), None, "{profile:?}: gone with its ribbon");
    }
}

/// A repulsion wave's light stands where it was fired for the ordnance's `lifeSpan`, in every game.
#[test]
fn a_repulsion_waves_light_stands_at_its_hardpoint_for_its_life_span() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let mut wave = lit("repulsionwave", WeaponKind::Projectile);
        wave.shot_speed = Fixed::from_int(300);
        assert_eq!(span(&run(profile, wave.clone(), 0..0, None)), None, "{profile:?}: no lifeSpan");
        wave.look.life_span = Some(2.0);
        let seen = run(profile, wave, 0..0, None);
        let (first, last, steady) = span(&seen).unwrap_or_else(|| panic!("{profile:?}: no light"));
        assert!(first < 8 && (61..67).contains(&last) && steady, "{profile:?}: {first} {last} {steady}");
        assert!(seen.iter().all(|(_, at)| at.len() < 2 && at.iter().all(|at| at.length() < 1e-3)), "{profile:?}: one light, which does not fly");
    }
}

/// A shot of a class with no drawing of its own carries its light along its flight.
#[test]
fn a_shot_without_a_stock_drawing_carries_its_light() {
    let mut shot = lit("somethingnew", WeaponKind::Projectile);
    shot.shot_speed = Fixed::from_int(300);
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let seen = run(profile, shot.clone(), 0..0, None);
        let way: Vec<f32> = seen.iter().flat_map(|(_, at)| at).map(|at| -at.z).collect();
        assert!(way.len() > 50 && way.windows(2).all(|w| w[1] >= w[0]), "{profile:?}: {way:?}");
        assert!(way[0] < 60.0 && way[way.len() - 1] > 540.0, "{profile:?}: from the shooter to the target");
        assert!(seen.last().is_some_and(|(_, at)| at.is_empty()), "{profile:?}: gone with the shot");
    }
}

/// A nebula creator's light stands with its cloud, and the shot its fire draws carries none beside it.
#[test]
fn a_nebula_creators_light_stands_with_its_cloud() {
    let mut creator = lit("somethingnew", WeaponKind::Projectile);
    creator.shot_speed = Fixed::from_int(300);
    creator.a2_special = Some(A2SpecialDef {
        target: A2Target::Entity,
        effect: A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Nebula, growth: 5, shrink: 5, scale: Fixed::ONE }),
        duration: 30,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    assert_eq!(span(&run(Profile::Sta2Classic, creator.clone(), 0..0, None)), None, "no light on the fire's own drawing");
    let seen = run(Profile::Sta2Classic, creator, 0..0, Some(10..40));
    let (first, last, _) = span(&seen).expect("a light");
    assert!((8..13).contains(&first) && (37..43).contains(&last), "{first} {last}");
    assert!(seen.iter().flat_map(|(_, at)| at).all(|at| *at == Vec3::new(0.0, 0.0, -40.0)));
}
