//! Which file answers a texture name, and which files make its levels. Authored fixtures only.

use sta_assets::{TextureFormat, decode_rgba, find_legacy_texture, find_texture, tga_mip_chain};
use sta_vfs::{PictureSearch, Vfs};
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sta_assets_search_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Self(root)
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// The mount with the mod `M` active, asking as `search` does.
    fn mount(&self, search: PictureSearch) -> Vfs {
        self.write("Data/Mods/M/info.ini", b"x");
        let mut vfs = Vfs::mount_install(&self.0, Some("M")).unwrap();
        vfs.set_picture_search(search);
        vfs
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A square 24-bit TGA of one grey.
fn tga(side: u16, grey: u8) -> Vec<u8> {
    let mut file = vec![0u8; 18];
    file[2] = 2;
    file[12..14].copy_from_slice(&side.to_le_bytes());
    file[14..16].copy_from_slice(&side.to_le_bytes());
    file[16] = 24;
    file.extend(std::iter::repeat_n(grey, side as usize * side as usize * 3));
    file
}

fn found(vfs: &Vfs, name: &str) -> Option<(String, TextureFormat, usize)> {
    find_texture(vfs, name).map(|(path, format)| {
        let layer = vfs.resolve(&path).unwrap().0;
        (path, format, layer)
    })
}

#[test]
fn the_fleet_operations_search_takes_a_dds_of_any_layer_before_a_tga() {
    let f = Fixture::new("dds");
    f.write("Data/Textures/hull.dds", b"x");
    f.write("Data/Mods/M/Textures/hull.tga", b"x");
    f.write("Data/Textures/plate.tga", b"x");
    f.write("Data/Mods/M/Textures/RGB/plate.tga", b"x");
    f.write("Data/Textures/both.tga", b"x");
    f.write("Data/Mods/M/Textures/both.tga", b"x");
    f.write("Data/Mods/M/Textures/both.dds", b"x");
    let (base, own) = (1, 0);

    let vfs = f.mount(PictureSearch::FleetOperations);
    assert_eq!(found(&vfs, "hull"), Some(("textures/hull.dds".into(), TextureFormat::Dds, base)), "the game's DDS beats the mod's TGA");
    assert_eq!(find_legacy_texture(&vfs, "hull"), Some(("textures/hull.dds".into(), TextureFormat::Dds)));
    assert_eq!(found(&vfs, "plate"), Some(("textures/plate.tga".into(), TextureFormat::Tga, base)), "only the texture folder itself is asked");
    assert_eq!(found(&vfs, "both"), Some(("textures/both.dds".into(), TextureFormat::Dds, own)), "the nearest DDS");

    let vfs = f.mount(PictureSearch::Own);
    assert_eq!(found(&vfs, "hull"), Some(("textures/hull.tga".into(), TextureFormat::Tga, own)));
    assert_eq!(found(&vfs, "plate"), Some(("textures/rgb/plate.tga".into(), TextureFormat::Tga, own)));
}

/// The hooks open pictures as plain files, so a DDS inside an archive of the game below is not their answer;
/// STA64 still shows it where no layer has the name as a file.
#[test]
fn a_dds_in_an_archive_does_not_beat_a_loose_tga_in_the_fleet_operations_search() {
    use sta_vfs::sta_write::{Compression, Content, pack};
    let f = Fixture::new("archive");
    let packed = |name: &str| (format!("textures/{name}.dds"), Content::Data(b"x".to_vec()));
    f.write("Data/base.sta", &pack(vec![packed("hull"), packed("lone")], Compression::None).unwrap());
    f.write("Data/Mods/M/Textures/hull.tga", b"x");
    let vfs = f.mount(PictureSearch::FleetOperations);
    assert_eq!(found(&vfs, "hull"), Some(("textures/hull.tga".into(), TextureFormat::Tga, 0)));
    assert_eq!(found(&vfs, "lone"), Some(("textures/lone.dds".into(), TextureFormat::Dds, 1)));
}

#[test]
fn the_wider_search_answers_where_the_engines_finds_nothing_and_for_newer_formats_in_front() {
    let f = Fixture::new("wide");
    f.write("Data/Mods/M/Textures/RGB/old.tga", b"x");
    f.write("Data/Textures/Compressed/packed.dds", b"x");
    f.write("Data/Textures/new.dds", b"x");
    f.write("Data/Mods/M/Textures/new.png", b"x");
    f.write("Data/Mods/M/Textures/behind.dds", b"x");
    f.write("Data/Textures/behind.ktx2", b"x");
    f.write("Data/Mods/M/Textures/beside.tga", b"x");
    f.write("Data/Mods/M/Textures/beside.ktx2", b"x");
    let vfs = f.mount(PictureSearch::FleetOperations);
    assert_eq!(find_texture(&vfs, "old"), Some(("textures/rgb/old.tga".into(), TextureFormat::Tga)));
    assert_eq!(find_texture(&vfs, "packed"), Some(("textures/compressed/packed.dds".into(), TextureFormat::Dds)));
    assert_eq!(find_texture(&vfs, "new"), Some(("textures/new.png".into(), TextureFormat::Png)), "a mod's PNG replaces the game's DDS");
    assert_eq!(find_legacy_texture(&vfs, "new"), Some(("textures/new.dds".into(), TextureFormat::Dds)));
    assert_eq!(find_texture(&vfs, "behind"), Some(("textures/behind.dds".into(), TextureFormat::Dds)), "a KTX2 further down does not");
    assert_eq!(find_texture(&vfs, "beside"), Some(("textures/beside.ktx2".into(), TextureFormat::Ktx2)));
    assert_eq!(find_texture(&vfs, "absent"), None);
    // In the layer of the engine's own file a PNG ranks below it, as everywhere; only a nearer layer's replaces.
    f.write("Data/Mods/M/Textures/same.tga", b"x");
    f.write("Data/Mods/M/Textures/same.png", b"x");
    let vfs = f.mount(PictureSearch::FleetOperations);
    assert_eq!(find_texture(&vfs, "same"), Some(("textures/same.tga".into(), TextureFormat::Tga)));
}

#[test]
fn a_name_with_a_folder_is_looked_up_as_written_then_by_its_bare_name() {
    let f = Fixture::new("folder");
    f.write("Data/Textures/RGB/wing/panel.tga", b"x");
    f.write("Data/Textures/RGB/panel.tga", b"x");
    f.write("Data/Textures/RGB/wing/rib.tga", b"x");
    f.write("Data/Mods/M/Textures/deep/er/strut.dds", b"x");
    for search in [PictureSearch::Own, PictureSearch::FleetOperations] {
        let vfs = f.mount(search);
        let path = |name| find_texture(&vfs, name).map(|(path, _)| path);
        assert_eq!(path("wing\\panel"), Some("textures/rgb/wing/panel.tga".into()));
        assert_eq!(path("Wing/Panel.TGA"), Some("textures/rgb/wing/panel.tga".into()));
        assert_eq!(path("panel"), Some("textures/rgb/panel.tga".into()));
        assert_eq!(path("tail\\panel"), Some("textures/rgb/panel.tga".into()), "the folder holds no such file: by name");
        assert_eq!(path("wing\\rib"), Some("textures/rgb/wing/rib.tga".into()), "missed when the folder was dropped");
        assert_eq!(path("rib"), None);
        assert_eq!(path("deep\\er\\strut"), Some("textures/deep/er/strut.dds".into()));
        assert_eq!(path("..\\sod\\strut"), None, "a name never leaves the texture folders");
    }
}

/// The grey and the side of each level of `name`.
fn chain(vfs: &Vfs, name: &str) -> Vec<(u32, u8)> {
    let (path, format) = find_texture(vfs, name).unwrap();
    let base = decode_rgba(vfs, &path, format).unwrap();
    tga_mip_chain(vfs, &path, base).iter().map(|level| (level.width, level.pixels[0])).collect()
}

#[test]
fn level_files_are_spelt_and_sized_as_the_game_reads_them() {
    let f = Fixture::new("levels");
    f.write("Data/Textures/RGB/two.tga", &tga(4, 200));
    f.write("Data/Textures/RGB/two_1.tga", &tga(2, 90));
    f.write("Data/Textures/RGB/two_2.tga", &tga(1, 30));
    f.write("Data/Textures/RGB/one.tga", &tga(4, 200));
    f.write("Data/Textures/RGB/one.1.tga", &tga(2, 80));
    // Another picture of half the size whose name is the first one's and a digit: not a level of it.
    f.write("Data/Textures/RGB/ship.tga", &tga(4, 200));
    f.write("Data/Textures/RGB/ship1.tga", &tga(2, 10));
    // A numbered file of another size: a level only where the game draws such a one.
    f.write("Data/Textures/RGB/odd.tga", &tga(4, 200));
    f.write("Data/Textures/RGB/odd_1.tga", &tga(4, 60));
    f.write("Data/Textures/RGB/sky.tga", &tga(4, 200));
    f.write("Data/Textures/RGB/sky.1.tga", &tga(4, 20));
    // A mod's picture takes the levels of the game below it.
    f.write("Data/Mods/M/Textures/RGB/two.tga", &tga(4, 150));
    // Level files that stop before a single texel: one only.
    f.write("Data/Textures/RGB/short.tga", &tga(8, 200));
    f.write("Data/Textures/RGB/short_1.tga", &tga(4, 70));
    let (authored, generated) = ([(4, 150), (2, 90), (1, 30)], [(4, 200), (2, 200), (1, 200)]);

    for search in [PictureSearch::ArmadaTwo, PictureSearch::FleetOperations] {
        let vfs = f.mount(search);
        assert_eq!(chain(&vfs, "two"), authored);
        assert_eq!(chain(&vfs, "one"), generated, "the dotted spelling is Armada I's");
        assert_eq!(chain(&vfs, "ship"), generated);
        assert_eq!(chain(&vfs, "odd"), [(4, 200), (2, 60)], "drawn, at the size of its place, and nothing made below it");
        assert_eq!(chain(&vfs, "short"), [(8, 200), (4, 70)], "the last level file is the last level");
        assert_eq!(chain(&vfs, "sky"), generated);
    }
    let vfs = f.mount(PictureSearch::Own);
    assert_eq!(chain(&vfs, "two"), authored);
    assert_eq!(chain(&vfs, "one"), generated);
    assert_eq!(chain(&vfs, "odd"), generated, "another picture, not a level");
    assert_eq!(chain(&vfs, "short"), [(8, 200), (4, 70), (2, 70), (1, 70)], "our own mods get the whole chain");
    let vfs = f.mount(PictureSearch::ArmadaOne);
    assert_eq!(chain(&vfs, "two"), [(4, 150), (2, 150), (1, 150)], "the underscore spelling is not read");
    assert_eq!(chain(&vfs, "one"), [(4, 200), (2, 80), (1, 80)]);
    assert_eq!(chain(&vfs, "odd"), generated);
    assert_eq!(chain(&vfs, "sky"), generated, "numbered pictures of one size, as the faces of a sky");
}
