//! The picture (`Screenshot`) and icon (`Icon`) a mod's `info.ini` names, drawn in STA64's mod list as the
//! Fleet Operations family's own mod screen shows them (read from the hook, static; where they sit on the screen is
//! STA64's choice). Read from the mod's folder when the row is built; a file that is missing or unreadable shows
//! nothing.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Component as PathPart, Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// A file larger than this is not read.
const MAX_BYTES: u64 = 16 << 20;
/// A picture wider or taller than this is not shown.
const MAX_SIDE: u32 = 4096;

/// A node that draws the picture in this file.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModPicture(pub PathBuf);

/// The file `name` of the mod in `folder`: a relative path inside it, `\` or `/` between parts, each part matched
/// without regard to case. `None` when there is none.
pub(crate) fn mod_file(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut path = folder.to_path_buf();
    for part in Path::new(&name).components() {
        match part {
            PathPart::CurDir => {}
            PathPart::Normal(part) => {
                let exact = path.join(part);
                path = if exact.exists() {
                    exact
                } else {
                    let part = part.to_str()?;
                    std::fs::read_dir(&path).ok()?.flatten().find(|e| e.file_name().to_str().is_some_and(|n| n.eq_ignore_ascii_case(part)))?.path()
                };
            }
            _ => return None,
        }
    }
    path.is_file().then_some(path)
}

/// RGBA pixels of an icon (its largest frame), PNG, JPEG or BMP file; the content decides, not the name.
fn decode(path: &str, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height, pixels) = if bytes.starts_with(&[0, 0, 1, 0]) {
        let dir = ico::IconDir::read(Cursor::new(bytes)).ok()?;
        let mut frames: Vec<_> = dir.entries().iter().collect();
        frames.sort_by_key(|e| std::cmp::Reverse((e.width(), e.bits_per_pixel())));
        let image = frames.into_iter().find_map(|e| e.decode().ok())?;
        (image.width(), image.height(), image.rgba_data().to_vec())
    } else if bytes.starts_with(b"BM") {
        let image = sta_assets::bmp::decode_bmp(path, bytes).ok()?;
        (image.width, image.height, image.pixels)
    } else {
        let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        reader.limits(limits);
        let image = reader.decode().ok()?.to_rgba8();
        (image.width(), image.height(), image.into_raw())
    };
    ((1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height)).then_some((width, height, pixels))
}

fn load(path: &Path) -> Option<Image> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let (width, height, pixels) = decode(&path.to_string_lossy(), &bytes)?;
    Some(Image::new(
        Extent3d { width, height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Give each new [`ModPicture`] node its picture. The screen is rebuilt on every choice, so a file is decoded once.
pub(super) fn show_mod_pictures(
    mut commands: Commands,
    images: Option<ResMut<Assets<Image>>>,
    mut cache: Local<BTreeMap<PathBuf, Option<Handle<Image>>>>,
    added: Query<(Entity, &ModPicture), Added<ModPicture>>,
) {
    let Some(mut images) = images else { return };
    for (entity, picture) in &added {
        let handle = cache.entry(picture.0.clone()).or_insert_with(|| load(&picture.0).map(|i| images.add(i)));
        if let Some(handle) = handle {
            commands.entity(entity).insert(ImageNode::new(handle.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mods_file_stays_inside_its_folder_and_ignores_case() {
        let dir = std::env::temp_dir().join(format!("sta64-mod-pictures-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mod/Art")).unwrap();
        std::fs::write(dir.join("mod/Art/Shot.PNG"), b"x").unwrap();
        std::fs::write(dir.join("outside.png"), b"x").unwrap();
        let folder = dir.join("mod");
        assert_eq!(mod_file(&folder, "art\\shot.png"), Some(folder.join("Art/Shot.PNG")));
        assert_eq!(mod_file(&folder, "..\\outside.png"), None);
        assert_eq!(mod_file(&folder, "missing.png"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn icons_and_pictures_decode_and_junk_shows_nothing() {
        let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
        for side in [16, 32] {
            let image = ico::IconImage::from_rgba_data(side, side, vec![200; (side * side * 4) as usize]);
            dir.add_entry(ico::IconDirEntry::encode_as_png(&image).unwrap());
        }
        let mut bytes = Vec::new();
        dir.write(&mut bytes).unwrap();
        assert_eq!(decode("a.ico", &bytes).map(|(w, h, _)| (w, h)), Some((32, 32)));
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 4])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert_eq!(decode("b.png", png.get_ref()).map(|(w, h, _)| (w, h)), Some((3, 2)));
        assert_eq!(decode("c.png", b"junk"), None);
    }
}
