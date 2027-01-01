//! The seven layer slots of an Armada I bridge, drawn in order over the frame.

use std::sync::Arc;

use bevy::image::CompressedImageFormats;
use bevy::picking::Pickable;
use bevy::prelude::*;
use sta_assets::a2fmt::spr::{Animation, Skip};
use sta_assets::spr_anim::{self, SpriteBlend};

use super::{BridgeState, GuiImageSampling, GuiSprites, SceneFit, WINDOW_KEY, absolute, gui_sprites};
use crate::clock::AnimClock;
use crate::shared::movies::{BridgeScreen, MoviesPlaying};
use crate::sim_link::SimLink;
use crate::ui::hud::stock::layout::StockLayout;
use crate::ui::radar_layers::AdditiveImage;

#[derive(Debug)]
pub(super) struct Layer {
    destination: [f32; 4],
    pub(super) image: Handle<Image>,
    crop: Rect,
    size: Vec2,
    additive: bool,
    animations: Vec<Animation>,
}

pub(super) fn load(
    prefix: &str,
    layout: &StockLayout,
    table: &gui_sprites::InterfaceTables,
    vfs: &sta_vfs::Vfs,
    images: &mut Assets<Image>,
    cache: &mut GuiSprites,
) -> Vec<Arc<Layer>> {
    (0..7)
        .filter_map(|index| {
            let key = format!("{prefix}bridgeLayer{index}");
            let r = layout.raw_rect(&format!("{key}Rect"))?;
            if r.w <= 0 || r.h <= 0 {
                return None;
            }
            let fallback = format!("bridge_layer_{index}");
            let name = layout.name(&format!("{key}Sprite")).unwrap_or(&fallback);
            let mut sprite = table.sprite(name)?.clone();
            let additive = spr_anim::sprite_blend(&sprite.material) == SpriteBlend::Add;
            if !additive && !matches!(sprite.skip, Skip::Colour(_)) {
                sprite.skip = Skip::Colour(WINDOW_KEY);
            }
            // An added layer has no alpha to settle; the others take theirs as the frame does.
            let (image, size) = if additive {
                gui_sprites::page(&sprite, GuiImageSampling::Nearest, vfs, cache, images, CompressedImageFormats::empty())?
            } else {
                gui_sprites::interface_page(&sprite, GuiImageSampling::Nearest, vfs, cache, images, CompressedImageFormats::empty())?
            };
            let crop = gui_sprites::crop(&sprite, size)?;
            let animations = sprite.anims.iter().filter_map(|id| table.animation(id).cloned()).collect();
            Some(Arc::new(Layer {
                destination: [r.x as f32, r.y as f32, r.w as f32, r.h as f32],
                image,
                crop,
                size: size.as_vec2(),
                additive,
                animations,
            }))
        })
        .collect()
}

impl Layer {
    fn crop_at(&self, seconds: f32) -> Rect {
        let offset = self.animations.iter().fold(Vec2::ZERO, |offset, animation| {
            offset + Vec2::from_array(spr_anim::offset_of(spr_anim::value(animation, seconds, spr_anim::LOOP)))
        });
        let shift = (offset * self.size).round();
        let crop = Rect::from_corners(self.crop.min + shift, self.crop.max + shift);
        if shift.is_finite() && crop.min.cmpge(Vec2::ZERO).all() && crop.max.cmple(self.size).all() {
            crop
        } else {
            self.crop
        }
    }

    fn uv(&self, crop: Rect) -> Vec4 {
        let min = crop.min / self.size;
        let extent = crop.size() / self.size;
        Vec4::new(min.x, min.y, extent.x, extent.y)
    }
}

#[derive(Component)]
pub(super) struct Playback(Arc<Layer>);

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layers: &[Arc<Layer>],
    fit: SceneFit,
    window: Vec2,
    mut materials: Option<&mut Assets<AdditiveImage>>,
) {
    for layer in layers {
        if layer.additive && materials.is_none() {
            continue;
        }
        let mut entity = commands.spawn((absolute(fit.place(layer.destination), window), Pickable::IGNORE, ChildOf(root)));
        if let Some(materials) = materials.as_deref_mut().filter(|_| layer.additive) {
            entity.insert(MaterialNode(materials.add(AdditiveImage { rect: layer.uv(layer.crop), image: layer.image.clone(), tint: Vec4::ZERO })));
        } else {
            entity.insert(ImageNode { image: layer.image.clone(), rect: Some(layer.crop), image_mode: NodeImageMode::Stretch, ..default() });
        }
        if !layer.animations.is_empty() {
            entity.insert(Playback(layer.clone()));
        }
    }
}

#[derive(Default)]
pub(super) struct LayerClock {
    start: Option<(u64, f64, f64)>,
}

impl LayerClock {
    fn elapsed(&mut self, restart: u64, game: f64, wall: f64, paused_movie: bool) -> f32 {
        if self.start.is_none_or(|(last, start_game, start_wall)| restart != last || game < start_game || wall < start_wall) {
            self.start = Some((restart, game, wall));
        }
        let (_, game_start, wall_start) = self.start.unwrap_or((restart, game, wall));
        (if paused_movie { wall - wall_start } else { game - game_start }) as f32
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy injects the system parameters and query.
pub(super) fn animate(
    state: Res<BridgeState>,
    clock: Option<Res<AnimClock>>,
    link: Option<Res<SimLink>>,
    movies: Option<Res<MoviesPlaying>>,
    screen: Option<Res<BridgeScreen>>,
    mut animations: Local<LayerClock>,
    mut materials: Option<ResMut<Assets<AdditiveImage>>>,
    mut nodes: Query<(&Playback, Option<&mut ImageNode>, Option<&MaterialNode<AdditiveImage>>)>,
) {
    let script_paused = link.as_ref().is_some_and(|l| l.script_paused());
    let wall = clock.as_ref().map_or(0.0, |c| c.wall());
    let game = link.as_ref().map_or_else(
        || clock.as_ref().map_or(0.0, |c| c.now()),
        |l| {
            let alpha = clock.as_ref().filter(|_| !script_paused).map_or(0.0, |c| c.alpha());
            crate::render::spin::game_seconds(l.curr().clock, alpha)
        },
    );
    let paused_movie = script_paused && movies.zip(screen).is_some_and(|(m, s)| m.panel_busy_for(&s.image));
    let time = animations.elapsed(state.layer_restart, game, wall, paused_movie);
    for (playback, node, material) in &mut nodes {
        let layer = &playback.0;
        let crop = layer.crop_at(time);
        if let Some(mut node) = node {
            if node.rect != Some(crop) {
                node.rect = Some(crop);
            }
        } else if let (Some(material), Some(materials)) = (material, materials.as_deref_mut()) {
            let rect = layer.uv(crop);
            if materials.get(&material.0).is_some_and(|asset| asset.rect != rect)
                && let Some(mut asset) = materials.get_mut(&material.0)
            {
                asset.rect = rect;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_layers_restart_on_show_or_race_and_use_wall_time_during_a_paused_movie() {
        let mut clock = LayerClock::default();
        assert_eq!(clock.elapsed(1, 10.0, 20.0, false), 0.0);
        assert_eq!(clock.elapsed(1, 11.0, 25.0, false), 1.0);
        assert_eq!(clock.elapsed(1, 11.0, 26.0, true), 6.0);
        assert_eq!(clock.elapsed(1, 11.0, 27.0, true), 7.0);
        assert_eq!(clock.elapsed(1, 11.0, 28.0, false), 1.0);
        assert_eq!(clock.elapsed(2, 11.0, 28.0, false), 0.0);
        assert_eq!(clock.elapsed(2, 12.0, 30.0, false), 1.0);
        assert_eq!(clock.elapsed(3, 12.0, 30.0, true), 0.0);
    }

    #[test]
    fn mounted_bridge_layers_resolve_their_flipbooks_for_every_race() {
        let Some(root) = std::env::var_os("STA64_TEST_A1_INSTALL") else { return };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (cfg, _) = sta_content::GuiCfg::load("gui_glob.cfg", &mut |name| {
            let data = vfs.read(&format!("misc/{name}"))?.ok()?;
            Some(String::from_utf8_lossy(&data).into_owned())
        });
        let gui = cfg.layout((640, 480));
        let mut images = Assets::default();
        let mut cache = GuiSprites::default();
        for (prefix, animated) in [("d_", 6), ("f_", 4), ("k_", 4), ("r_", 4), ("b_", 7)] {
            let art = super::super::load_art(prefix, Some(&gui), &vfs, None, &mut images, &mut cache).unwrap();
            let playing: Vec<_> = art.layers.iter().filter(|l| !l.animations.is_empty()).collect();
            assert_eq!(playing.len(), animated, "{prefix}");
            for layer in playing {
                assert!((1..60).any(|frame| layer.crop_at(frame as f32 * 0.1) != layer.crop_at(0.0)), "{prefix} at {:?}", layer.destination);
            }
            let additive: Vec<_> = art.layers.iter().filter(|l| l.additive).map(|l| l.destination).collect();
            if prefix == "b_" {
                assert_eq!(additive, [[0.0, 0.0, 480.0, 480.0], [160.0, 0.0, 480.0, 480.0]]);
            } else {
                assert!(additive.is_empty(), "{prefix}");
            }
        }
    }
}
