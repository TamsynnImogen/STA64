//! Tests of the Armada I special weapons' drawing. Definitions and sprite tables are authored here; the views come
//! from a scripted world whose special-effect rows are patched in per tick.
use super::*;
use crate::app::configure_sets;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::{A1SpecialDef, ContentBuilder, ContentDb, ShotLook, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::{EntityId, Fixed, PlayerId, TICK_HZ, TickOutput, WorldSource, WorldView};
use std::sync::Arc;
use std::time::Duration;

/// An invented table: an additive flipbook sprite and an alpha-blended one.
const TABLE: &str = "sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=additive\n\
chainspr tex_chain 0 0 32 32 @anim=flip2\n\
@tmaterial=alpha\n\
alphaspr tex_alpha 0 32 32 32\n\
@animation flip2\noffset 2 1.0 step\n@auto=row\n@keyframes\n";

/// [`TABLE`] with the chain pulsar's trail emitter (the gemini's is left out).
fn table() -> SpriteTable {
    let trail = format!("@sprite_node dotnode chainspr const (2,2) (1,1,1) billboard\n@emitter {CHAIN_PULSAR_TRAIL}\ntype=spray\nsprite=dotnode\nfiring_period=0.0\nlifespan=0.5\n@end_emitter\n");
    SpriteTable::parse(format!("{TABLE}{trail}").as_bytes())
}

fn special(odf: &str, class: &str, kind: A1SpecialKind, sprite: Option<&str>, radius: Option<f32>) -> WeaponDef {
    let mut w = WeaponDef::new(odf, class, WeaponKind::Projectile);
    w.look = ShotLook { sprite: sprite.map(Into::into), radius, ..default() };
    w.a1_special = Some(A1SpecialDef::new(kind));
    w
}

fn chain() -> WeaponDef {
    special("w_chain", "chainpulsar", A1SpecialKind::ChainPulsar, Some("chainspr"), Some(6.0))
}

#[test]
fn the_chain_pulsar_and_gemini_shots_take_their_sprite_when_it_is_additive_and_they_have_a_radius() {
    let t = table();
    assert_eq!(stock_sprite(&chain(), A1SpecialKind::ChainPulsar, &t), Some(("chainspr".into(), 6.0)));
    let gemini = special("w_gem", "manheimeffect", A1SpecialKind::Gemini, Some("ChainSpr"), Some(3.0));
    assert_eq!(stock_sprite(&gemini, A1SpecialKind::Gemini, &t), Some(("chainspr".into(), 3.0)), "names are matched without case");
    for (w, why) in [
        (special("a", "chainpulsar", A1SpecialKind::ChainPulsar, Some("alphaspr"), Some(6.0)), "not additive"),
        (special("b", "chainpulsar", A1SpecialKind::ChainPulsar, Some("nosuch"), Some(6.0)), "not in the table"),
        (special("c", "chainpulsar", A1SpecialKind::ChainPulsar, None, Some(6.0)), "no Sprite"),
        (special("d", "chainpulsar", A1SpecialKind::ChainPulsar, Some("chainspr"), None), "no Radius"),
        (special("e", "chainpulsar", A1SpecialKind::ChainPulsar, Some("chainspr"), Some(0.0)), "Radius 0"),
    ] {
        assert_eq!(stock_sprite(&w, A1SpecialKind::ChainPulsar, &t), None, "{why}");
    }
    // The other kinds have no stock drawing here (yet): they keep the quad.
    let mines = special("w_mine", "antimine", A1SpecialKind::Mines, Some("chainspr"), Some(6.0));
    assert_eq!(stock_sprite(&mines, A1SpecialKind::Mines, &t), None);
}

#[test]
fn the_special_weapons_effect_is_registered_as_stock() {
    let mut app = App::new();
    app.add_plugins(A1FxPlugin);
    assert!(app.world().resource::<ProfileEffects>().has_stock(Effect::SpecialWeapons));
}

fn content() -> ContentDb {
    ContentBuilder::default()
        .weapon(chain())
        .weapon(special("w_mine", "antimine", A1SpecialKind::Mines, Some("chainspr"), Some(6.0)))
        .weapon({
            let mut w = special("w_mine_model", "antimine", A1SpecialKind::Mines, Some("chainspr"), Some(6.0));
            w.look.geometry = Some("WMine.sod".into());
            w
        })
        .weapon(special("w_refl", "reflectweapon", A1SpecialKind::Reflector, None, None))
        .unit(UnitDef::new("t_ship", "cruiser"))
        .build()
        .unwrap()
}

/// One flight of `weapon`: it flies along z at 10 a tick from tick 1, hops to target 3 at tick 6 (jumping to
/// z = 500) and is gone from tick 12.
fn flight_at(tick: u64) -> Option<(f64, u32)> {
    match tick {
        1..6 => Some((tick as f64 * 10.0, 2)),
        6..12 => Some((500.0 + (tick - 6) as f64 * 10.0, 3)),
        _ => None,
    }
}

struct Flights {
    inner: ScriptedSource,
    weapon: sta_sim::ContentKey,
}

impl Flights {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        v.a1_specials.effects = flight_at(v.tick)
            .map(|(z, target)| EffectView {
                id: 7,
                owner: PlayerId(0),
                weapon: self.weapon,
                at: sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_f64(z) },
                target: Some(EntityId(target)),
                radius: None,
            })
            .into_iter()
            .collect();
        Arc::new(v)
    }
}

impl WorldSource for Flights {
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

/// A world with one ship and the flight of `weapon`, half a tick per frame.
fn app(profile: RenderProfile, weapon: &str) -> App {
    let db = content();
    let text = "{ units: [{ id: 1, def: \"t_ship\", owner: 0, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }";
    let inner = ScriptedSource::from_json5(text, &db).unwrap();
    let source = Flights { inner, weapon: db.key(weapon).unwrap() };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.5 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SpriteTables(Arc::new(table())))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(profile)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<FxQuadMaterial>>()
        .add_plugins(A1FxPlugin);
    configure_sets(&mut app);
    app
}

fn quads(app: &mut App) -> usize {
    app.world_mut().query::<(&A1Fx, &MeshMaterial3d<FxQuadMaterial>)>().iter(app.world()).count()
}

fn poses(app: &mut App) -> Vec<PoseSprite> {
    app.world_mut().query::<&PoseSprite>().iter(app.world()).cloned().collect()
}

#[test]
fn under_stock_a_chain_pulsar_is_its_sprite_following_the_flight_and_jumping_at_a_hop() {
    let mut app = app(RenderProfile::Stock, "w_chain");
    let mut seen = 0;
    for _ in 0..30 {
        app.update();
        assert_eq!(quads(&mut app), 0, "no procedural quad under Stock");
        let tick = app.world().resource::<AnimClock>().tick();
        let alpha = app.world().resource::<AnimClock>().alpha();
        let p = poses(&mut app);
        let Some((z, _)) = flight_at(tick) else { continue };
        let [pose] = &p[..] else { continue };
        seen += 1;
        assert_eq!((pose.sprite.as_str(), pose.half), ("chainspr", 6.0));
        let then = flight_at(tick - 1).filter(|(_, t)| Some(*t) == flight_at(tick).map(|(_, t)| t)).map_or(z, |(z, _)| z);
        let want = -(then + (z - then) * alpha as f64) as f32;
        assert!((pose.at.z - want).abs() < 1e-3, "tick {tick} alpha {alpha}: at {} want {want}", pose.at.z);
    }
    assert!(seen >= 10, "the flight was drawn ({seen} frames)");
    assert!(poses(&mut app).is_empty(), "removed with the flight");
}

#[test]
fn under_stock_the_reflectors_row_draws_nothing_beside_its_bubble_and_under_refit_the_quad() {
    let most = |profile| {
        let mut app = app(profile, "w_refl");
        (0..12).map(|_| {
            app.update();
            quads(&mut app)
        }).max().unwrap_or(0)
    };
    assert_eq!(most(RenderProfile::Stock), 0);
    assert_eq!(most(RenderProfile::Refit), 1);
}

#[test]
fn under_refit_a_chain_pulsar_and_under_stock_a_mine_keep_the_quad() {
    for (profile, weapon) in [(RenderProfile::Refit, "w_chain"), (RenderProfile::Stock, "w_mine")] {
        let mut app = app(profile, weapon);
        let mut drawn = 0;
        for _ in 0..12 {
            app.update();
            assert!(poses(&mut app).is_empty(), "{profile:?} {weapon}: no stock sprite");
            drawn += quads(&mut app);
        }
        assert!(drawn > 0, "{profile:?} {weapon}: the quad is drawn");
    }
}

#[test]
fn under_stock_the_chain_pulsar_carries_its_trail_emitter_where_it_is_drawn() {
    let mut stock = app(RenderProfile::Stock, "w_chain");
    for _ in 0..6 {
        stock.update();
    }
    let mut q = stock.world_mut().query::<(Entity, &PoseSprite, &Transform, &Emitter)>();
    let rows: Vec<_> = q.iter(stock.world()).map(|(e, p, t, em)| (e, em.owner, p.at, t.translation)).collect();
    let [(entity, owner, at, translation)] = rows[..] else { panic!("one shot with its emitter: {}", rows.len()) };
    assert_eq!(owner, entity, "the shot owns its particles");
    assert_eq!(translation, at);
    // Without the entry in the sprite tables a shot has no trail, and the Remaster look none at all.
    let t = table();
    assert!(trail(A1SpecialKind::ChainPulsar, &t).is_some());
    assert!(trail(A1SpecialKind::Gemini, &t).is_none());
    let mut refit = app(RenderProfile::Refit, "w_chain");
    for _ in 0..6 {
        refit.update();
    }
    assert_eq!(refit.world_mut().query::<&Emitter>().iter(refit.world()).count(), 0);
}

/// A world with ship 1 (two hardpoints mounting the Engine Overload, the Engineering Team and the self-destruct) and
/// ships 2 to 5, scripted to raise `events` (JSON5 event bodies at a tick), drawn by every weapon effect.
fn fire_app(profile: RenderProfile, events: &[(u64, String)]) -> App {
    fire_app_of(sta_content::Profile::Native, profile, events)
}

/// [`fire_app`] in the game `game`.
fn fire_app_of(game: sta_content::Profile, profile: RenderProfile, events: &[(u64, String)]) -> App {
    let mut ship = UnitDef::new("t_ship", "cruiser");
    ship.hardpoints = ["w_overload", "w_overload", "w_team", "w_destruct"]
        .iter()
        .enumerate()
        .map(|(i, w)| sta_content::Hardpoint { weapon: sta_content::DefRef::new(*w), node: format!("hp_{i}"), arc: None })
        .collect();
    let mut overload = special("w_overload", "warpcoreoverload", A1SpecialKind::EngineOverload, Some("chainspr"), Some(10.0));
    overload.look.life_span = Some(0.8);
    let team = special("w_team", "fedrepairteam", A1SpecialKind::EngineeringTeam, None, None);
    let mut destruct = WeaponDef::new("w_destruct", "selfdestruct", WeaponKind::Projectile);
    destruct.a2_special = Some(sta_content::A2SpecialDef {
        target: sta_content::A2Target::Immediate,
        effect: sta_content::A2Effect::SelfDestruct(Fixed::from_int(100)),
        duration: 0,
        flight: 0,
        max_targets: 0,
        hit_condition: 0,
        projectile: false,
    });
    let mut copier = special("w_copier", "manheimeffect", A1SpecialKind::Gemini, Some("chainspr"), Some(3.0));
    copier.shot_speed = Fixed::from_int(60);
    let db = ContentBuilder::default().profile(game).weapon(overload).weapon(team).weapon(destruct).weapon(copier).unit(ship).build().unwrap();
    let mut ev = String::new();
    for (at, body) in events {
        let body = ["w_overload", "w_team", "w_destruct", "w_copier"].iter().fold(body.clone(), |b, w| b.replace(w, &db.key(w).unwrap().0.to_string()));
        ev += &format!("{{ at: {at}, event: {body} }},");
    }
    let units: String = (1..=5).map(|i| format!("{{ id: {i}, def: \"t_ship\", owner: {}, hull: 100, rails: [{{ at: 0, pos: {{ x: {}, y: 0, z: {} }} }}] }},", u32::from(i > 1), i * 50, i * 100)).collect();
    let inner = ScriptedSource::from_json5(&format!("{{ units: [{units}], events: [{ev}] }}"), &db).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SpriteTables(Arc::new(table())))
        .insert_resource(SimLink::new(Box::new(inner), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(profile)
        .add_plugins(super::super::weapons::WeaponFxPlugin);
    configure_sets(&mut app);
    app
}

fn drawn(app: &mut App) -> (Vec<(super::super::stock_shots::ShotPath, f32, sta_sim::command::Target)>, usize) {
    let stock = app.world_mut().query::<&super::super::stock_shots::StockShot>().iter(app.world()).map(|s| (s.path, s.radius, s.target)).collect();
    let refit = app.world_mut().query::<&super::super::weapons::WeaponFx>().iter(app.world()).count();
    (stock, refit)
}

#[test]
fn under_stock_an_engine_overload_draws_one_ribbon_per_target_hit_and_nothing_at_the_fire() {
    let mut events = vec![(2, "{ Fired: { shooter: 1, weapon: w_overload, hardpoint: 0, target: \"None\" } }".to_owned())];
    for t in 2..=5 {
        events.push((2, format!("{{ Hit: {{ target: {t}, by: 1, weapon: w_overload, facing: 0, shield: 0, hull: 0, at: {{ x: 0, y: 0, z: 0 }} }} }}")));
    }
    let mut stock = fire_app(RenderProfile::Stock, &events);
    for _ in 0..4 {
        stock.update();
    }
    let (mut shots, refit) = drawn(&mut stock);
    shots.sort_by_key(|s| format!("{:?}", s.2));
    let want: Vec<_> = (2..=5).map(|t| (super::super::stock_shots::ShotPath::Ribbon, 10.0, sta_sim::command::Target::Entity(EntityId(t)))).collect();
    assert_eq!(shots, want, "one ribbon of full width Radius at each target");
    assert_eq!(refit, 0, "no degenerate shot at the fire");
    // The Remaster look draws what it always did: the fire's own drawing, no stock ribbon.
    let mut remaster = fire_app(RenderProfile::Refit, &events);
    for _ in 0..4 {
        remaster.update();
    }
    let (shots, refit) = drawn(&mut remaster);
    assert!(shots.is_empty() && refit > 0, "{shots:?} {refit}");
}

/// A ship copier that misses is fired at a place, and its shot flies there; one that hits is drawn from the view's row.
#[test]
fn a_ship_copiers_miss_flies_past_its_target() {
    use sta_content::Profile;
    let fired = |target: &str| vec![(2, format!("{{ Fired: {{ shooter: 1, weapon: w_copier, hardpoint: 0, target: {target} }} }}"))];
    for game in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut missed = fire_app_of(game, RenderProfile::Stock, &fired("{ Point: { x: 0, y: 0, z: 900 } }"));
        let mut hit = fire_app_of(game, RenderProfile::Stock, &fired("{ Entity: 2 }"));
        for _ in 0..4 {
            missed.update();
            hit.update();
        }
        let at = sta_sim::Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(900) };
        assert_eq!(drawn(&mut missed), (vec![(super::super::stock_shots::ShotPath::Sprite, 3.0, sta_sim::command::Target::Point(at))], 0), "{game:?}");
        assert_eq!(drawn(&mut hit), (Vec::new(), 0), "{game:?}");
    }
}

#[test]
fn under_stock_the_engineering_team_and_the_self_destruct_draw_nothing_at_the_fire() {
    let events = vec![
        (2, "{ Fired: { shooter: 1, weapon: w_team, hardpoint: 2, target: { Entity: 2 } } }".to_owned()),
        (3, "{ Fired: { shooter: 1, weapon: w_destruct, hardpoint: 3, target: \"None\" } }".to_owned()),
    ];
    let mut stock = fire_app(RenderProfile::Stock, &events);
    let mut remaster = fire_app(RenderProfile::Refit, &events);
    let mut refit_drawn = 0;
    for _ in 0..6 {
        stock.update();
        remaster.update();
        assert_eq!(drawn(&mut stock), (Vec::new(), 0));
        refit_drawn += drawn(&mut remaster).1;
    }
    assert!(refit_drawn > 0, "the Remaster look keeps its drawing");
}

#[test]
fn under_stock_mines_the_shield_disruptor_and_the_stasis_field_are_their_shot_geometry() {
    let with = |kind, geometry: Option<&str>| {
        let mut w = special("w", "x", kind, Some("chainspr"), Some(6.0));
        w.look.geometry = geometry.map(Into::into);
        stock_model(&w, kind)
    };
    assert_eq!(with(A1SpecialKind::Mines, Some("WMine.SOD")), Some("wmine".into()));
    assert_eq!(with(A1SpecialKind::ShieldDisruptor, Some("shot")), Some("shot".into()));
    assert_eq!(with(A1SpecialKind::Stasis, Some("lens.sod")), Some("lens".into()));
    assert_eq!(with(A1SpecialKind::Mines, None), None, "no model: the quad");
    assert_eq!(with(A1SpecialKind::ChainPulsar, Some("x.sod")), None, "a sprite shot");
    // The field's model is scaled to its radius; a moving shot faces its move and a still one keeps its facing.
    assert_eq!(field_scale(400.0, 200.0), 2.0);
    let turned = Quat::from_rotation_y(1.0);
    assert_eq!(facing(Vec3::ZERO, Vec3::ZERO, turned), turned);
    assert!((facing(Vec3::ZERO, Vec3::X * 5.0, turned) * Vec3::NEG_Z - Vec3::X).length() < 1e-5);
}

#[test]
fn under_stock_a_mine_flight_is_a_model_at_its_place_and_under_refit_the_quad() {
    for (profile, model) in [(RenderProfile::Stock, true), (RenderProfile::Refit, false)] {
        let mut app = app(profile, "w_mine_model");
        let mut seen = 0;
        for _ in 0..12 {
            app.update();
            let models: Vec<(OrdnanceModel, Vec3)> = app.world_mut().query::<(&OrdnanceModel, &Transform)>().iter(app.world()).map(|(m, t)| (m.clone(), t.translation)).collect();
            assert!(models.is_empty() || model, "{profile:?}");
            if let [(m, at)] = &models[..] {
                seen += 1;
                assert_eq!(*m, OrdnanceModel { name: "wmine".into(), field: None });
                assert!(at.x.abs() < 1e-4 && at.z <= 0.0);
                assert_eq!(quads(&mut app), 0);
            }
        }
        assert_eq!(seen > 0, model, "{profile:?}");
    }
}

#[test]
fn switching_the_look_redraws_the_flight_the_other_way() {
    let mut app = app(RenderProfile::Stock, "w_chain");
    for _ in 0..6 {
        app.update();
    }
    assert_eq!((poses(&mut app).len(), quads(&mut app)), (1, 0));
    *app.world_mut().resource_mut::<RenderProfile>() = RenderProfile::Refit;
    app.update();
    app.update();
    assert_eq!((poses(&mut app).len(), quads(&mut app)), (0, 1));
}
