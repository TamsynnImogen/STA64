//! `GetReplacementChild(h)`, the script interface call the Fleet Operations hook appends after the
//! stock ones (Fleet Operations 3.x, Evolution and Roots; read from the hooks, static). The Roots
//! Lua loader calls it to follow a handle through a replacement; a converted mission DLL built
//! against the hook's header can call it too.
//!
//! The answer is 0 while `h` names a live unit. Otherwise it is the first live unit, in creation
//! order, whose replacement link names `h` as its root (the unit the chain started from) or its
//! parent (the unit it replaced), else 0. The link lives in the successor, so it goes when the
//! successor dies. Armada I and stock Armada II have no such call, and STA64 binds none there.

use std::collections::BTreeMap;

use mlua::{Lua, Table};
use sta_core::EntityId;
use sta_sim::SimEvent;

use super::conditions::{handle, query};
use crate::api::{Ctx, Shared};

/// A successor's replacement link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Link {
    root: EntityId,
    parent: EntityId,
}

/// The replacement links of the units that replaced another, by successor.
#[derive(Default)]
pub(crate) struct Replacements {
    links: BTreeMap<EntityId, Link>,
}

/// Take this tick's replacements into the links; drop the links of successors that are gone.
pub(crate) fn note(c: &mut Ctx) {
    for event in &c.events {
        if let SimEvent::Replaced { old, new, .. } = *event {
            let root = c.replacements.links.get(&old).map_or(old, |l| l.root);
            c.replacements.links.insert(new, Link { root, parent: old });
        }
    }
    let gone: Vec<EntityId> = c.replacements.links.keys().copied().filter(|&id| c.unit(id).is_none() && c.seen.contains(&id)).collect();
    for id in gone {
        c.replacements.links.remove(&id);
    }
}

/// The answer for `h`.
fn child(c: &Ctx, h: EntityId) -> Option<EntityId> {
    if c.alive(h).is_some() {
        return None;
    }
    c.replacements.links.iter().find(|&(&id, l)| (l.root == h || l.parent == h) && c.alive(id).is_some()).map(|(&id, _)| id)
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let hooked = ctx.borrow().content.as_deref().is_some_and(|db| db.profile().has_fo_hook());
    if hooked {
        table.set("GetReplacementChild", query(lua, ctx, "GetReplacementChild", 1, |c, a| {
            let h = handle("GetReplacementChild", a, 0)?;
            Ok(child(c, h).map_or(0, |id| i64::from(id.0)))
        })?)?;
    }
    Ok(())
}
