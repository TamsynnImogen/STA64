//! Runtime-only artwork. Inspect Windows resources as data on every platform.
use crate::library::Game;
use eframe::egui::{ColorImage, Context, TextureOptions};
use sta_vfs::{install_data_dir, mods::Ini};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
};

const MAX_ICON: usize = 4 * 1024 * 1024;

fn read(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let dir = ico::IconDir::read(Cursor::new(bytes)).ok()?;
    let mut frames: Vec<_> = dir
        .entries()
        .iter()
        .filter(|e| e.width() <= 512 && e.height() <= 512)
        .collect();
    frames.sort_by_key(|e| std::cmp::Reverse((e.width().min(e.height()), e.bits_per_pixel())));
    let image = frames.into_iter().find_map(|e| e.decode().ok())?;
    Some(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.rgba_data(),
    ))
}

fn embedded(path: &Path) -> Option<ColorImage> {
    let bytes = read(path, 64 * 1024 * 1024)?;
    let resources = pelite::PeFile::from_bytes(&bytes).ok()?.resources().ok()?;
    // Read individual RT_ICON frames. Older launchers can have a malformed
    // group directory even though the images themselves decode correctly.
    let icons = resources
        .root()
        .ok()?
        .get_dir(pelite::image::RT_ICON.into())
        .ok()?;
    icons
        .entries()
        .take(32)
        .filter_map(|entry| {
            let raw = entry.entry().ok()?.dir()?.first_data().ok()?.bytes().ok()?;
            resource_frame(raw)
        })
        .max_by_key(|image| image.size[0].min(image.size[1]))
}

fn resource_frame(raw: &[u8]) -> Option<ColorImage> {
    if raw.len() > MAX_ICON {
        return None;
    }
    // RT_ICON is an ICO payload without the directory. The decoder reads
    // actual dimensions and bit depth from the PNG or bitmap header.
    let mut bytes = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0];
    bytes.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(raw);
    decode(&bytes)
}

// Resolve Windows spelling on case-sensitive hosts without leaving the install.
fn relative(root: &Path, name: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for component in Path::new(&name.replace('\\', "/")).components() {
        let Component::Normal(part) = component else {
            return None;
        };
        path = fs::read_dir(path)
            .ok()?
            .flatten()
            .find(|e| e.file_name().eq_ignore_ascii_case(part))?
            .path();
    }
    let path = path.canonicalize().ok()?;
    path.starts_with(root.canonicalize().ok()?).then_some(path)
}

fn declared(root: &Path, name: &str) -> Option<ColorImage> {
    decode(&read(&relative(root, name)?, MAX_ICON)?)
}

fn host_icon(data: &Path) -> Option<ColorImage> {
    let bytes = read(&relative(data, "info.ini")?, 256 * 1024)?;
    let ini = Ini::parse(&sta_vfs::text::decode_text(&bytes));
    declared(data, ini.get("mod", "Icon")?)
}

fn fallback(root: &Path) -> Option<ColorImage> {
    let mut files: Vec<_> = fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    for file in files {
        let name = file.file_name()?.to_string_lossy().to_ascii_lowercase();
        if name.starts_with("goggame-")
            && name.ends_with(".ico")
            && let Some(icon) = read(&file, MAX_ICON).and_then(|b| decode(&b))
        {
            return Some(icon);
        }
    }
    // Desktop launchers observed in local installs. Never execute them.
    ["FleetOps.exe", "Armada2.exe", "Armada.exe"]
        .iter()
        .find_map(|name| embedded(&relative(root, name)?))
}

pub fn load(ctx: &Context, game: &mut Game) {
    let upload = |image| ctx.load_texture("library icon", image, TextureOptions::LINEAR);
    for m in &mut game.mods {
        m.icon = m
            .icon_name
            .as_deref()
            .and_then(|name| declared(&m.path, name))
            .map(upload);
    }
    game.icon = install_data_dir(&game.path)
        .and_then(|data| host_icon(&data))
        .map(upload)
        .or_else(|| match game.mods.as_slice() {
            [only] if only.standalone => only.icon.clone(),
            _ => None,
        })
        .or_else(|| fallback(&game.path).map(upload));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_frames_decode_without_a_group_directory() {
        let image = ico::IconImage::new(32, 32);
        for entry in [
            ico::IconDirEntry::encode_as_bmp(&image),
            ico::IconDirEntry::encode_as_png(&image),
        ] {
            assert_eq!(
                resource_frame(entry.unwrap().data()).unwrap().size,
                [32, 32]
            );
        }
    }
    #[test]
    fn resolves_case_and_prefers_largest_frame() {
        let root = tempfile::tempdir().unwrap();
        let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
        for size in [16, 48, 32] {
            dir.add_entry(ico::IconDirEntry::encode(&ico::IconImage::new(size, size)).unwrap());
        }
        dir.write(fs::File::create(root.path().join("Badge.ico")).unwrap())
            .unwrap();
        fs::write(root.path().join("INFO.INI"), "[mod]\nIcon=badge.ICO").unwrap();
        assert_eq!(host_icon(root.path()).unwrap().size, [48, 48]);
        // A name with an accented letter, in a file saved as Windows-1252.
        fs::copy(root.path().join("Badge.ico"), root.path().join("Gr\u{fc}n.ico")).unwrap();
        fs::write(root.path().join("INFO.INI"), b"[mod]\nIcon=Gr\xfcn.ico").unwrap();
        assert_eq!(host_icon(root.path()).unwrap().size, [48, 48]);
        assert!(relative(root.path(), "../Badge.ico").is_none());
        assert!(decode(b"not an icon").is_none());
    }
}
