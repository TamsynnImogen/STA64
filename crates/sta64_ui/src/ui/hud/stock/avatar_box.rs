//! The Fleet Operations avatar box: the picture of the local player's avatar in a corner of the HUD.
//!
//! The rule (the three Fleet Operations hooks, read from the hooks, static; Armada I, stock Armada II and Native have
//! no such box):
//!
//! - the first craft or station of the local player whose class has an `avatarBoxIcon` sets the player's avatar for the
//!   rest of the match: later ones do not replace it, and it stays when the craft is lost;
//! - the box draws that sprite over `avatarBoxIconArea`, a rectangle within `avatarBoxPanelArea`, over the pieces of
//!   `avatarBoxBackgroundPanel`. A sprite no table defines draws nothing;
//! - its tooltip is `avatarBoxTooltip`, looked up in the string table.
//!
//! STA64's own: with no avatar nothing is there, not even a part of the HUD that takes the pointer. Of craft that are
//! there at once the one with the lowest id counts (inferred: the original goes by the order they are created in). The
//! avatar is not part of a saved match, so after a load it is chosen again from the craft still there
//! (docs/todo/fix-roots-interface-keys.md).

use std::sync::Arc;

use bevy::prelude::*;
use sta_content::ContentDb;
use sta_sim::ContentKey;

use super::super::{HudFeed, model::finished};
use super::{StockBody, StockState, info::{picture, place}, node};
use crate::render::gui_sprites::GuiImage;
use crate::sim_link::SimLink;
use crate::ui::notices::Tooltip;

/// The local player's avatar: the class whose picture the box shows.
#[derive(Resource, Default)]
pub(in crate::ui::hud) struct Avatar {
    class: Option<ContentKey>,
    /// The game and the player it was chosen for.
    owner: Option<(u64, sta_sim::PlayerId)>,
    /// Whether the content has a class with an avatar at all.
    any: Option<(Arc<ContentDb>, bool)>,
}

/// The box drawn for a class, a child of the HUD's stock body.
#[derive(Component)]
pub(in crate::ui::hud) struct AvatarBox(ContentKey);

/// The class of the player's first craft with an avatar. A station counts once it stands.
fn first(feed: &HudFeed, db: &ContentDb) -> Option<ContentKey> {
    feed.view.units.iter()
        .filter(|u| u.owner == feed.player)
        .filter(|u| db.unit(u.def).is_some_and(|def| def.display.avatar.is_some() && (def.class.is_craft() || finished(u))))
        .min_by_key(|u| u.id)
        .map(|u| u.def)
}

/// Choose the avatar once per match and keep its box drawn. After `stock::refresh`, which makes the body and the list
/// of solid rectangles anew.
pub(in crate::ui::hud) fn update(
    mut commands: Commands,
    feed: Res<HudFeed>,
    link: Option<Res<SimLink>>,
    mut state: ResMut<StockState>,
    mut avatar: ResMut<Avatar>,
    bodies: Query<Entity, With<StockBody>>,
    boxes: Query<(Entity, &AvatarBox, &ChildOf)>,
) {
    let owner = Some((link.map_or(0, |l| l.game()), feed.player));
    if avatar.owner != owner {
        avatar.owner = owner;
        avatar.class = None;
    }
    let db = feed.content.as_ref();
    if let Some(db) = db {
        if avatar.any.as_ref().is_none_or(|(of, _)| !Arc::ptr_eq(of, db)) {
            let any = db.units().any(|def| def.display.avatar.is_some());
            avatar.any = Some((db.clone(), any));
            avatar.class = None;
        }
        if avatar.class.is_none() && avatar.any.as_ref().is_some_and(|a| a.1) {
            avatar.class = first(&feed, db);
        }
    }
    let body = bodies.iter().next();
    let shown = db.and_then(|db| db.unit(avatar.class?)).zip(body).filter(|_| state.layout.as_ref().is_some_and(|l| l.panel("avatarBox").is_some()));
    let mut drawn = false;
    for (entity, AvatarBox(class), parent) in &boxes {
        if shown.is_some_and(|(def, body)| def.key == *class && parent.parent() == body) {
            drawn = true;
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    let Some((def, body)) = shown else { return };
    let layout = state.layout.as_ref().expect("checked above");
    let panel = layout.panel("avatarBox").expect("checked above");
    if !drawn {
        let root = commands.spawn((AvatarBox(def.key), Pickable::IGNORE, Node::default(), ChildOf(body))).id();
        let origin = Vec2::new(panel.x, panel.y);
        for piece in layout.pieces_in("avatarBox", "avatarBoxBackgroundPanel") {
            picture(&mut commands, root, place(origin, piece.rect), &piece.name, piece.frame);
        }
        if let (Some(r), Some(avatar)) = (layout.at(origin, "avatarBoxIconArea"), &def.display.avatar) {
            let mut e = commands.spawn((node(r), GuiImage::new(&avatar.icon), ChildOf(root)));
            if let Some(tip) = &avatar.tooltip {
                e.insert((Tooltip::new(feed.texts.get_or_key(tip)), bevy::ui::RelativeCursorPosition::default()));
            }
        }
    }
    state.solid.push(panel);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::layout::StockLayout;
    use sta_content::{AvatarDef, UnitDef};
    use sta_core::EntityId;
    use sta_sim::{Fixed, PlayerId, UnitView, WorldView};

    const CFG: &str = "avatarBoxPanelArea=8 75 64 64\navatarBoxIconArea=4 6 50 40\n";

    fn db() -> Arc<ContentDb> {
        let mut b = ContentDb::builder();
        for (name, avatar) in [
            ("fx_plain", None),
            ("fx_flag", Some(AvatarDef { icon: "b_flag".into(), tooltip: Some("FLAG_TIP".into()) })),
            ("fx_late", Some(AvatarDef { icon: "b_late".into(), tooltip: None })),
        ] {
            let mut def = UnitDef::new(name, "craft");
            def.display.avatar = avatar;
            b = b.unit(def);
        }
        Arc::new(b.build().unwrap())
    }

    fn app() -> App {
        let mut app = App::new();
        let layout = StockLayout::for_aspect(&sta_content::GuiCfg::parse("t.cfg", CFG).0.layout_auto(), 4.0 / 3.0);
        let texts = sta_content::strings::StringTable::parse("\"FLAG_TIP\", \"The flag officer\"");
        app.insert_resource(HudFeed { player: PlayerId(1), content: Some(db()), texts: Arc::new(texts), ..default() })
            .insert_resource(StockState { layout: Some(layout), ..default() })
            .init_resource::<Avatar>()
            .add_systems(Update, update);
        app.world_mut().spawn(StockBody);
        app
    }

    fn show(app: &mut App, units: &[(u32, u8, &str)]) {
        let db = app.world().resource::<HudFeed>().content.clone().unwrap();
        let units = units.iter().map(|&(id, owner, name)| UnitView {
            id: EntityId(id), owner: PlayerId(owner), def: db.key(name).unwrap(),
            pos: sta_sim::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
        }).collect();
        app.world_mut().resource_mut::<HudFeed>().view = Arc::new(WorldView { units, ..default() });
        app.world_mut().resource_mut::<StockState>().solid.clear();
        app.update();
    }

    fn drawn(app: &mut App) -> Vec<(String, Option<String>)> {
        app.world_mut().query::<(&GuiImage, Option<&Tooltip>)>().iter(app.world()).map(|(i, t)| (i.names[0].clone(), t.map(|t| t.short.clone()))).collect()
    }

    #[test]
    fn the_players_first_avatar_craft_fills_the_box_for_the_match() {
        let mut app = app();
        show(&mut app, &[(1, 1, "fx_plain"), (2, 2, "fx_late")]);
        assert!(drawn(&mut app).is_empty(), "none of the player's own");
        assert!(app.world().resource::<StockState>().solid.is_empty(), "and the pointer goes to the map");
        let flag = [("b_flag".to_owned(), Some("The flag officer".to_owned()))];
        show(&mut app, &[(5, 1, "fx_flag")]);
        assert_eq!(drawn(&mut app), flag);
        assert_eq!(app.world().resource::<StockState>().solid.len(), 1);
        // A later one does not replace it, and it outlives its craft.
        show(&mut app, &[(3, 1, "fx_late"), (5, 1, "fx_flag")]);
        show(&mut app, &[(3, 1, "fx_late")]);
        assert_eq!(drawn(&mut app), flag);
    }

    #[test]
    fn the_picture_takes_the_areas_of_the_layout_and_a_new_body_gets_its_own() {
        let mut app = app();
        show(&mut app, &[(5, 1, "fx_flag")]);
        let layout = app.world().resource::<StockState>().layout.as_ref().unwrap();
        let panel = layout.panel("avatarBox").unwrap();
        let want = layout.at(Vec2::new(panel.x, panel.y), "avatarBoxIconArea").unwrap();
        let of = |app: &mut App| {
            let n = app.world_mut().query_filtered::<&Node, With<GuiImage>>().single(app.world()).unwrap().clone();
            (n.left, n.top, n.width, n.height)
        };
        let px = (Val::Px(want.x), Val::Px(want.y), Val::Px(want.w), Val::Px(want.h));
        assert_eq!(of(&mut app), px);
        let old = app.world_mut().query_filtered::<Entity, With<StockBody>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(old).despawn();
        app.world_mut().spawn(StockBody);
        show(&mut app, &[(5, 1, "fx_flag")]);
        assert_eq!(of(&mut app), px);
    }
}
