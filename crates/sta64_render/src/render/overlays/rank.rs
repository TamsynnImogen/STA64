//! The rank icon beside a ship (#1649, #1625), in the Fleet Operations games (3.x, 4 and Roots). Their hooks share the
//! routine (read from the hooks, static; not measured):
//! - **Who.** Every craft and station of the local player and its allies whose class has a rank above zero and whose
//!   owner's race gains experience ([`sta_content::ContentDb::race_earns_xp`]), hovered and selected or not; without a
//!   local player, every team's.
//! - **Look.** At full strength while hovered or selected, else at half of it.
//! - **Place.** 16 by 16, its corner [`OFFSET`] from the top left corner of the unit's box, in camera pixels.
//! - **Art.** The install's global GUI sprite table has one entry per rank ([`SPRITE`]), read at run time; a rank without
//!   one has no icon.
//!
//! Stock Armada II and Armada I have no ranks (static). The icons lie under the HUD's panels, and there are none
//! while a cineractive runs (our choices, as for the system icons).

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::helper::TransformHelper;
use bevy::ui::UiScale;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, UnitView};

use super::hover_readout::HoverReadout;
use super::readout::fleet_ops_look;
use super::{DEFAULT_RADIUS, ModelBounds, geometry};
use crate::render::gui_sprites::{self, Face, GuiImageSampling, GuiSprites};
use crate::render::units::SelectRadius;
use crate::shared::local_player::LocalPlayer;
use crate::shared::mounted::Mounted;
use crate::shared::selection::{Standing, standing};
use crate::shared::ui_profile::UiProfile;
use crate::sim_link::{ContentRes, Selection, SimEntities, SimLink};

/// The entry of rank `n` in the global GUI sprite table is this and the number (static).
pub const SPRITE: &str = "select_rank_";
/// From the box's top left corner to the icon's (static).
const OFFSET: Vec2 = Vec2::new(-18.0, -12.0);
/// The icon's edge (static).
const SIZE: f32 = 16.0;
/// The strength of the icon of a unit that is neither hovered nor selected (static).
const IDLE_STRENGTH: f32 = 0.5;
/// The ranks looked up in the table; the games' own ladders are far shorter.
const RANKS: i32 = 32;

/// The picture of each rank the install has one for.
#[derive(Resource, Default)]
pub struct RankArt {
    icons: BTreeMap<i32, Handle<Image>>,
    tried_for_mount: bool,
    /// The race's table the art was looked up with ([`gui_sprites::skin_path`]): another one reads again.
    table: Option<String>,
}

#[cfg(test)]
impl RankArt {
    /// Art with a picture for each of these ranks.
    pub(super) fn for_test(ranks: &[i32]) -> Self {
        RankArt { icons: ranks.iter().map(|&n| (n, Handle::default())).collect(), tried_for_mount: true, table: None }
    }
}

pub(super) fn load_art(mut art: ResMut<RankArt>, profile: Option<Res<UiProfile>>, mounted: Option<Res<Mounted>>, images: Option<ResMut<Assets<Image>>>, skin: Option<Res<gui_sprites::GuiSkin>>) {
    let (Some(mounted), Some(mut images)) = (mounted.filter(|_| fleet_ops_look(profile.as_deref())), images) else {
        if art.tried_for_mount {
            *art = RankArt::default();
        }
        return;
    };
    let path = gui_sprites::skin_path(skin.as_deref());
    if art.tried_for_mount && !mounted.is_changed() && art.table == path {
        return;
    }
    let table = gui_sprites::InterfaceTables::read(&mounted.0, path.as_deref());
    let mut cache = GuiSprites::default();
    let icons = (1..=RANKS)
        .filter_map(|n| {
            let Face { pixels, w, h } = Face::of(table.sprite(&format!("{SPRITE}{n}"))?, &mounted.0, &mut cache)?;
            Some((n, images.add(gui_sprites::face_image(pixels, w, h, GuiImageSampling::Linear))))
        })
        .collect();
    *art = RankArt { icons, tried_for_mount: true, table: path };
}

/// The rank icon of a unit.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RankIcon {
    pub unit: EntityId,
}

/// The rank a unit shows an icon for.
fn shown_rank(view: &sta_sim::WorldView, content: &sta_content::ContentDb, local: Option<sta_sim::PlayerId>, u: &UnitView) -> Option<i32> {
    let level = content.unit(u.def)?.rank.as_ref()?.level;
    let race = view.appearance.faction(u.owner).unwrap_or_default();
    let friend = local.is_none_or(|p| matches!(standing(view, p, u.owner), Standing::Own | Standing::Ally));
    (level > 0 && friend && !u.flags.contains(UnitFlags::DYING) && content.race_earns_xp(race)).then_some(level)
}

/// What decides which units show an icon, and how strong it is.
#[derive(SystemParam)]
pub(super) struct Who<'w> {
    profile: Option<Res<'w, UiProfile>>,
    readout: Res<'w, HoverReadout>,
    cine: Option<Res<'w, crate::shared::run::CineractiveState>>,
    content: Option<Res<'w, ContentRes>>,
    local: Option<Res<'w, LocalPlayer>>,
    selection: Res<'w, Selection>,
}

/// The nodes of the icons.
type IconQuery<'w, 's> = Query<'w, 's, (Entity, &'static RankIcon, &'static mut Node, &'static mut ImageNode)>;

#[allow(clippy::too_many_arguments)]
pub(super) fn sync_icons(
    mut commands: Commands,
    who: Who,
    art: Res<RankArt>,
    ui_scale: Option<Res<UiScale>>,
    link: Res<SimLink>,
    ents: Res<SimEntities>,
    cam: Query<(Entity, &Camera, &Projection), crate::shared::camera::MainCamera>,
    parents: Query<(Option<&ModelBounds>, Option<&SelectRadius>)>,
    helper: TransformHelper,
    mut existing: IconQuery,
) {
    let mut want: BTreeMap<RankIcon, (Node, Handle<Image>, Color)> = BTreeMap::new();
    if !art.icons.is_empty()
        && fleet_ops_look(who.profile.as_deref())
        && !crate::shared::run::cutscene_running(who.cine)
        && let Some(content) = who.content.as_deref()
        && let Ok((cam_entity, camera, projection)) = cam.single()
        && let (Some(size), Ok(transform)) = (camera.logical_viewport_size(), helper.compute_global_transform(cam_entity))
    {
        let origin = camera.logical_viewport_rect().map_or(Vec2::ZERO, |r| r.min);
        let clip = projection.get_clip_from_view() * transform.to_matrix().inverse();
        let ui = ui_scale.map_or(1.0, |s| s.0).max(1e-3);
        let view = link.curr();
        let local = who.local.as_ref().and_then(|l| l.0);
        for u in &view.units {
            let Some(picture) = shown_rank(view, &content.0, local, u).and_then(|rank| art.icons.get(&rank)) else { continue };
            // Only a drawn unit has a root: what the player does not see has none.
            let Some(&root) = ents.0.get(&u.id) else { continue };
            let (Ok(world), Ok((bounds, radius))) = (helper.compute_global_transform(root), parents.get(root)) else { continue };
            let bounds = bounds.copied().unwrap_or_else(|| ModelBounds::fallback(radius.map_or(DEFAULT_RADIUS, |r| r.0)));
            let Some((b, _)) = geometry::project(bounds, world.to_matrix(), clip, size) else { continue };
            let at = (b.min + origin + OFFSET) / ui;
            let node = Node {
                position_type: PositionType::Absolute,
                left: Val::Px(at.x),
                top: Val::Px(at.y),
                width: Val::Px(SIZE / ui),
                height: Val::Px(SIZE / ui),
                ..default()
            };
            let k = if who.readout.unit == Some(u.id) || who.selection.0.contains(&u.id) { 1.0 } else { IDLE_STRENGTH };
            want.insert(RankIcon { unit: u.id }, (node, picture.clone(), Color::srgb(k, k, k)));
        }
    }
    let mut have = BTreeSet::new();
    for (e, icon, mut node, mut image) in &mut existing {
        let Some((at, picture, colour)) = want.get(icon).filter(|_| have.insert(*icon)) else {
            commands.entity(e).try_despawn();
            continue;
        };
        node.set_if_neq(at.clone());
        if image.image != *picture || image.color != *colour {
            image.image = picture.clone();
            image.color = *colour;
        }
    }
    for (icon, (node, picture, colour)) in want {
        if !have.contains(&icon) {
            let image = ImageNode { image: picture, color: colour, ..default() };
            commands.spawn((Name::new("rank icon"), icon, node, image, GlobalZIndex(-1), bevy::picking::Pickable::IGNORE));
        }
    }
}
