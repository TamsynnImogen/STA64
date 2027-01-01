//! Armada II readout extra (issue 1046, follow-up of the bars in [`super::readout`]): the control-group
//! number. Drawn in the Armada II look ([`super::armada2_look`]) and in the Fleet Operations games
//! ([`readout::fleet_ops_look`]).
//!
//! Rules (grades as in [`super::readout`]: "static" is read from the Armada II executable):
//! - Shown for a unit that is hovered, or selected, whatever the hover fade [static]. A class with the
//!   ODF key `is_starbase` is skipped unless it is itself the hovered unit [static].
//! - The Fleet Operations games (3.x, 4 and Roots) draw it for selected units only, stations included; hovering alone
//!   shows none [static, the three games' code agrees; not measured]. Place, colour and digit as below.
//! - Position: its top left corner sits one quarter of the box width right of the box's right edge and
//!   one quarter of its height above its top edge, in camera pixels [static].
//! - Colour: the digit's colour is a constant of the engine [static]; see [`NUMBER_COLOUR`].
//! - The number is the digit of the unit's group ([`group_digit`]), so the group of the zero key shows 0 and none has two
//!   digits [static]; a unit in no group shows none. A unit belongs to ONE group: binding it to another removes it
//!   from the first (measured, frame, modded bench, one observation; `input/select.rs` binds so), so the
//!   first-of-several rule below never applies. It is drawn when the unit is selected, hovered or both, at the top
//!   right of its selection mark (measured, frame, modded bench: the three cases at one window size, the placement at
//!   two). Two selected units in different groups each show their own digit (one observation).
//! - Font: the default text role of the stock font rule ([`StockRole::Default`]), top left justified
//!   [static]. Where the rule does not hold (an install without the stock role fonts) the digit keeps
//!   the mod's sprite font at a fixed size: INTERIM, fallback only.
//! - Backing: the install's own sprite ([`BACKING_SPRITE`]) under the digit, stretched to the size of its text and one
//!   pixel wider to the left, in the fixed blue [`BACKING_TINT`], whatever the hover fade [static]. STA64 draws the
//!   sprite over the frame, as the other icons here; the original's sprite adds to it. Without the sprite, or without the
//!   mod's sprite font, a solid box ([`BACKING`]) stands in.
//! - The damaged-system icons are in [`super::systems`].

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::helper::TransformHelper;
use bevy::ui::UiScale;
use sta_sim::EntityId;

use super::{DEFAULT_RADIUS, ModelBounds, armada2_look, geometry, readout};
use super::hover_readout::HoverReadout;
use crate::shared::selection::{ControlGroups, group_digit};
use crate::render::gui_sprites::{self, Face, GuiImageSampling, GuiSprites};
use crate::shared::mounted::Mounted;
use crate::render::units::SelectRadius;
use crate::sim_link::{ContentRes, Selection, SimEntities, SimLink};
use crate::shared::ui_profile::UiProfile;
use crate::render::sprite_font::{SpriteText, SpriteTextStyle, StockRoleMark, sprite_text};
use crate::render::stock_font::StockRole;

/// The digit's backing in the global GUI sprite table [static].
const BACKING_SPRITE: &str = "group_background";

/// The colour the backing sprite is drawn in: the engine's blue at a strength of 0.7 [static].
const BACKING_TINT: Color = Color::srgb(0.0, 0.0, 0.7);

/// The backing without the sprite: the info panel's own, solid.
pub const BACKING: Color = Color::BLACK;

/// The backing's picture, where the look has one and the install defines it.
#[derive(Resource, Default)]
pub struct GroupArt {
    backing: Option<Handle<Image>>,
    tried_for_mount: bool,
    /// The race's table the art was looked up with ([`gui_sprites::skin_path`]): another one reads again.
    table: Option<String>,
}

pub(super) fn load_art(mut art: ResMut<GroupArt>, profile: Option<Res<UiProfile>>, mounted: Option<Res<Mounted>>, images: Option<ResMut<Assets<Image>>>, skin: Option<Res<gui_sprites::GuiSkin>>) {
    let (Some(mounted), Some(mut images)) = (mounted.filter(|_| readout::bars_look(profile.as_deref())), images) else {
        if art.tried_for_mount {
            *art = GroupArt::default();
        }
        return;
    };
    let path = gui_sprites::skin_path(skin.as_deref());
    if art.tried_for_mount && !mounted.is_changed() && art.table == path {
        return;
    }
    let table = gui_sprites::InterfaceTables::read(&mounted.0, path.as_deref());
    let backing = table.sprite(BACKING_SPRITE).and_then(|s| {
        let mut cache = GuiSprites::default();
        let Face { pixels, w, h } = Face::of(s, &mounted.0, &mut cache)?;
        let sampling = gui_sprites::sampling_of(s, GuiImageSampling::Nearest, &mounted.0, &mut cache);
        Some(images.add(gui_sprites::face_image(pixels, w, h, sampling)))
    });
    *art = GroupArt { backing, tried_for_mount: true, table: path };
}

/// The text colour of the number [static].
pub const NUMBER_COLOUR: Color = Color::srgb(0.8, 0.7, 0.2);

/// The root of one group-number node, a UI node placed over the unit's projected box.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GroupNumber {
    pub unit: EntityId,
}

/// The backing of a unit's group number: a node of its own under the digit's, which the text sizes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupBacking {
    pub unit: EntityId,
}

/// The digit of the control group `id` is in, if any; the first when it is in several [interim].
pub fn group_number(groups: &ControlGroups, id: EntityId) -> Option<u8> {
    groups.groups.iter().position(|g| g.contains(&id)).map(|n| group_digit(n as u8))
}

/// Whether unit `id` shows its group number: hovered, or selected and not a starbase class [static].
pub fn shows_group(readout: &HoverReadout, id: EntityId, selected: bool, starbase: bool) -> bool {
    readout.unit == Some(id) || (selected && !starbase)
}

/// Where the number's top left corner goes for a unit box [static].
pub fn group_anchor(b: Rect) -> Vec2 {
    Vec2::new(b.max.x + (b.width() / 4.0).trunc(), b.min.y - (b.height() / 4.0).trunc())
}

/// The units that show a number this frame, with the number.
pub fn decide(
    readout: &HoverReadout,
    selection: &[EntityId],
    groups: &ControlGroups,
    exists: &dyn Fn(EntityId) -> bool,
    starbase: &dyn Fn(EntityId) -> bool,
) -> BTreeMap<EntityId, u8> {
    let candidates: BTreeSet<EntityId> = selection.iter().copied().chain(readout.unit).collect();
    candidates
        .into_iter()
        .filter(|&id| exists(id) && shows_group(readout, id, selection.contains(&id), starbase(id)))
        .filter_map(|id| group_number(groups, id).map(|n| (id, n)))
        .collect()
}

/// [`decide`] for the Fleet Operations games: the selected units, stations included, and no other [static].
pub fn decide_fleet_ops(selection: &[EntityId], groups: &ControlGroups, exists: &dyn Fn(EntityId) -> bool) -> BTreeMap<EntityId, u8> {
    selection.iter().filter(|&&id| exists(id)).filter_map(|&id| group_number(groups, id).map(|n| (id, n))).collect()
}

/// One number's place on screen, in camera pixels, and its digit.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub pos: Vec2,
    pub text: String,
}

/// The nodes of the numbers.
pub type ExtraQuery<'w, 's> = Query<'w, 's, (Entity, &'static GroupNumber, &'static mut Node, &'static mut SpriteText)>;

/// Bring the UI nodes in line with `want`, keeping the ones that stay. `ui_scale` converts camera
/// pixels to UI pixels.
pub fn reconcile(commands: &mut Commands, existing: &mut ExtraQuery, want: &BTreeMap<GroupNumber, Placed>, ui_scale: f32) {
    let mut have = BTreeSet::new();
    for (e, x, mut node, mut text) in existing.iter_mut() {
        let Some(p) = want.get(x).filter(|_| have.insert(*x)) else {
            commands.entity(e).try_despawn();
            continue;
        };
        let (left, top) = (Val::Px(p.pos.x / ui_scale), Val::Px(p.pos.y / ui_scale));
        if node.left != left {
            node.left = left;
        }
        if node.top != top {
            node.top = top;
        }
        if text.text != p.text {
            text.text = p.text.clone();
        }
    }
    for (x, p) in want {
        if have.contains(x) {
            continue;
        }
        let node = Node { position_type: PositionType::Absolute, left: Val::Px(p.pos.x / ui_scale), top: Val::Px(p.pos.y / ui_scale), ..default() };
        commands.spawn((
            Name::new("group number"),
            *x,
            node,
            BackgroundColor(BACKING),
            sprite_text(p.text.clone(), 16.0, NUMBER_COLOUR),
            SpriteTextStyle { native: true, ..default() },
            StockRoleMark::new(StockRole::Default),
        ));
    }
}

/// Lay the backing sprite under every digit the sprite font has sized, `pixel` being a camera pixel in UI pixels. The
/// digit's own box is clear where the sprite stands in for it. A digit made this frame has its backing in the next.
pub(super) fn sync_backings(
    mut commands: Commands,
    art: Res<GroupArt>,
    ui_scale: Option<Res<UiScale>>,
    mut digits: Query<(&GroupNumber, &Node, &mut BackgroundColor), Without<GroupBacking>>,
    mut backings: Query<(Entity, &GroupBacking, &mut Node), Without<GroupNumber>>,
) {
    let pixel = 1.0 / ui_scale.map_or(1.0, |s| s.0).max(1e-3);
    let mut want: BTreeMap<EntityId, Node> = BTreeMap::new();
    for (digit, node, mut own) in &mut digits {
        let sized = match (&art.backing, node.left, node.top, node.width, node.height) {
            (Some(_), Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) => Some(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left - pixel),
                top: Val::Px(top),
                width: Val::Px(width + pixel),
                height: Val::Px(height),
                ..default()
            }),
            _ => None,
        };
        own.set_if_neq(BackgroundColor(if sized.is_some() { Color::NONE } else { BACKING }));
        want.extend(sized.map(|node| (digit.unit, node)));
    }
    for (e, backing, mut node) in &mut backings {
        match want.remove(&backing.unit) {
            Some(at) => {
                node.set_if_neq(at);
            }
            None => commands.entity(e).try_despawn(),
        }
    }
    let Some(picture) = &art.backing else { return };
    for (unit, node) in want {
        let image = ImageNode { image: picture.clone(), color: BACKING_TINT, image_mode: NodeImageMode::Stretch, ..default() };
        commands.spawn((Name::new("group number backing"), GroupBacking { unit }, node, image, ZIndex(-1), bevy::picking::Pickable::IGNORE));
    }
}

/// The optional inputs of [`sync_extras`], in one parameter.
#[derive(SystemParam)]
pub(super) struct ExtraConfig<'w> {
    content: Option<Res<'w, ContentRes>>,
    cine: Option<Res<'w, crate::shared::run::CineractiveState>>,
    ui_scale: Option<Res<'w, UiScale>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn sync_extras(
    mut commands: Commands,
    profile: Option<Res<UiProfile>>,
    readout: Res<HoverReadout>,
    selection: Res<Selection>,
    groups: Option<Res<ControlGroups>>,
    cfg: ExtraConfig,
    link: Res<SimLink>,
    ents: Res<SimEntities>,
    cam: Query<(Entity, &Camera, &Projection), crate::shared::camera::MainCamera>,
    parents: Query<(Option<&ModelBounds>, Option<&SelectRadius>)>,
    helper: TransformHelper,
    mut existing: ExtraQuery,
) {
    let ExtraConfig { content, cine, ui_scale } = cfg;
    let mut want: BTreeMap<GroupNumber, Placed> = BTreeMap::new();
    let mut scale = 1.0;
    let fleet_ops = readout::fleet_ops_look(profile.as_deref());
    if (fleet_ops || armada2_look(profile.as_deref()))
        && !crate::shared::run::cutscene_running(cine)
        && let Some(groups) = groups.as_deref()
        && let Ok((cam_entity, camera, projection)) = cam.single()
        && let (Some(size), Ok(transform)) = (camera.logical_viewport_size(), helper.compute_global_transform(cam_entity))
    {
        let origin = camera.logical_viewport_rect().map_or(Vec2::ZERO, |r| r.min);
        let clip = projection.get_clip_from_view() * transform.to_matrix().inverse();
        scale = ui_scale.map_or(1.0, |s| s.0).max(1e-3);
        let exists = |id| link.curr().unit(id).is_some();
        let decided = if fleet_ops {
            decide_fleet_ops(&selection.0, groups, &exists)
        } else {
            decide(&readout, &selection.0, groups, &exists, &|id| link.curr().unit(id).is_some_and(|u| readout::is_starbase(content.as_deref(), u.def)))
        };
        for (id, n) in decided {
            let Some(&root) = ents.0.get(&id) else { continue };
            let Ok(world) = helper.compute_global_transform(root) else { continue };
            let Ok((bounds, radius)) = parents.get(root) else { continue };
            let bounds = bounds.copied().unwrap_or_else(|| ModelBounds::fallback(radius.map_or(DEFAULT_RADIUS, |r| r.0)));
            let Some((b, _)) = geometry::project(bounds, world.to_matrix(), clip, size) else { continue };
            let b = Rect { min: b.min + origin, max: b.max + origin };
            want.insert(GroupNumber { unit: id }, Placed { pos: group_anchor(b), text: n.to_string() });
        }
    }
    reconcile(&mut commands, &mut existing, &want, scale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use sta_sim::PlayerId;

    fn hov(unit: u32, fade: f32) -> HoverReadout {
        HoverReadout { unit: Some(EntityId(unit)), team: Some(PlayerId(1)), fade }
    }

    fn groups_with(n: usize, ids: &[u32]) -> ControlGroups {
        let mut g = ControlGroups::default();
        g.groups[n] = ids.iter().map(|i| EntityId(*i)).collect();
        g
    }

    const EXISTS: fn(EntityId) -> bool = |_| true;
    const NOT_STARBASE: fn(EntityId) -> bool = |_| false;

    #[test]
    fn the_group_number_is_the_units_group() {
        let g = groups_with(2, &[7, 8]);
        assert_eq!(group_number(&g, EntityId(7)), Some(3));
        assert_eq!(group_number(&g, EntityId(9)), None);
        // In several groups: the first.
        let mut g = groups_with(2, &[7]);
        g.groups[4] = vec![EntityId(7)];
        assert_eq!(group_number(&g, EntityId(7)), Some(3));
    }

    #[test]
    fn group_number_shows_for_selected_or_hovered_regardless_of_the_fade() {
        let g = groups_with(0, &[1, 2, 3]);
        // Selected, nothing hovered, fade 0: still shown.
        let out = decide(&HoverReadout::default(), &[EntityId(1)], &g, &EXISTS, &NOT_STARBASE);
        assert_eq!(out.get(&EntityId(1)), Some(&1));
        // Hovered, not selected, fade 0.1: shown.
        let out = decide(&hov(2, 0.1), &[], &g, &EXISTS, &NOT_STARBASE);
        assert_eq!(out.get(&EntityId(2)), Some(&1));
        // Neither selected nor hovered (unit 3 is in the group): absent.
        let out = decide(&hov(2, 1.0), &[EntityId(1)], &g, &EXISTS, &NOT_STARBASE);
        assert!(!out.contains_key(&EntityId(3)));
        // Selected or hovered but in no group: absent.
        assert!(decide(&hov(5, 1.0), &[EntityId(4)], &g, &EXISTS, &NOT_STARBASE).is_empty());
    }

    #[test]
    fn a_starbase_class_shows_its_group_only_when_hovered() {
        let g = groups_with(0, &[1]);
        let all = |_: EntityId| true;
        assert!(decide(&HoverReadout::default(), &[EntityId(1)], &g, &EXISTS, &all).is_empty(), "selected starbase");
        assert_eq!(decide(&hov(1, 0.0), &[EntityId(1)], &g, &EXISTS, &all).len(), 1, "hovered starbase");
    }

    #[test]
    fn the_anchor_follows_the_box() {
        let b = Rect { min: Vec2::new(100.0, 50.0), max: Vec2::new(180.0, 130.0) };
        assert_eq!(group_anchor(b), Vec2::new(200.0, 30.0));
    }

    #[test]
    fn the_group_of_the_zero_key_shows_zero() {
        assert_eq!(group_number(&groups_with(8, &[7]), EntityId(7)), Some(9));
        assert_eq!(group_number(&groups_with(9, &[7]), EntityId(7)), Some(0));
    }

    /// The backing sprite is as large as the digit's text and a pixel wider on the left, follows it, and goes with it;
    /// the solid box shows only where there is no sprite or no sized text.
    #[test]
    fn the_backing_sprite_lies_under_the_sized_digit() {
        let mut world = World::new();
        world.insert_resource(UiScale(2.0));
        world.insert_resource(GroupArt { backing: Some(Handle::default()), tried_for_mount: true, table: None });
        let node = |width| Node { left: Val::Px(50.0), top: Val::Px(20.0), width, height: Val::Px(9.0), ..default() };
        let sized = world.spawn((GroupNumber { unit: EntityId(1) }, node(Val::Px(7.0)), BackgroundColor(BACKING))).id();
        let unsized_ = world.spawn((GroupNumber { unit: EntityId(2) }, node(Val::Auto), BackgroundColor(BACKING))).id();
        let backings = |world: &mut World| {
            world.run_system_once(sync_backings).unwrap();
            let mut q = world.query::<(&GroupBacking, &Node, &ImageNode)>();
            q.iter(world).map(|(b, n, i)| (b.unit.0, n.left, n.top, n.width, n.height, i.color)).collect::<Vec<_>>()
        };
        let px = Val::Px;
        assert_eq!(backings(&mut world), [(1, px(49.5), px(20.0), px(7.5), px(9.0), BACKING_TINT)]);
        assert_eq!(world.get::<BackgroundColor>(sized).unwrap().0, Color::NONE);
        assert_eq!(world.get::<BackgroundColor>(unsized_).unwrap().0, BACKING);
        world.get_mut::<Node>(sized).unwrap().left = px(80.0);
        assert_eq!(backings(&mut world).iter().map(|b| b.1).collect::<Vec<_>>(), [px(79.5)], "one, moved along");
        world.resource_mut::<GroupArt>().backing = None;
        assert!(backings(&mut world).is_empty());
        assert_eq!(world.get::<BackgroundColor>(sized).unwrap().0, BACKING, "no sprite: the solid box");
    }

    #[test]
    fn nodes_follow_what_is_wanted() {
        let mut app = App::new();
        let one = GroupNumber { unit: EntityId(1) };
        let two = GroupNumber { unit: EntityId(2) };
        let placed = |text: &str, x: f32| Placed { pos: Vec2::new(x, 10.0), text: text.into() };
        let run = |app: &mut App, want: BTreeMap<GroupNumber, Placed>| {
            app.world_mut().run_system_once(move |mut c: Commands, mut q: ExtraQuery| reconcile(&mut c, &mut q, &want, 1.0)).unwrap();
            app.world_mut().flush();
        };
        let count = |app: &mut App| app.world_mut().query::<&GroupNumber>().iter(app.world()).count();
        run(&mut app, BTreeMap::from([(one, placed("3", 5.0)), (two, placed("2", 6.0))]));
        assert_eq!(count(&mut app), 2);
        // The digit is text of the stock font rule's default role (it takes the rule where the rule holds).
        let mut marks = app.world_mut().query::<&StockRoleMark>();
        assert!(marks.iter(app.world()).all(|m| m.role == Some(StockRole::Default)));
        assert_eq!(marks.iter(app.world()).count(), 2);
        run(&mut app, BTreeMap::from([(one, placed("4", 7.0))]));
        assert_eq!(count(&mut app), 1, "the other number is gone, this one stays");
        let mut q = app.world_mut().query::<(&Node, &SpriteText)>();
        let (n, t) = q.single(app.world()).unwrap();
        assert_eq!((t.text.as_str(), n.left), ("4", Val::Px(7.0)));
        // Every digit sits on its solid backing box until the sprite is there.
        let mut backs = app.world_mut().query::<(&GroupNumber, &BackgroundColor)>();
        assert!(backs.iter(app.world()).all(|(_, b)| b.0 == BACKING && b.0.alpha() == 1.0));
        assert_eq!(backs.iter(app.world()).count(), 1);
        run(&mut app, BTreeMap::new());
        assert_eq!(count(&mut app), 0);
    }
}
