//! The pace rules per game, on an invented table and invented weapons.
use super::*;
use sta_assets::spr_anim;
use sta_content::{ContentBuilder, ShotLook, WeaponKind};

/// `bolt` is a weapon's sprite; `lamp` and `spark` name the same first animation, `bolt` has a second one of its own.
const TABLE: &[u8] = b"sprite_table\n@reference=128\n@tmaterial=additive\n\
bolt tex_a 0 0 32 32 @anim=flip @anim=drift\n\
ray tex_b 0 0 32 32 @anim=flip\n\
lamp tex_c 0 0 32 32 @anim=flip\n\
plain tex_d 0 0 32 32\n\
@animation flip\noffset 4 1.0 step\n@auto=row\n@keyframes\n\
@animation drift\nv_offset 4 8.0 step\n@auto=scalar\n@keyframes\n";

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn table() -> SpriteTable {
    SpriteTable::parse(TABLE)
}

fn weapon(name: &str, sprite: &str, duration: Option<f32>) -> WeaponDef {
    WeaponDef { look: ShotLook { sprite: Some(sprite.into()), sprite_duration: duration, ..default() }, ..WeaponDef::new(name, "phaser", WeaponKind::Beam) }
}

fn content(profile: Profile, weapons: &[(&str, Option<f32>)]) -> ContentDb {
    let named = weapons.iter().enumerate().map(|(i, (sprite, d))| weapon(&format!("w{i}"), sprite, *d));
    named.fold(ContentBuilder::default().profile(profile), |b, w| b.weapon(w)).build().unwrap()
}

/// The length of `flip` in the tables a match of `profile` with these weapons draws from.
fn flip(profile: Profile, weapons: &[(&str, Option<f32>)]) -> f32 {
    let t = table();
    paced(&t, &content(profile, weapons)).unwrap_or(t).animation("flip").unwrap().length
}

#[test]
fn a_weapons_duration_is_the_length_of_the_animation_for_every_sprite_that_names_it() {
    for profile in Profile::ALL {
        let t = table();
        let own = profile == Profile::Native;
        let now = paced(&t, &content(profile, &[("BOLT", Some(0.5))])).unwrap_or(t.clone());
        // A light that is no weapon's sprite: at this time a round of half a second is a frame further.
        let lamp = |t: &SpriteTable| spr_anim::sprite_uv(t, t.sprite("lamp").unwrap(), 0.3);
        assert_eq!(lamp(&now) != lamp(&t), !own, "{profile:?}");
        assert_eq!(now.animation("flip").unwrap().length, if own { 1.0 } else { 0.5 }, "{profile:?}");
        assert_eq!(now.animation("drift"), t.animation("drift"), "{profile:?}: the sprite's second animation keeps its length");
    }
}

#[test]
fn a_missing_duration_sets_the_engines_length_in_the_five_original_games() {
    for profile in Profile::ALL {
        let want = if profile == Profile::Native { 1.0 } else { ENGINE_LENGTH };
        assert_eq!(flip(profile, &[("bolt", None)]), want, "{profile:?}");
        assert_eq!(flip(profile, &[("plain", None), ("nosuchsprite", None)]), 1.0, "{profile:?}: no animation to set");
        assert_eq!(flip(profile, &[]), 1.0, "{profile:?}: no weapon");
    }
}

#[test]
fn zero_and_below_count_in_armada_one_only() {
    for d in [0.0, -2.0] {
        for profile in FAMILY {
            assert_eq!(flip(profile, &[("bolt", Some(d))]), 1.0, "{profile:?}");
            assert_eq!(flip(profile, &[("bolt", Some(0.5)), ("bolt", Some(d))]), 0.5, "{profile:?}");
        }
        assert_eq!(flip(Profile::Native, &[("bolt", Some(d))]), 1.0);
        let t = paced(&table(), &content(Profile::Sta1Classic, &[("bolt", Some(d))])).unwrap();
        assert_eq!(t.animation("flip").unwrap().length, d);
        // Nothing is divided by it: the first picture stands.
        let at = |time: f32| spr_anim::sprite_uv(&t, t.sprite("lamp").unwrap(), time);
        assert!(at(0.0).iter().all(|v| v.is_finite()));
        assert_eq!((at(0.3), at(7.7)), (at(0.0), at(0.0)));
    }
}

#[test]
fn of_several_weapons_the_last_in_content_order_counts_through_whichever_sprite() {
    for profile in FAMILY.into_iter().chain([Profile::Sta1Classic]) {
        assert_eq!(flip(profile, &[("bolt", Some(0.5)), ("ray", Some(2.0))]), 2.0, "{profile:?}");
        assert_eq!(flip(profile, &[("ray", Some(2.0)), ("bolt", Some(0.5))]), 0.5, "{profile:?}");
        assert_eq!(flip(profile, &[("bolt", Some(0.5)), ("ray", None)]), ENGINE_LENGTH, "{profile:?}");
    }
}

#[test]
fn in_a_mod_of_our_own_a_duration_is_the_shots_own() {
    let weapons = [("bolt", Some(1.5)), ("Bolt", Some(0.5)), ("bolt", Some(0.0)), ("ray", Some(9.0)), ("bolt", None)];
    for profile in Profile::ALL {
        let db = content(profile, &weapons);
        let own = ["bolt", "ray", "lamp"].map(|s| own_shot_length(&db, s));
        let want = if profile == Profile::Native { [Some(0.5), Some(9.0), None] } else { [None; 3] };
        assert_eq!(own, want, "{profile:?}: the table has the length already in the original games");
    }
}

/// Runs [`follow_weapons`] alone, as the game does before every frame.
fn app(content: Option<ContentDb>) -> App {
    let mut app = App::new();
    app.insert_resource(SpriteTables(Arc::new(table()))).add_systems(Update, follow_weapons);
    if let Some(db) = content {
        app.insert_resource(ContentRes(Arc::new(db)));
    }
    app.update();
    app
}

fn shown(app: &App) -> f32 {
    app.world().resource::<SpriteTables>().0.animation("flip").unwrap().length
}

#[test]
fn a_match_draws_with_its_weapons_lengths_and_what_follows_it_does_not() {
    let db = |d: f32| content(Profile::Sta2Classic, &[("bolt", Some(d))]);
    assert_eq!(shown(&app(None)), 1.0, "the model viewer has no weapons");
    let mut app = app(Some(db(0.5)));
    assert_eq!(shown(&app), 0.5);
    let held = app.world().resource::<SpriteTables>().0.clone();
    app.update();
    assert!(Arc::ptr_eq(&held, &app.world().resource::<SpriteTables>().0), "not made again while nothing changes");
    // Another match: from the written table, not from the last match's.
    app.insert_resource(ContentRes(Arc::new(content(Profile::Sta2Classic, &[]))));
    app.update();
    assert_eq!(shown(&app), 1.0);
    app.insert_resource(ContentRes(Arc::new(db(2.0))));
    app.update();
    assert_eq!(shown(&app), 2.0);
    // A new mount brings new tables; the match's weapons set them as well.
    let text = String::from_utf8(TABLE.to_vec()).unwrap().replace("offset 4 1.0", "offset 4 3.0");
    app.world_mut().resource_mut::<SpriteTables>().0 = Arc::new(SpriteTable::parse(text.as_bytes()));
    app.update();
    assert_eq!(shown(&app), 2.0);
    app.world_mut().remove_resource::<ContentRes>();
    app.update();
    assert_eq!(shown(&app), 3.0, "the new tables as written");
}

/// The front end's own scene has ships and content too, and keeps the tables as written.
#[test]
fn the_front_end_keeps_the_tables_as_written() {
    use crate::app::AppState;
    let mut app = app(Some(content(Profile::Sta1Classic, &[("bolt", Some(0.5))])));
    app.insert_resource(crate::shared::run::Flow);
    for (state, want) in [(AppState::FrontEnd, 1.0), (AppState::Loading, 0.5), (AppState::InGame, 0.5), (AppState::FrontEnd, 1.0)] {
        app.insert_resource(State::new(state.clone()));
        app.update();
        assert_eq!(shown(&app), want, "{state:?}");
    }
}

#[test]
fn only_our_own_mods_play_their_lights_through_a_pause() {
    for profile in Profile::ALL {
        let want = if profile == Profile::Native { SpriteTime::Real } else { SpriteTime::Game };
        assert_eq!(sprite_time(profile), want, "{profile:?}");
    }
}

#[test]
fn the_games_clock_stands_in_either_pause_and_follows_the_game_speed() {
    use crate::clock::ClockMode;
    let run = |clock: &mut AnimClock, frames: u32| {
        for _ in 0..frames {
            for _ in 0..clock.begin_frame(0.1) {
                clock.ticked();
            }
            clock.end_frame();
        }
    };
    let none = ScriptPause::default();
    for (speed, want) in [(1.0, 1.0), (2.0, 2.0)] {
        let mut clock = AnimClock::new(ClockMode::Wall, 0);
        clock.set_game_speed(speed);
        run(&mut clock, 10);
        let at = |c: &AnimClock, time: SpriteTime| time.seconds(c, none, false);
        let (game, real) = (at(&clock, SpriteTime::Game), at(&clock, SpriteTime::Real));
        assert!((game - want).abs() < 0.05 && (real - 1.0).abs() < 1e-6, "{speed}: {game} {real}");
        clock.set_paused(true);
        run(&mut clock, 10);
        assert_eq!(at(&clock, SpriteTime::Game), game, "the player's pause");
        assert_eq!(SpriteTime::Game.seconds(&clock, none, true), game, "a movie changes nothing in it");
        assert!((at(&clock, SpriteTime::Real) - 2.0).abs() < 1e-6);
    }
    // A mission script's pause: the steps run on and are all held.
    let mut clock = AnimClock::new(ClockMode::Wall, 0);
    run(&mut clock, 10);
    let (from, before) = (clock.tick(), SpriteTime::Game.seconds(&clock, ScriptPause { now: true, held: 0 }, false));
    for _ in 0..7 {
        for _ in 0..clock.begin_frame(0.05) {
            clock.ticked();
        }
        clock.end_frame();
        let script = ScriptPause { now: true, held: clock.tick() - from };
        assert!((SpriteTime::Game.seconds(&clock, script, false) - before).abs() < 1e-9);
        assert_eq!(SpriteTime::Game.seconds(&clock, script, true), clock.wall(), "with a movie in the window: real time");
    }
    assert!(clock.tick() > from);
}
