//! The rank icon beside a ship (#1649, #1625), in the Fleet Operations games (3.x, 4 and Roots). Their hooks share the
//! routine (read from the hooks, static; not measured):
//! - **Who.** Every craft and station of the local player and its allies whose class has a rank above zero and whose
//!   owner's race gains experience ([`sta_content::ContentDb::race_earns_xp`]), hovered and selected or not; without a
//!   local player, every team's.
//! - **Look.** At full strength while hovered or selected, else at half of it.
//! - **Place.** 16 by 16, its corner [`OFFSET`] from the top left corner of the unit's box, in camera pixels.
//! - **Art.** The install's global GUI sprite table has one entry per rank ([`SPRITE`]), read at run time; a rank without
//!   one has no icon. An entry that names an animation plays it (read from the executables, static), at the table's
//!   own length on the sprites' clock, as every interface picture does ([`gui_sprites`], whose pace and phase are
//!   measured on buttons).
//!
//! Stock Armada II and Armada I have no ranks (static). The icons lie under the HUD's panels, and there are none
//! while a cineractive runs (our choices, as for the system icons).

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::transform::helper::TransformHelper;
use bevy::ui::UiScale;
use sta_assets::a2fmt::spr::Animation;
use sta_assets::spr_anim;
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
    icons: BTreeMap<i32, Icon>,
    tried_for_mount: bool,
    /// The race's table the art was looked up with ([`gui_sprites::skin_path`]): another one reads again.
    table: Option<String>,
}

/// One rank's picture.
struct Icon {
    picture: Handle<Image>,
    moving: Option<Moving>,
}

/// An icon whose entry names animations: its page, its rectangle there and the frames cut so far, by the texels the
/// rectangle has moved.
struct Moving {
    page: std::sync::Arc<sta_assets::Rgba>,
    rect: Rect,
    anims: Vec<Animation>,
    frames: BTreeMap<[i32; 2], Handle<Image>>,
}

impl Icon {
    /// The picture at `seconds` of the sprites' clock; `None` while it cannot be cut.
    fn at(&mut self, seconds: f32, images: Option<&mut Assets<Image>>) -> Handle<Image> {
        let (Some(moving), Some(images)) = (self.moving.as_mut(), images) else { return self.picture.clone() };
        let offset = moving.anims.iter().fold(Vec2::ZERO, |at, a| at + Vec2::from_array(spr_anim::offset_of(spr_anim::value(a, seconds, spr_anim::LOOP))));
        let shift = (offset * Vec2::new(moving.page.width as f32, moving.page.height as f32)).round();
        if shift == Vec2::ZERO || !shift.is_finite() {
            return self.picture.clone();
        }
        if let Some(frame) = moving.frames.get(&[shift.x as i32, shift.y as i32]) {
            return frame.clone();
        }
        let Some(Face { pixels, w, h }) = Face::moved(&moving.page, moving.rect, shift) else { return self.picture.clone() };
        let frame = images.add(gui_sprites::face_image(pixels, w, h, GuiImageSampling::Linear));
        moving.frames.insert([shift.x as i32, shift.y as i32], frame.clone());
        frame
    }
}

#[cfg(test)]
impl RankArt {
    /// Art with a picture for each of these ranks.
    pub(super) fn for_test(ranks: &[i32]) -> Self {
        RankArt { icons: ranks.iter().map(|&n| (n, Icon { picture: Handle::default(), moving: None })).collect(), tried_for_mount: true, table: None }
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
            let sprite = table.sprite(&format!("{SPRITE}{n}"))?;
            let Face { pixels, w, h } = Face::of(sprite, &mounted.0, &mut cache)?;
            let picture = images.add(gui_sprites::face_image(pixels, w, h, GuiImageSampling::Linear));
            let anims: Vec<Animation> = sprite.anims.iter().filter_map(|id| table.animation(id).cloned()).collect();
            let moving = (!anims.is_empty())
                .then(|| Face::page_of(sprite, &mounted.0, &mut cache))
                .flatten()
                .map(|(page, rect)| Moving { page, rect, anims, frames: BTreeMap::new() });
            Some((n, Icon { picture, moving }))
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
    mut art: ResMut<RankArt>,
    mut images: Option<ResMut<Assets<Image>>>,
    clock: crate::render::sprites::SpriteClock,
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
        let seconds = clock.seconds();
        for u in &view.units {
            let Some(icon) = shown_rank(view, &content.0, local, u).and_then(|rank| art.icons.get_mut(&rank)) else { continue };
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
            let picture = icon.at(seconds, images.as_deref_mut());
            want.insert(RankIcon { unit: u.id }, (node, picture, Color::srgb(k, k, k)));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A rank mark whose entry names an animation shows the animation's frames, one after the other.
    #[test]
    fn an_animated_rank_mark_moves_and_a_plain_one_does_not() {
        let root = std::env::temp_dir().join(format!("sta64-rank-anim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("sprites")).unwrap();
        std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
        std::fs::write(
            data.join("sprites/gui_global.spr"),
            b"@referenceWidth=8\n@referenceHeight=4\nselect_rank_1 marks 0 0 4 4 @anim=two\nselect_rank_2 marks 0 0 4 4\n@animation two\noffset 2 1.0 step\n@reference=8\n@keyframes\n0 0 0\n0.5 4 0\n",
        )
        .unwrap();
        // An 8 x 4 picture: the left half blue, the right half red (TGA stores blue first).
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16]) = (2, 8, 4, 24);
        for _ in 0..4 {
            for x in 0..8 {
                tga.extend(if x < 4 { [255u8, 0, 0] } else { [0, 0, 255] });
            }
        }
        std::fs::write(data.join("textures/rgb/marks.tga"), tga).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<RankArt>()
            .insert_resource(UiProfile::FleetOps)
            .insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
            .add_systems(Update, load_art);
        app.update();
        let colour = |app: &mut App, rank: i32, seconds: f32| {
            app.world_mut().resource_scope(|world, mut art: Mut<RankArt>| {
                let mut images = world.resource_mut::<Assets<Image>>();
                let picture = art.icons.get_mut(&rank).expect("the rank has art").at(seconds, Some(&mut images));
                images.get(&picture).unwrap().data.as_ref().unwrap()[..3].to_vec()
            })
        };
        let (blue, red) = (vec![0, 0, 255], vec![255, 0, 0]);
        assert_eq!([0.1, 0.7, 1.1].map(|t| colour(&mut app, 1, t)), [blue.clone(), red, blue.clone()]);
        assert_eq!([0.1, 0.7].map(|t| colour(&mut app, 2, t)), [blue.clone(), blue]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
