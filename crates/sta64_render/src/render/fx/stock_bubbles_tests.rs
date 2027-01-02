//! Tests of the Stock look's special-weapon bubbles: which unit gets which bubble and for how long, from scripted
//! views whose status rows and special effects are patched in per tick. No model is loaded (the bands are the
//! shields-down bands' code, tested there).
use super::*;
use crate::app::configure_sets;
use crate::render::profile::RenderProfile;
use crate::sim_link::SimLinkPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::{A1SpecialDef, ContentBuilder, ContentDb, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::specials::EffectView;
use sta_sim::{PlayerId, TICK_HZ, Tick, TickOutput, WorldSource, WorldView};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn a_clone_is_new_only_in_the_view_it_first_appears_in() {
    let row = |unit, kind| StatusView { unit: EntityId(unit), kind, until: Some(90) };
    let prev = [row(2, StatusKind::Clone), row(3, StatusKind::EnginesDisabled)];
    let curr = [row(2, StatusKind::Clone), row(3, StatusKind::Clone), row(4, StatusKind::Reflector)];
    assert_eq!(new_clones(&prev, &curr), [EntityId(3)]);
    assert_eq!(units_with(&curr, StatusKind::Reflector), BTreeSet::from([EntityId(4)]));
}

/// A unit whose ODF names its own models for the four special types; the key is matched without regard to case.
fn keyed(name: &str) -> UnitDef {
    let mut unit = UnitDef::new(name, "cruiser");
    let text = "SHIELDSPECIAL1 = \"MyReflect\"\nShieldSpecial2 = \"MyRemod.sod\"\nshieldspecial3 = \"MyGemini\"\nShieldSpecial4 = \"MyLink\"\n";
    unit.raw = Arc::new(sta_odf::resolve(name, &mut |_| Some(text.into())).unwrap());
    unit
}

fn content_in(profile: Profile) -> ContentDb {
    let mut gemini = WeaponDef::new("w_gem", "manheimeffect", WeaponKind::Projectile);
    gemini.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Gemini));
    ContentBuilder::default().profile(profile).weapon(gemini).unit(keyed("t_ship")).build().unwrap()
}

/// Each bubble's model is its type's stock model; under every Fleet Operations hook the unit's own `ShieldSpecial1` to
/// `4`, letter case aside. Armada I draws no remodulation or link bubble (not compared yet).
#[test]
fn a_bubble_draws_its_types_stock_model_or_the_units_own_key_under_a_hook() {
    use BubbleKind::*;
    let unit = keyed("u");
    let bare = UnitDef::new("bare", "cruiser");
    let stock = [(Reflector, "wcorbrfr"), (Remodulation, "wshldrmd"), (Gemini, "wmanhiem"), (ClairvoyantLink, "weclairlink1")];
    let own = [(Reflector, "myreflect"), (Remodulation, "myremod"), (Gemini, "mygemini"), (ClairvoyantLink, "mylink")];
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (kind, model) in own {
            assert_eq!(bubble_model(profile, Some(&unit), kind).as_deref(), Some(model), "{profile:?} {kind:?}");
        }
        for (kind, model) in stock {
            assert_eq!(bubble_model(profile, Some(&bare), kind).as_deref(), Some(model), "{profile:?} {kind:?} without the key");
            assert_eq!(bubble_model(profile, None, kind).as_deref(), Some(model), "{profile:?} {kind:?} no def");
        }
    }
    for profile in [Profile::Sta2Classic, Profile::Native] {
        for (kind, model) in stock {
            assert_eq!(bubble_model(profile, Some(&unit), kind).as_deref(), Some(model), "{profile:?} {kind:?}: no hook, no key");
        }
    }
    assert_eq!(bubble_model(Profile::Sta1Classic, Some(&unit), Reflector).as_deref(), Some("wcorbrfr"));
    assert_eq!(bubble_model(Profile::Sta1Classic, Some(&unit), Gemini).as_deref(), Some("wmanhiem"));
    assert_eq!(bubble_model(Profile::Sta1Classic, Some(&unit), Remodulation), None);
    assert_eq!(bubble_model(Profile::Sta1Classic, Some(&unit), ClairvoyantLink), None);
}

/// Unit 1 reflects over ticks 5..20; a gemini shot flies at unit 2 until tick 30, when unit 4 (its clone) appears
/// beside it; unit 3 (far off) is another target in flight. Unit 1 is cloaked over ticks 10..15.
struct Script {
    inner: ScriptedSource,
    weapon: sta_sim::ContentKey,
    /// A script pauses the world over ticks 62..72: the clock holds, and the status rows (written on the clock) show
    /// their ends on the view's tick, later by the ticks paused so far, as `sta_sim`'s `to_view_time` does.
    paused: bool,
}

/// The ticks the script's pause has held the clock by view tick `t`.
const PAUSE: std::ops::Range<Tick> = 62..72;
fn paused_by(t: Tick) -> Tick {
    t.clamp(PAUSE.start, PAUSE.end) - PAUSE.start
}

impl Script {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        let offset = if self.paused { paused_by(v.tick) } else { 0 };
        v.clock = v.tick - offset;
        // The rows below are written on the clock.
        let t: Tick = v.clock;
        let mut statuses = Vec::new();
        if (5..20).contains(&t) {
            statuses.push(StatusView { unit: EntityId(1), kind: StatusKind::Reflector, until: None });
        }
        if (40..50).contains(&t) {
            statuses.push(StatusView { unit: EntityId(3), kind: StatusKind::ShieldsDisabled, until: Some(50) });
        }
        // A remodulation on unit 2 over ticks 60..70; a second one started during it keeps the row until tick 80.
        if (60..80).contains(&t) {
            statuses.push(StatusView { unit: EntityId(2), kind: StatusKind::Remodulated, until: Some(if t < 70 { 70 } else { 80 }) });
        }
        // Another remodulation on unit 2 from tick 90, after none ran: a new bubble.
        if (90..95).contains(&t) {
            statuses.push(StatusView { unit: EntityId(2), kind: StatusKind::Remodulated, until: Some(95) });
        }
        // A clairvoyant link on unit 3 over ticks 60..75.
        if (60..75).contains(&t) {
            statuses.push(StatusView { unit: EntityId(3), kind: StatusKind::ClairvoyantLink, until: None });
        }
        if t >= 30 {
            statuses.push(StatusView { unit: EntityId(4), kind: StatusKind::Clone, until: Some(900) });
        } else {
            v.units.retain(|u| u.id != EntityId(4));
            let flight = |id, target| EffectView { id, owner: PlayerId(0), weapon: self.weapon, at: sta_sim::Vec3::ZERO, target: Some(EntityId(target)), radius: None };
            v.a1_specials.effects = vec![flight(1, 2), flight(2, 3)];
        }
        for row in &mut statuses {
            if let Some(until) = &mut row.until {
                *until += offset;
            }
        }
        v.a1_specials.statuses = statuses;
        if (10..15).contains(&t) {
            for u in v.units.iter_mut().filter(|u| u.id == EntityId(1)) {
                u.flags = u.flags.with(sta_sim::view::UnitFlags::CLOAKED, true);
            }
        }
        Arc::new(v)
    }
}

impl WorldSource for Script {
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

fn app(profile: RenderProfile) -> App {
    app_in(profile, Profile::Native)
}

fn app_in(profile: RenderProfile, game: Profile) -> App {
    app_with(profile, game, false)
}

fn app_with(profile: RenderProfile, game: Profile, paused: bool) -> App {
    let db = content_in(game);
    let unit = |id: u32, x: i32| format!("{{ id: {id}, def: \"t_ship\", owner: 0, hull: 100, rails: [{{ at: 0, pos: {{ x: {x}, y: 0, z: 0 }} }}] }},");
    let text = format!("{{ units: [{}{}{}{}], events: [] }}", unit(1, 0), unit(2, 500), unit(3, 2000), unit(4, 505));
    let inner = ScriptedSource::from_json5(&text, &db).unwrap();
    let source = Script { inner, weapon: db.key("w_gem").unwrap(), paused };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(profile)
        .add_plugins((super::super::a1::A1FxPlugin, StockBubblesPlugin, super::super::stock_shields_down::StockShieldsDownPlugin));
    app.world_mut().resource_mut::<crate::render::profile::ProfileEffects>().register_stock(crate::render::profile::Effect::ShieldHits);
    configure_sets(&mut app);
    app
}

fn bubbles(app: &mut App) -> Vec<(u32, BubbleKind, bool)> {
    let mut v: Vec<_> = app.world_mut().query::<&SpecialBubble>().iter(app.world()).map(|b| (b.unit.0, b.kind, b.shown)).collect();
    v.sort_by_key(|b| (b.0, b.1));
    v
}

#[test]
fn the_reflector_bubble_lasts_while_the_reflector_is_on_and_hides_while_its_unit_is_cloaked() {
    let mut app = app(RenderProfile::Stock);
    let mut seen = Vec::new();
    for _ in 0..25 {
        app.update();
        let tick = app.world().resource::<crate::clock::AnimClock>().tick();
        let on: Vec<_> = bubbles(&mut app).into_iter().filter(|b| b.1 == BubbleKind::Reflector).collect();
        seen.push((tick, on.first().map(|b| b.2)));
    }
    for (tick, shown) in seen {
        let want = match tick {
            5..10 | 15..20 => Some(true),
            10..15 => Some(false),
            _ => None,
        };
        assert_eq!(shown, want, "tick {tick}");
    }
}

#[test]
fn a_new_clone_and_the_unit_it_copies_show_the_gemini_bubble_for_two_seconds() {
    let mut app = app(RenderProfile::Stock);
    // Anim times, not a count of frames: the manual step is a hair under a tick, so alpha drifts.
    let (mut first, mut last, mut gone) = (None, None, None);
    for _ in 0..(30 + 3 * TICK_HZ as usize) {
        app.update();
        let clock = app.world().resource::<crate::clock::AnimClock>();
        let (tick, now) = (clock.tick(), clock.now());
        let gem: Vec<_> = bubbles(&mut app).into_iter().filter(|b| b.1 == BubbleKind::Gemini).map(|b| b.0).collect();
        if !gem.is_empty() {
            assert_eq!(gem, [2, 4], "the clone and the shot's target nearest it, not the far one");
            assert_eq!(gone, None, "one unbroken bubble");
            first.get_or_insert((tick, now));
            last = Some(now);
        } else if first.is_some() {
            gone.get_or_insert(now);
        }
    }
    let (tick, start) = first.expect("a gemini bubble");
    assert_eq!(tick, 30);
    let end = start + 2.0;
    assert!(last.unwrap() < end, "shown past two seconds");
    assert!(gone.expect("the bubble ends") >= end, "gone before two seconds");
}

#[test]
fn the_remaster_look_draws_no_bubble() {
    let mut app = app(RenderProfile::Refit);
    for _ in 0..40 {
        app.update();
        assert!(bubbles(&mut app).is_empty());
    }
}

#[test]
fn a_shield_disruptors_disable_shows_the_shields_down_bands_while_its_row_lasts() {
    use super::super::stock_shields_down::ShieldsDown;
    for profile in [RenderProfile::Stock, RenderProfile::Refit] {
        let mut app = app(profile);
        for _ in 0..55 {
            app.update();
            let tick = app.world().resource::<crate::clock::AnimClock>().tick();
            let down: Vec<u32> = app.world_mut().query::<&ShieldsDown>().iter(app.world()).map(|s| s.unit.0).collect();
            let want: &[u32] = if profile == RenderProfile::Stock && (40..50).contains(&tick) { &[3] } else { &[] };
            assert_eq!(down, want, "{profile:?} tick {tick}");
        }
    }
}

/// The bubbles of `kind` after each frame up to tick `until`: (tick, units with one, their models).
fn timeline(app: &mut App, kind: BubbleKind, until: Tick) -> Vec<(Tick, Vec<u32>, Vec<String>)> {
    let mut seen = Vec::new();
    loop {
        app.update();
        let tick = app.world().resource::<crate::clock::AnimClock>().tick();
        if tick >= until {
            return seen;
        }
        let mut on: Vec<(u32, String)> =
            app.world_mut().query::<&SpecialBubble>().iter(app.world()).filter(|b| b.kind == kind).map(|b| (b.unit.0, b.model.clone())).collect();
        on.sort();
        seen.push((tick, on.iter().map(|b| b.0).collect(), on.into_iter().map(|b| b.1).collect()));
    }
}

/// A remodulation's bubble shows from its row's first tick until the remodulation that started it ends, even while a
/// later one keeps the row; a remodulation started after none ran shows a new one. The Remaster look draws none.
#[test]
fn a_remodulation_bubble_ends_with_the_remodulation_that_started_it() {
    let mut app = app(RenderProfile::Stock);
    for (tick, units, models) in timeline(&mut app, BubbleKind::Remodulation, 100) {
        let want: &[u32] = if (60..70).contains(&tick) || (90..95).contains(&tick) { &[2] } else { &[] };
        assert_eq!(units, want, "tick {tick}");
        assert!(models.iter().all(|m| m == "wshldrmd"), "tick {tick}: {models:?}");
    }
    let mut app = app_in(RenderProfile::Refit, Profile::Fo4);
    assert!(timeline(&mut app, BubbleKind::Remodulation, 100).iter().all(|t| t.1.is_empty()));
}

/// A clairvoyant link's bubble shows on its target while the link's row lasts.
#[test]
fn a_clairvoyant_link_bubble_lasts_while_the_link_runs() {
    let mut app = app(RenderProfile::Stock);
    for (tick, units, models) in timeline(&mut app, BubbleKind::ClairvoyantLink, 80) {
        let want: &[u32] = if (60..75).contains(&tick) { &[3] } else { &[] };
        assert_eq!(units, want, "tick {tick}");
        assert!(models.iter().all(|m| m == "weclairlink1"), "tick {tick}: {models:?}");
    }
}

/// Under a Fleet Operations hook each bubble draws the unit's own key for its type; Armada I draws no remodulation or
/// link bubble.
#[test]
fn bubbles_take_the_units_own_model_under_a_hook() {
    let mut app = app_in(RenderProfile::Stock, Profile::Fo4);
    let remod = timeline(&mut app, BubbleKind::Remodulation, 70);
    assert!(remod.iter().any(|t| t.2 == ["myremod"]), "{remod:?}");
    let mut app = app_in(RenderProfile::Stock, Profile::Fo3);
    let reflect = timeline(&mut app, BubbleKind::Reflector, 12);
    assert!(reflect.iter().any(|t| t.2 == ["myreflect"]), "{reflect:?}");
    let mut app = app_in(RenderProfile::Stock, Profile::FleetOps4);
    let link = timeline(&mut app, BubbleKind::ClairvoyantLink, 70);
    assert!(link.iter().any(|t| t.2 == ["mylink"]), "{link:?}");
    for kind in [BubbleKind::Remodulation, BubbleKind::ClairvoyantLink] {
        let mut app = app_in(RenderProfile::Stock, Profile::Sta1Classic);
        assert!(timeline(&mut app, kind, 100).iter().all(|t| t.1.is_empty()), "{kind:?}");
    }
}

/// A script's pause holds the remodulation bubble with the clock: a remodulation running on the clock over 60..70,
/// with the world paused over ticks 62..72, shows until tick 80, and the later one (clock 90..95) over ticks 100..105.
#[test]
fn a_script_pause_holds_the_remodulation_bubble() {
    let mut app = app_with(RenderProfile::Stock, Profile::Fo4, true);
    for (tick, units, _) in timeline(&mut app, BubbleKind::Remodulation, 110) {
        let want: &[u32] = if (60..80).contains(&tick) || (100..105).contains(&tick) { &[2] } else { &[] };
        assert_eq!(units, want, "tick {tick}");
    }
}
