//! Seeded maps used by stock Armada II's single-player map picker.

use sta_content::random_map::{self, ContentClasses, Table};
use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_vfs::Vfs;

const PREFIX: &str = "sta64_random_";

pub(crate) fn name(seed: u32) -> String {
    format!("{PREFIX}{seed:08x}")
}

pub(crate) fn seed(name: &str) -> Option<u32> {
    let value = name.strip_prefix(PREFIX).filter(|value| value.len() == 8)?;
    u32::from_str_radix(value, 16).ok()
}

pub(crate) fn generate(vfs: &Vfs, index: &OdfIndex, db: &ContentDb, seed: u32) -> sta_bzn::Map {
    let (table, warnings) = Table::load(vfs);
    for warning in warnings { bevy::log::warn!("{warning}"); }
    let mut odfs = |odf: &str| {
        sta_odf::resolve_layered(&odf.to_ascii_lowercase(), &mut |n, v| index.load(vfs, n, v)).ok().map(std::sync::Arc::new)
    };
    let mut map = random_map::generate_with(seed, 2, &table, None, &mut ContentClasses { db, odfs: &mut odfs });
    map.file_name = format!("{}.bzn", name(seed));
    map
}

pub(crate) fn preview(vfs: &Vfs, index: &OdfIndex, db: &ContentDb, seed: u32) -> MapDef {
    let bzn = generate(vfs, index, db, seed);
    let mut map = MapDef::convert_bzn_named_in(&bzn, &name(seed), db, vfs, index).map;
    map.label = Some(crate::ui::i18n::tr("Random Map"));
    map
}
