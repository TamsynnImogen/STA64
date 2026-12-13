//! Craft names drawn by the simulation (`possibleCraftNames`).
//!
//! The rule is read from the executable, static, for the Armada II family (Sta2Classic, Fo3,
//! FleetOps4; Fo4 derived: the routine is unchanged there) and has the same shape in Armada I
//! (Sta1Classic, not traced in detail). When a craft is created the engine draws an index into
//! its class's name list from the simulation's random sequence. A craft that is not a hero and
//! drew a name some live craft of its class already carries takes the first name no live craft
//! of the class carries instead; a hero keeps the draw. Each class counts, per name, the live
//! craft carrying it: a name already carried by `n` craft gets the suffix `-A`, `-B`, ... by
//! `n` (`'A' + (n - 1) mod 26`), and the count falls again when a craft is removed. The
//! counter belongs to the class, not to a player: the same count covers every seat.
//!
//! A blank entry (`""`) is a row like any other: the engine's list reader keeps it, the draw is
//! over every row and the first-unused search may land on it (read from the executable, static).
//! A craft that drew one carries no name; the HUD shows its type caption.
//!
//! Choices the executable does not settle (grade: not measured, each a line in
//! `docs/todo/craft-names.md`):
//! - A craft made by a replacement (weapon swap, rank promotion) is a new craft of a new class
//!   here and draws anew; the original's class change draws anew too.
//! - Names are drawn when the craft exists in the world (a unit under construction included),
//!   at the end of the tick that created it (a spawn outside a tick and map load at once), in
//!   ascending id order. Ids follow creation order, so craft of one tick are named in the order
//!   the engine's constructors would name them.
//! - A script's own name for a craft is a separate presentation override (`WorldView::attrs`) and
//!   does not release the drawn name's counter; the original frees it.

use serde::{Deserialize, Serialize};
use sta_core::{ContentKey, EntityId};

use crate::world::{EntityKind, Fnv, Table};
use crate::{Rng, Sim};

/// The name one craft carries: its row in the class's `possibleCraftNames` and how many live
/// craft of the class carried that name when it took it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftName {
    /// Source row of the name in the class's list.
    pub row: u16,
    /// Live craft of the class that already carried the name; the suffix follows from it.
    pub repeat: u32,
}

impl CraftName {
    /// The letter after the dash: `A` for one earlier carrier, `B` for two, wrapping after `Z`.
    pub fn suffix(self) -> Option<char> {
        (self.repeat > 0).then(|| char::from(b'A' + ((self.repeat - 1) % 26) as u8))
    }

    /// `base` with the suffix the repeat count gives it.
    pub fn display(self, base: &str) -> String {
        match self.suffix() {
            Some(letter) => format!("{base}-{letter}"),
            None => base.to_owned(),
        }
    }
}

/// The names of every live craft, and the per-class use counters they imply.
#[derive(Debug, Clone, Default)]
pub(crate) struct CraftNames {
    rows: Table<CraftName>,
    /// Live craft per (class, row): the engine's per-name counter. Derived from `rows` and the
    /// units' classes, so a snapshot stores only `rows`.
    uses: std::collections::BTreeMap<(ContentKey, u16), u32>,
    /// Entity ids below this have had their turn.
    scanned: u32,
}

impl CraftNames {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (EntityId, CraftName)> + '_ {
        self.rows.iter().map(|(id, n)| (id, *n))
    }

    /// Draw a name for a new craft of `class` (the engine draws at creation).
    fn assign(&mut self, id: EntityId, class: ContentKey, names: &[String], hero: bool, rng: &mut Rng) {
        // Every row counts, a blank one included: the engine draws over the whole list.
        let rows = names.len().min(usize::from(u16::MAX)) as u16;
        if rows == 0 {
            return;
        }
        let mut row = (rng.next_u64() % u64::from(rows)) as u16;
        let used = |uses: &std::collections::BTreeMap<(ContentKey, u16), u32>, row: u16| uses.get(&(class, row)).copied().unwrap_or(0);
        if !hero && used(&self.uses, row) != 0
            && let Some(free) = (0..rows).find(|&r| used(&self.uses, r) == 0)
        {
            row = free;
        }
        let repeat = used(&self.uses, row);
        *self.uses.entry((class, row)).or_default() += 1;
        self.rows.insert(id, CraftName { row, repeat });
    }

    /// A craft left the world: its name is free again (the original's destructor does this).
    pub(crate) fn forget(&mut self, id: EntityId, class: ContentKey) {
        if let Some(name) = self.rows.remove(id)
            && let Some(count) = self.uses.get_mut(&(class, name.row))
        {
            *count -= 1;
            if *count == 0 {
                self.uses.remove(&(class, name.row));
            }
        }
    }

    pub(crate) fn rows(&self) -> Vec<(EntityId, CraftName)> {
        self.iter().collect()
    }

    /// Rebuild from a snapshot's rows once the units exist. `None` if a row names a unit that
    /// is not there or a row its class does not have.
    pub(crate) fn from_rows(
        rows: Vec<(EntityId, CraftName)>,
        next_id: u32,
        class_names: impl Fn(EntityId) -> Option<(ContentKey, Vec<String>)>,
    ) -> Option<CraftNames> {
        let mut out = CraftNames { rows: Table::from_rows(rows)?, uses: Default::default(), scanned: next_id };
        for (id, name) in out.rows.iter() {
            let (class, names) = class_names(id)?;
            if usize::from(name.row) >= names.len() {
                return None;
            }
            *out.uses.entry((class, name.row)).or_default() += 1;
        }
        Some(out)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("craft_names");
        h.u64(self.rows.len() as u64);
        for (id, name) in self.rows.iter() {
            h.u64(id.0 as u64);
            h.u64(name.row as u64);
            h.u64(name.repeat as u64);
        }
    }
}

impl Sim {
    /// Give every craft made since the last call its name, in ascending id order.
    pub(crate) fn assign_craft_names(&mut self) {
        let next = self.units.next_id().0;
        if self.craft_names.scanned >= next {
            return;
        }
        let from = self.craft_names.scanned;
        self.craft_names.scanned = next;
        let Some(db) = self.content.clone() else { return };
        if db.rules().pre_name_journal() {
            return;
        }
        let fresh: Vec<(EntityId, ContentKey)> = self
            .units
            .iter()
            .skip_while(|u| u.id.0 < from)
            .filter(|u| u.kind != EntityKind::Projectile)
            .map(|u| (u.id, u.def))
            .collect();
        for (id, class) in fresh {
            let Some(def) = db.unit(class) else { continue };
            let hero = def.stats.is_hero == Some(true);
            self.craft_names.assign(id, class, &def.stats.possible_craft_names, hero, &mut self.rng);
        }
    }
}
