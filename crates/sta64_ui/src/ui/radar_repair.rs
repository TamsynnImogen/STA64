//! The way to the yard on the minimap: a green line from each selected craft of the player that is on its way to a repair
//! yard to that yard, and while there is one, a picture on every yard that would take the player's craft.
//!
//! Fleet Operations 4 and Roots only (read from the executable, static: their hook adds it after the dots; Fleet
//! Operations 3.x and the stock games draw no such line). The picture is drawn by [`super::radar_layers`].

use bevy::picking::Pickable;
use bevy::prelude::*;
use sta_content::{ContentDb, Profile};
use sta_sim::EntityId;

use super::radar::{RadarFeed, RadarSquare, RadarState, line_node, square_inner};
use super::radar_layers::GRID;

/// The sprite on a yard: the lookup name the engines take it by (read from the executable, static); the install's or a
/// mod's sprite table defines it or not.
pub(super) const YARD_ICON: &str = "map_repairyard";

/// Over the dots and the fog (no craft and no yard of these lines is ever out of sight), under pings and the camera's
/// outline.
pub(super) const LAYER: i32 = 2;

const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);

fn draws_the_way(profile: Profile) -> bool {
    match profile {
        Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Fo3 | Profile::Sta2Classic | Profile::Sta1Classic | Profile::Native => false,
    }
}

fn content(feed: &RadarFeed) -> Option<&ContentDb> {
    feed.content.as_deref().filter(|db| draws_the_way(db.profile()))
}

fn place(feed: &RadarFeed, id: EntityId) -> Option<Vec2> {
    feed.view.unit(id).map(|u| Vec2::new(u.pos.x.to_f32(), u.pos.z.to_f32()))
}

/// The lines, craft first, in map space (x, z).
pub(super) fn ways(feed: &RadarFeed) -> Vec<(Vec2, Vec2)> {
    if content(feed).is_none() {
        return Vec::new();
    }
    let own = |id: &EntityId| feed.selected.contains(id) && feed.view.unit(*id).is_some_and(|u| u.owner == feed.player);
    feed.view
        .producer_rows
        .iter()
        .flat_map(|row| row.repair_line.iter().copied().filter(own).filter_map(|id| place(feed, id).zip(place(feed, row.id))))
        .collect()
}

/// The yards that would take the player's craft.
pub(super) fn yards(feed: &RadarFeed) -> Vec<(EntityId, Vec2)> {
    let Some(db) = content(feed) else { return Vec::new() };
    feed.view
        .units
        .iter()
        .filter(|u| sta_sim::context::repair_yard_for(db, &feed.view, feed.player, u.id))
        .map(|u| (u.id, Vec2::new(u.pos.x.to_f32(), u.pos.z.to_f32())))
        .collect()
}

#[derive(Component)]
pub(super) struct RepairLine;

#[allow(clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    feed: Res<RadarFeed>,
    state: Res<RadarState>,
    square: Query<(Entity, &Node), (With<RadarSquare>, Without<RepairLine>)>,
    drawn: Query<(Entity, &ChildOf), With<RepairLine>>,
    mut last: Local<Vec<(Vec2, Vec2)>>,
) {
    let target = square.single().ok().zip(state.map);
    let lines: Vec<(Vec2, Vec2)> = target.map_or_else(Vec::new, |((_, node), map)| {
        let side = square_inner(node);
        ways(&feed).into_iter().map(|(a, b)| (map.to_square(a) * side, map.to_square(b) * side)).collect()
    });
    // A rebuilt square has lost its lines.
    let kept = drawn.iter().filter(|(_, parent)| target.is_some_and(|((e, _), _)| parent.parent() == e)).count();
    if *last == lines && kept == lines.len() {
        return;
    }
    for (e, _) in &drawn {
        commands.entity(e).try_despawn();
    }
    if let Some(((square, node), _)) = target {
        let width = square_inner(node).x / GRID as f32;
        for &(a, b) in &lines {
            commands.spawn((RepairLine, line_node(a, b, width), BackgroundColor(GREEN), ZIndex(LAYER), Pickable::IGNORE, ChildOf(square)));
        }
    }
    *last = lines;
}

pub(crate) struct RadarRepairPlugin;

impl Plugin for RadarRepairPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw.after(super::radar::refresh).in_set(crate::app::GameSet::Ui));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use sta_content::{UnitDef, fake};
    use sta_core::{Fixed, Vec3 as SimVec3};
    use sta_sim::view::{ProducerRow, UnitFlags};
    use sta_sim::{PlayerId, UnitView, WorldView};

    /// Seat 0's craft 1 and 2 and seat 1's craft 3, all in the line of seat 0's yard 4; seat 1 has yard 5.
    fn feed(profile: Profile, selected: &[u32]) -> RadarFeed {
        let mut yard = UnitDef::new("fx_repair", "shipyard");
        yard.hull = Fixed::from_int(100);
        yard.repair.repair_facility = Some(true);
        let mut ship = UnitDef::new("fx_ship", "craft");
        ship.movement = fake::db().unit(fake::db().key("fx_cruiser").unwrap()).unwrap().movement;
        let db = ContentDb::builder().profile(profile).features(profile.features()).unit(yard).unit(ship).build().unwrap();
        let unit = |id: u32, def: &str, owner: u8, x: f32| UnitView {
            id: EntityId(id),
            def: db.key(def).unwrap(),
            owner: PlayerId(owner),
            pos: SimVec3::from_f32([x, 0.0, 500.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: UnitFlags::SELECTABLE,
            progress: None,
        };
        let units = vec![unit(1, "fx_ship", 0, 100.0), unit(2, "fx_ship", 0, 200.0), unit(3, "fx_ship", 1, 300.0), unit(4, "fx_repair", 0, 700.0), unit(5, "fx_repair", 1, 900.0)];
        let row = ProducerRow { id: EntityId(4), repair_line: [1, 2, 3].map(EntityId).to_vec(), ..Default::default() };
        RadarFeed {
            view: Arc::new(WorldView { units, producer_rows: vec![row], ..Default::default() }),
            selected: selected.iter().copied().map(EntityId).collect(),
            content: Some(Arc::new(db)),
            ..Default::default()
        }
    }

    #[test]
    fn the_selected_craft_of_the_player_are_joined_to_their_yard_in_fo4_and_roots() {
        let at = |x: f32| Vec2::new(x, 500.0);
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let drawn = matches!(profile, Profile::FleetOps4 | Profile::Fo4);
            let feed = feed(profile, &[2, 3]);
            assert_eq!(ways(&feed), Vec::from_iter(drawn.then_some((at(200.0), at(700.0)))), "{profile:?}");
            assert_eq!(yards(&feed), Vec::from_iter(drawn.then_some((EntityId(4), at(700.0)))), "{profile:?}: the other seat's yard takes nobody");
        }
        assert_eq!(ways(&feed(Profile::Fo4, &[3])), []);
    }

    /// The yards on offer have their picture while a line is drawn, at the picture's own size over the lines.
    #[test]
    fn a_yard_has_its_picture_while_a_line_is_drawn() {
        use super::super::radar_layers::{AdditiveImage, RadarIcon, RadarTextures, Texture, update_icons};
        use sta_assets::a2fmt::spr::SpriteTable;
        let mut app = App::new();
        let mut textures = RadarTextures::default();
        textures.insert("tex_yard", Texture { width: 4, height: 4, rgba: vec![255; 64] });
        app.add_plugins(MinimalPlugins)
            .insert_resource(Assets::<Image>::default())
            .insert_resource(Assets::<AdditiveImage>::default())
            .insert_resource(textures)
            .insert_resource(crate::render::sprites::SpriteTables(Arc::new(SpriteTable::parse(b"sprite_table\n@reference=4\nmap_repairyard\ttex_yard\t0\t0\t4\t4\n"))))
            .insert_resource(RadarState { map: Some(super::super::radar::RadarMap { min: Vec2::ZERO, size: 1000.0 }), ..default() })
            .add_systems(Update, update_icons);
        app.world_mut().spawn(RadarSquare);
        for (selected, yard) in [(&[][..], None), (&[1], Some((RadarIcon::Yard(EntityId(4)), Val::Percent(3.125), LAYER))), (&[3], None)] {
            app.insert_resource(feed(Profile::Fo4, selected));
            app.update();
            let icons: Vec<_> = app.world_mut().query::<(&RadarIcon, &Node, &ZIndex)>().iter(app.world()).map(|(i, n, z)| (*i, n.width, z.0)).collect();
            assert_eq!(icons, Vec::from_iter(yard), "{selected:?}");
        }
    }

    #[test]
    fn a_line_goes_with_the_selection_and_comes_back_on_a_rebuilt_square() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, RadarRepairPlugin));
        crate::app::configure_sets(&mut app);
        let map = super::super::radar::RadarMap { min: Vec2::ZERO, size: 1000.0 };
        app.insert_resource(RadarState { map: Some(map), ..default() }).insert_resource(feed(Profile::Fo4, &[1, 2]));
        let square = || (RadarSquare, Node { width: Val::Px(100.0), height: Val::Px(100.0), ..default() });
        let first = app.world_mut().spawn(square()).id();
        let lines = |app: &mut App| {
            app.update();
            app.world_mut().query_filtered::<&Node, With<RepairLine>>().iter(app.world()).map(|n| (n.left, n.width)).collect::<Vec<_>>()
        };
        let mut two = lines(&mut app);
        two.sort_by_key(|(left, _)| format!("{left:?}"));
        assert_eq!(two.len(), 2);
        for ((left, width), (l, w)) in two.iter().zip([(10.0, 60.0), (20.0, 50.0)]) {
            let (Val::Px(left), Val::Px(width)) = (left, width) else { panic!() };
            assert!((left - l).abs() < 0.01 && (width - w).abs() < 0.01, "{two:?}");
        }
        app.world_mut().despawn(first);
        app.world_mut().spawn(square());
        assert_eq!(lines(&mut app).len(), 2);
        app.world_mut().resource_mut::<RadarFeed>().selected.clear();
        assert_eq!(lines(&mut app), []);
    }
}
