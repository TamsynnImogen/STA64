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
