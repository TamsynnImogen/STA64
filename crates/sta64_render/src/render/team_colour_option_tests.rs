use std::sync::Arc;

use sta_content::ContentDb;

use super::*;
use crate::render::appearance::ModelPart;
use crate::render::fx::a1::OrdnanceModel;
use crate::render::model_scene::TeamPart;
use crate::render::shared_team_colour::{ProjectedModel, SharedTeamColour, tint};
use crate::render::units::{MarkColour, TeamColour};

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);
const EVERY: [Profile; 6] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native];

fn content(profile: Profile) -> ContentRes {
    ContentRes(Arc::new(ContentDb::builder().profile(profile).build().unwrap()))
}

#[test]
fn fleet_operations_and_roots_hide_team_colours_until_the_option_is_on() {
    let on = Settings { team_colors: true, ..default() };
    for profile in EVERY {
        let hides = matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4);
        let content = content(profile);
        assert_eq!(hidden(Some(&content), None), hides, "{profile:?}, no settings");
        assert_eq!(hidden(Some(&content), Some(&Settings::default())), hides, "{profile:?}, default settings");
        assert!(!hidden(Some(&content), Some(&on)), "{profile:?}, switched on");
        assert_eq!(offered(profile), hides, "{profile:?}");
    }
    assert!(!hidden(None, None), "no game mounted (the viewer)");
}

/// The systems that colour models and the option after them, as in the game's order.
fn app(profile: Profile) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<StandardMaterial>().init_asset::<Image>();
    app.insert_resource(content(profile)).insert_resource(SharedTeamColour(BLUE)).init_resource::<Settings>();
    app.add_systems(Update, (tint, apply).chain());
    app
}

fn material(app: &mut App, m: StandardMaterial) -> Handle<StandardMaterial> {
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(m)
}

/// A part of a model under `root`, as the model code spawns it.
fn part(app: &mut App, root: Entity, base: &Handle<StandardMaterial>, look: impl Bundle) -> Entity {
    app.world_mut().spawn((ModelPart { node: 0, group: 0, base: base.clone() }, MeshMaterial3d(base.clone()), look, ChildOf(root))).id()
}

fn team_look() -> (TeamPart, PlainLook) {
    (TeamPart, PlainLook { colour: Some(Color::WHITE), ..default() })
}

fn drawn(app: &App, e: Entity) -> StandardMaterial {
    let handle = &app.world().get::<MeshMaterial3d<StandardMaterial>>(e).unwrap().0;
    app.world().resource::<Assets<StandardMaterial>>().get(handle).unwrap().clone()
}

fn switch(app: &mut App, on: bool) {
    app.world_mut().resource_mut::<Settings>().team_colors = on;
}

/// A unit, a projection and a model ordnance: off, none shows a team colour; the option works both ways at once, and
/// what the radar and the marks read stays.
#[test]
fn hulls_projections_and_ordnance_lose_their_colour_and_get_it_back_live() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        lose_and_get_back(profile);
    }
}

fn lose_and_get_back(profile: Profile) {
    let mut app = app(profile);
    let unit = app.world_mut().spawn((TeamColour(RED), MarkColour(RED))).id();
    let hull = material(&mut app, StandardMaterial { base_color: RED, ..default() });
    let hull = part(&mut app, unit, &hull, team_look());
    let base = material(&mut app, StandardMaterial::default());
    let projection = app.world_mut().spawn((ProjectedModel, TeamColour(RED))).id();
    let projected = part(&mut app, projection, &base, team_look());
    let shot = app.world_mut().spawn(OrdnanceModel { name: "tx_pulse".into(), field: None }).id();
    let shot = part(&mut app, shot, &base, team_look());

    let see = |app: &App| [hull, projected, shot].map(|e| drawn(app, e).base_color);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(see(&app), [painted(Color::WHITE); 3], "off by default");
    assert_eq!(app.world().get::<TeamColour>(unit).unwrap().0, RED);
    assert_eq!(app.world().get::<MarkColour>(unit).unwrap().0, RED);

    switch(&mut app, true);
    app.update();
    app.update();
    assert_eq!(see(&app), [RED, RED, BLUE], "switched on in the running match");

    switch(&mut app, false);
    app.update();
    app.update();
    assert_eq!(see(&app), [painted(Color::WHITE); 3]);
}

/// A colour written while team colours are off (a script's `color`, a capture) is not shown, and is the one the
/// part has when they come back. A fade's opacity is kept.
#[test]
fn a_colour_set_while_off_shows_once_the_option_is_on() {
    let mut app = app(Profile::Fo4);
    let root = app.world_mut().spawn(TeamColour(RED)).id();
    let own = material(&mut app, StandardMaterial { base_color: RED, ..default() });
    let e = part(&mut app, root, &own, team_look());
    app.update();
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().get_mut(&own).unwrap().base_color = BLUE.with_alpha(0.5);
    app.update();
    app.update();
    assert_eq!(drawn(&app, e).base_color, painted(Color::WHITE).with_alpha(0.5));
    switch(&mut app, true);
    app.update();
    assert_eq!(drawn(&app, e).base_color, BLUE.with_alpha(0.5));
}

/// White is a colour too: a unit that loses its owner while team colours are off comes back white, not in the old colour.
#[test]
fn a_part_turned_white_while_off_stays_white() {
    let mut app = app(Profile::Fo4);
    let root = app.world_mut().spawn(TeamColour(RED)).id();
    let own = material(&mut app, StandardMaterial { base_color: RED, ..default() });
    let e = part(&mut app, root, &own, team_look());
    app.update();
    app.update();
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().get_mut(&own).unwrap().base_color = Color::WHITE;
    app.update();
    app.update();
    switch(&mut app, true);
    app.update();
    assert_eq!(drawn(&app, e).base_color, Color::WHITE);
}

/// A part copied for a fade while team colours are off gets the colour of the material it was copied from.
#[test]
fn a_fading_part_gets_its_colour_back() {
    let mut app = app(Profile::Fo4);
    let root = app.world_mut().spawn(TeamColour(RED)).id();
    let own = material(&mut app, StandardMaterial { base_color: RED, ..default() });
    let e = part(&mut app, root, &own, team_look());
    app.update();
    app.update();
    let mut copy = drawn(&app, e);
    copy.base_color.set_alpha(0.5);
    let copy = material(&mut app, copy);
    app.world_mut().entity_mut(e).insert(MeshMaterial3d(copy));
    app.update();
    // The mark arrives with the commands, after the copy.
    app.world_mut().entity_mut(e).insert(FadeMat { orig: Some(own) });
    app.update();
    switch(&mut app, true);
    app.update();
    assert_eq!(drawn(&app, e).base_color, RED.with_alpha(0.5));
}

/// The mark on a painted colour cannot be seen.
#[test]
fn a_painted_colour_is_the_authored_one_to_the_eye() {
    for colour in [Color::WHITE, Color::BLACK, BLUE] {
        assert_ne!(painted(colour), colour);
        assert_eq!(painted(colour).to_srgba().to_u8_array(), colour.to_srgba().to_u8_array());
    }
}

#[test]
fn other_games_keep_their_team_colours() {
    for profile in EVERY.into_iter().filter(|p| !matches!(p, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4)) {
        let mut app = app(profile);
        let root = app.world_mut().spawn(TeamColour(RED)).id();
        let own = material(&mut app, StandardMaterial { base_color: RED, ..default() });
        let e = part(&mut app, root, &own, team_look());
        app.update();
        app.update();
        assert_eq!(drawn(&app, e).base_color, RED, "{profile:?}");
    }
}

/// The replacement texture follows the option, on a group that is no team group too; a faction's own texture stays.
#[test]
fn the_plain_texture_is_shown_while_off() {
    let mut app = app(Profile::Fo4);
    let [coloured, plain, bump, plain_bump, faction] = std::array::from_fn(|_| app.world_mut().resource_mut::<Assets<Image>>().add(Image::default()));
    let look = PlainLook {
        colour: None,
        texture: Some(PlainTexture { coloured: coloured.clone(), plain: plain.clone() }),
        bump: Some(PlainTexture { coloured: bump.clone(), plain: plain_bump.clone() }),
    };
    let root = app.world_mut().spawn_empty().id();
    let own = material(&mut app, StandardMaterial { base_color: RED, base_color_texture: Some(coloured.clone()), normal_map_texture: Some(bump.clone()), ..default() });
    let e = part(&mut app, root, &own, look.clone());
    let captured = material(&mut app, StandardMaterial { base_color_texture: Some(faction.clone()), ..default() });
    let captured = part(&mut app, root, &captured, look);
    let textures = |app: &App, e| {
        let m = drawn(app, e);
        (m.base_color_texture, m.normal_map_texture)
    };
    app.update();
    assert_eq!(textures(&app, e), (Some(plain), Some(plain_bump)));
    assert_eq!(drawn(&app, e).base_color, RED, "not a team group: its colour is its own");
    assert_eq!(textures(&app, captured), (Some(faction), None));
    switch(&mut app, true);
    app.update();
    assert_eq!(textures(&app, e), (Some(coloured), Some(bump)));
}

#[test]
fn the_plain_texture_is_named_after_the_texture() {
    assert_eq!(plain_texture_name("RGB\\Panel.TGA"), "Panel_ntc");
    assert_eq!(plain_texture_name("panel"), "panel_ntc");
}
