//! Script handles of the map's nebulae.
//!
//! In the original a map's nebula is an engine object like any other: the Roots loader's
//! `EntityFinder` walks every live object, nebulae included, and gives each a `Nebula` handle whose
//! `position` is the object's place and whose `isType(Entity.Type.Nebula)` is true (read from the
//! loader source, static). STA64 keeps a map's nebulae as regions, not units, so a handle names one by
//! the Armada I region handle numbers (`sta_sim::present::map_region_of`): it lives while the sim keeps
//! the region (a mission may remove it, #1485). Its only state of its own is a written building switch.

use std::collections::BTreeMap;

use sta_content::{RegionKind, UnitDef};
use sta_core::{EntityId, Vec3};

use super::Ctx;

/// The class label of a nebula, which a map nebula's handle answers to.
pub(crate) const NEBULA_CLASS: &str = "nebula_obj";

/// The building switch (`allowConstruction`) scripts wrote on map nebulae, by region: read back and nothing
/// else, as the engine asks it only when it makes the nebula (read from the executable, static). Rebuilt
/// with the rest of the context when a load runs the script again.
#[derive(Debug, Default)]
pub struct Store {
    build: BTreeMap<u32, bool>,
}

impl Store {
    pub(crate) fn built_inside(&self, region: u32) -> Option<bool> {
        self.build.get(&region).copied()
    }

    pub(crate) fn write_build(&mut self, region: u32, on: bool) {
        self.build.insert(region, on);
    }
}

/// The map region `id` names, while it is a nebula the map still has.
pub(crate) fn index(c: &Ctx, id: EntityId) -> Option<u32> {
    let i = sta_sim::present::map_region_of(id)?;
    let region = c.regions.get(i as usize)?;
    (region.kind == RegionKind::Nebula && c.region_present(i)).then_some(i)
}

/// The handles of the map's nebulae still there, in map order.
pub(crate) fn handles(c: &Ctx) -> Vec<EntityId> {
    (0..c.regions.len())
        .filter_map(|i| u32::try_from(i).ok())
        .filter_map(sta_sim::present::map_region_handle)
        .filter(|&id| index(c, id).is_some())
        .collect()
}

/// Where map nebula `i` is: its authored centre, or where a mission moved it.
pub(crate) fn position(c: &Ctx, i: u32) -> Vec3 {
    super::a1::regions::region_location(c, i).unwrap_or(Vec3::ZERO)
}

/// The ODF name of map nebula `i`, as the map names it.
pub(crate) fn odf(c: &Ctx, i: u32) -> &str {
    c.regions.get(i as usize).map_or("", |r| r.odf.as_str())
}

/// The map label of nebula `i`, if the map gives it one.
pub(crate) fn label(c: &Ctx, i: u32) -> Option<&str> {
    c.region_labels.iter().find(|r| r.region == i).map(|r| r.label.as_str())
}

/// The class of map nebula `i`.
pub(crate) fn def(c: &Ctx, i: u32) -> Option<&UnitDef> {
    let db = c.content.as_ref()?;
    db.key(odf(c, i)).and_then(|k| db.unit(k))
}
