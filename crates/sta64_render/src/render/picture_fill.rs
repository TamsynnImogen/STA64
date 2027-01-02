//! A static GUI picture drawn in two colours: one over the part that is full, the other over the rest (the weapon
//! pictures on a selected ship's card, `ui::hud::stock::weapon_icons`).

use super::*;

/// Which part of the picture a share of it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillPart {
    /// The left part, of the picture's width.
    Left,
    /// A sector of a turn, from the top centre towards the left ([`in_sweep`]).
    Turn,
}

/// The two colours of a partly filled picture, multiplied with its pixels in display values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub part: FillPart,
    /// The filled share, 0 to 1.
    pub share: f32,
    pub inside: [f32; 3],
    pub outside: [f32; 3],
}

/// The fill of a [`GuiImage`]; `None` draws the picture whole in its own colour. A picture that cannot be read on the
/// CPU is drawn whole too.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureFill(pub Option<Fill>);

/// The composite a filled picture shows, and what it was built from.
#[derive(Component)]
pub struct PictureFillArt {
    handle: Handle<Image>,
    rect: Rect,
    key: ArtFrom,
    moved: Moved,
}

/// The names, the filtering, the fill and the sprite tables' generation.
type ArtFrom = (Vec<String>, GuiImageSampling, Fill, u32);

fn composite(rgba: &mut [u8], w: u32, h: u32, fill: Fill) {
    match fill.part {
        FillPart::Turn => two_colour_sweep(rgba, w, h, fill.inside, fill.outside, fill.share),
        FillPart::Left => {
            let edge = fill.share * w as f32;
            for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
                let x = (i as u32 % w.max(1)) as f32 + 0.5;
                display_multiply(px, if x < edge { fill.inside } else { fill.outside });
            }
        }
    }
}

/// A composite is built again only when the share passes one of these steps, finer than a picture on the card shows.
const SHARE_STEPS: f32 = 128.0;

/// The composite of the first of `names` that has a picture, built again only when something it depends on changes.
#[allow(clippy::too_many_arguments)]
pub(super) fn art(
    entity: Entity,
    names: &[String],
    sampling: GuiImageSampling,
    fill: Fill,
    held: Option<&PictureFillArt>,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    commands: &mut Commands,
) -> Option<(Handle<Image>, Rect)> {
    let fill = Fill { share: (fill.share * SHARE_STEPS).floor() / SHARE_STEPS, ..fill };
    let same = |h: &&PictureFillArt| h.key.0 == names && (h.key.1, h.key.2, h.key.3) == (sampling, fill, cache.generation) && h.moved.stands(cache.seconds);
    if let Some(held) = held.filter(same) {
        return Some((held.handle.clone(), held.rect));
    }
    let candidates = ordered_sprites(names, cache.selected.as_ref(), cache.global.as_ref());
    let (sprite, Face { mut pixels, w, h }, moved) = candidates.iter().find_map(|sprite| {
        let (face, moved) = Face::of_interface_now(sprite, vfs, cache)?;
        Some((sprite, face, moved))
    })?;
    composite(&mut pixels, w, h, fill);
    let filter = sampling_of(sprite, sampling, vfs, cache);
    let handle = images.add(sprite_face_image(sprite, pixels, w, h, filter, vfs, cache));
    let rect = Rect::new(0.0, 0.0, w as f32, h as f32);
    commands.entity(entity).insert(PictureFillArt { handle: handle.clone(), rect, key: (names.to_vec(), sampling, fill, cache.generation), moved });
    Some((handle, rect))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 by 2 white picture under `fill`, as the red of its texels, row by row.
    fn reds(part: FillPart, share: f32) -> Vec<u8> {
        let mut px = [200u8, 200, 200, 77].repeat(8);
        composite(&mut px, 4, 2, Fill { part, share, inside: [1.0, 0.0, 0.0], outside: [0.25, 0.2, 0.0] });
        assert!(px.chunks_exact(4).all(|t| t[3] == 77), "alpha is kept");
        px.chunks_exact(4).map(|t| t[0]).collect()
    }

    #[test]
    fn the_left_part_fills_by_columns_and_the_sector_turns_from_the_top_to_the_left() {
        assert_eq!(reds(FillPart::Left, 0.0), [50; 8]);
        assert_eq!(reds(FillPart::Left, 0.25), [200, 50, 50, 50, 200, 50, 50, 50]);
        assert_eq!(reds(FillPart::Left, 0.75), [200, 200, 200, 50, 200, 200, 200, 50]);
        assert_eq!(reds(FillPart::Turn, 0.25), [200, 200, 50, 50, 50, 50, 50, 50]);
        assert_eq!(reds(FillPart::Turn, 0.5), [200, 200, 50, 50, 200, 200, 50, 50]);
    }

    /// Through the painter: a filled picture shows its composite in white, one without a fill the sheet in its colour,
    /// and an unchanged fill keeps its image.
    #[test]
    fn the_painter_draws_the_fill_and_leaves_a_plain_picture_alone() {
        let root = std::env::temp_dir().join(format!("sta64-picture-fill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("sprites")).unwrap();
        std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
        std::fs::write(data.join("sprites/gui_global.spr"), b"face face 0 0 2 2\n").unwrap();
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16]) = (2, 2, 2, 24);
        tga.extend_from_slice(&[200; 12]);
        std::fs::write(data.join("textures/rgb/face.tga"), tga).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<GuiSprites>()
            .insert_resource(GuiSkin { table: None })
            .insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
            .add_systems(Update, paint);
        let fill = Fill { part: FillPart::Left, share: 0.5, inside: [0.0, 1.0, 0.0], outside: [0.0, 0.25, 0.0] };
        let green = Color::srgb(0.0, 1.0, 0.0);
        let names = vec!["none".to_owned(), "face".to_owned()];
        let mut image = GuiImage::new("none").with_color(green);
        image.names = names;
        let icon = app.world_mut().spawn((Node::default(), image, PictureFill(Some(fill)))).id();
        app.update();
        let node = app.world().get::<ImageNode>(icon).unwrap().clone();
        assert_eq!(node.color, Color::WHITE);
        let pixels = app.world().resource::<Assets<Image>>().get(&node.image).unwrap().data.clone().unwrap();
        assert_eq!(pixels.chunks_exact(4).map(|t| t[1]).collect::<Vec<_>>(), [200, 50, 200, 50]);
        app.update();
        assert_eq!(app.world().get::<ImageNode>(icon).unwrap().image, node.image, "not built again");
        app.world_mut().get_mut::<PictureFill>(icon).unwrap().0 = Some(Fill { share: 0.501, ..fill });
        app.update();
        assert_eq!(app.world().get::<ImageNode>(icon).unwrap().image, node.image, "within the same step");
        app.world_mut().get_mut::<PictureFill>(icon).unwrap().0 = None;
        app.update();
        let plain = app.world().get::<ImageNode>(icon).unwrap();
        assert_eq!(plain.color, green);
        assert_ne!(plain.image, node.image);
        let _ = std::fs::remove_dir_all(&root);
    }
}
