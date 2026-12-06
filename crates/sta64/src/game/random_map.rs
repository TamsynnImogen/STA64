//! Seeded maps used by stock Armada II's single-player map picker.

use sta_content::random_map::{self, ContentClasses, Table};
use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_vfs::Vfs;

const PREFIX: &str = "sta64_random_";
const STOCK_PREFIX: &str = "sta64_random_v2_";

#[derive(Clone, Copy)]
pub(crate) struct Seed {
    value: u32,
    stock: bool,
}

impl Seed {
    fn name(self) -> String {
        let prefix = if self.stock { STOCK_PREFIX } else { PREFIX };
        format!("{prefix}{:08x}", self.value)
    }
}

pub(crate) fn seed(name: &str) -> Option<Seed> {
    let (value, stock) = if let Some(value) = name.strip_prefix(STOCK_PREFIX) {
        (value, true)
    } else {
        (name.strip_prefix(PREFIX)?, false)
    };
    if value.len() != 8 { return None; }
    Some(Seed { value: u32::from_str_radix(value, 16).ok()?, stock })
}

fn stock_samples(vfs: &Vfs) -> Option<random_map::stock::Gaussian> {
    let executable = vfs.read("Armada2.exe")?.ok()?;
    random_map::stock::Gaussian::from_executable(&executable)
}

fn mounted_table(vfs: &Vfs) -> Table {
    let (table, warnings) = Table::load(vfs);
    for warning in warnings { bevy::log::warn!("{warning}"); }
    table
}

fn build(vfs: &Vfs, index: &OdfIndex, db: &ContentDb, seed: Seed, table: &Table, stock: Option<&random_map::stock::Gaussian>) -> sta_bzn::Map {
    let mut odfs = |odf: &str| {
        sta_odf::resolve_layered(&odf.to_ascii_lowercase(), &mut |n, v| index.load(vfs, n, v)).ok().map(std::sync::Arc::new)
    };
    let mut classes = ContentClasses { db, odfs: &mut odfs };
    let mut map = match stock {
        Some(gaussian) => random_map::stock::generate(seed.value, 2, &mut classes, gaussian),
        None => random_map::generate_with(seed.value, 2, table, None, &mut classes),
    };
    map.file_name = format!("{}.bzn", seed.name());
    map
}

pub(crate) fn generate(vfs: &Vfs, index: &OdfIndex, db: &ContentDb, seed: Seed) -> Result<sta_bzn::Map, String> {
    let stock = if seed.stock {
        Some(stock_samples(vfs).ok_or("the installed Armada II executable lacks the stock random-map table")?)
    } else { None };
    Ok(build(vfs, index, db, seed, &mounted_table(vfs), stock.as_ref()))
}

pub(crate) fn preview(vfs: &Vfs, index: &OdfIndex, db: &ContentDb, value: u32) -> MapDef {
    let table = mounted_table(vfs);
    let gaussian = (table == Table::stock()).then(|| stock_samples(vfs)).flatten();
    let seed = Seed { value, stock: gaussian.is_some() };
    let bzn = build(vfs, index, db, seed, &table, gaussian.as_ref());
    let mut map = MapDef::convert_bzn_named_in(&bzn, &seed.name(), db, vfs, index).map;
    map.label = Some(crate::ui::i18n::tr("Random Map"));
    map
}
