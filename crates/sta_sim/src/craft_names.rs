//! Craft names drawn by the simulation (`possibleCraftNames`).
//!
//! The rule is read from the executable, static, for the Armada II family (Sta2Classic, Fo3,
//! FleetOps4; Fo4 derived: the routine is unchanged there) and Armada I (Sta1Classic). When a craft
//! is created the engine draws an index into its class's name list from the simulation's random
//! sequence. A craft that is not a hero and drew a name some live craft of its class already
//! carries takes the first name no live craft of the class carries instead; a hero keeps the draw.
//! Each class counts, per name, the live craft carrying it: a name already carried by `n` craft
//! gets the suffix `-A`, `-B`, ... by `n` (`'A' + (n - 1) mod 26`), and the count falls again when
//! a craft is removed. The counter belongs to the class, not to a player: the same count covers
//! every seat. Armada I adds the suffix only when a craft that is not a hero found every name of
//! its class in use: a hero, or a craft handed an entry, keeps a carried name plain; the counter
//! counts it all the same.
//!
//! A craft that takes another's place is named by the engine's name setter
//! ([`Sim::set_craft_name`]) after its own draw, so the draw still uses the random sequence. Text
//! that matches an entry of the craft's class (ASCII case ignored) gives it that entry, counted and
//! suffixed as above; any other text (a suffixed name, a name of another class) is kept as written
//! and the craft holds no entry. Who hands a name on:
//! - Armada II family: a separation (both halves take the ship's name), the rejoined ship (the
//!   saucer's name) and a combat copy; read from the executable, static (Fleet Operations and Roots
//!   derived, those routines being the stock ones);
//! - an evolver, to what it turns into: as above, but not in Roots, whose engine drops the step
//!   (read from the executables, static);
//! - the Fleet Operations hooks: a rank promotion always, a replacement weapon when it sets
//!   `replacementKeepName`, for every result; read from the hooks, static. STA64's own profile
//!   follows them;
//! - Armada I: only a combat copy, which is handed the entry itself (read from the executable,
//!   static).
//!
//! The setter also takes a script's name for a craft in every profile but Armada I's, where that
//! name stays an override over the drawn one.
//!
//! A blank entry (`""`) is a row like any other: the engine's list reader keeps it, the draw is
//! over every row and the first-unused search may land on it (read from the executable, static).
//! A craft that drew one carries no name; the HUD shows its type caption.
//!
//! Choices the executable does not settle (grade: not measured, each a line in
//! `docs/todo/craft-names.md`):
//! - Names are drawn when the craft exists in the world (a unit under construction included),
//!   at the end of the tick that created it (a spawn outside a tick and map load at once), in
//!   ascending id order. Ids follow creation order, so craft of one tick are named in the order
//!   the engine's constructors would name them. A craft that is handed a name draws when it is
//!   handed over, while the craft it comes from still counts, as in the engine.

use serde::{Deserialize, Serialize};
use sta_content::Profile;
use sta_core::{ContentKey, EntityId};

use crate::switches::MAX_NAME_BYTES;
use crate::world::{EntityKind, Fnv, Table};
use crate::{Rng, Sim};

/// The name one craft carries: its row in the class's `possibleCraftNames` and how many live
/// craft of the class carried that name when it took it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftName {
    /// Source row of the name in the class's list.
    pub row: u16,
    /// Live craft of the class that already carried the name; the suffix follows from it. 0 for a
    /// repeated name Armada I shows without a suffix.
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
    /// `plain_hero`: Armada I, where a hero's repeated name gets no suffix.
    fn assign(&mut self, id: EntityId, class: ContentKey, names: &[String], hero: bool, plain_hero: bool, rng: &mut Rng) {
        // Every row counts, a blank one included: the engine draws over the whole list.
        let rows = names.len().min(usize::from(u16::MAX)) as u16;
        if rows == 0 {
            return;
        }
        let mut row = (rng.next_u64() % u64::from(rows)) as u16;
        if !hero && self.used(class, row) != 0
            && let Some(free) = (0..rows).find(|&r| self.used(class, r) == 0)
        {
            row = free;
        }
        self.take(id, class, row, !(hero && plain_hero));
    }

    fn used(&self, class: ContentKey, row: u16) -> u32 {
        self.uses.get(&(class, row)).copied().unwrap_or(0)
    }

    /// The craft, which holds no entry, takes `row`; `suffixed`: by the entry's count.
    fn take(&mut self, id: EntityId, class: ContentKey, row: u16, suffixed: bool) {
        let count = self.uses.entry((class, row)).or_default();
        let repeat = if suffixed { *count } else { 0 };
        *count += 1;
        self.rows.insert(id, CraftName { row, repeat });
    }

    /// A craft left the world (the original's destructor) or gives its entry back: the name is free again.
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

/// `name` within the length a name text may have, cut at a character boundary.
fn cut(name: &str) -> String {
    name[..name.floor_char_boundary(MAX_NAME_BYTES)].to_owned()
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
            let plain_hero = db.profile() == Profile::Sta1Classic;
            self.craft_names.assign(id, class, &def.stats.possible_craft_names, hero, plain_hero, &mut self.rng);
        }
    }

    /// The name a craft hands on: the one set as text, else its entry with the suffix, as shown.
    /// `None` for a craft that never had one (its class lists none); a craft whose name was
    /// emptied, or that drew a blank entry, hands on the empty name, a blank entry with a letter
    /// the letter alone.
    pub(crate) fn carried_craft_name(&self, id: EntityId) -> Option<String> {
        if let Some(text) = self.switches.get(id).name {
            return Some(text);
        }
        let db = self.content.as_deref()?;
        let names = &db.unit(self.units.get(id)?.def)?.stats.possible_craft_names;
        if names.is_empty() || db.rules().pre_name_journal() {
            return None;
        }
        let base = self.craft_names.rows.get(id).and_then(|name| Some((name, names.get(usize::from(name.row))?)));
        Some(base.map_or_else(String::new, |(name, base)| name.display(if base.trim().is_empty() { "" } else { base })))
    }

    /// [`Sim::carried_craft_name`] of a craft that is being replaced: one made earlier in the same
    /// tick draws its name first, as the engine's constructor would have.
    pub(crate) fn handed_on_craft_name(&mut self, id: EntityId) -> Option<String> {
        self.assign_craft_names();
        self.carried_craft_name(id)
    }

    /// The engine's name setter (see the module's documentation).
    pub(crate) fn set_craft_name(&mut self, id: EntityId, text: &str) {
        // A new craft draws first.
        self.assign_craft_names();
        let Some(db) = self.content.clone() else { return };
        let Some(class) = self.units.get(id).map(|unit| unit.def) else { return };
        let Some(def) = db.unit(class) else { return };
        self.craft_names.forget(id, class);
        let row = def.stats.possible_craft_names.iter().take(usize::from(u16::MAX))
            .position(|name| name.eq_ignore_ascii_case(text))
            .filter(|_| !db.rules().pre_name_journal());
        let mut kept = None;
        if let Some(row) = row {
            self.craft_names.take(id, class, row as u16, db.profile() != Profile::Sta1Classic);
        } else if !text.is_empty() {
            kept = Some(cut(text));
        }
        self.switches.set_name(id, kept);
    }

    /// A script's name that is an entry of the class's list is kept as text too, with its suffix:
    /// the client shows a text before the name its map gave the craft, and the entry after it.
    pub(crate) fn show_entry_as_text(&mut self, id: EntityId) {
        if self.craft_names.rows.get(id).is_some()
            && let Some(name) = self.carried_craft_name(id).filter(|name| !name.is_empty())
        {
            self.switches.set_name(id, Some(cut(&name)));
        }
    }

    /// Name a combat copy after its original, a craft of the same class.
    pub(crate) fn copy_craft_name(&mut self, original: EntityId, copy: EntityId) {
        if self.content.as_deref().is_none_or(|db| db.profile() != Profile::Sta1Classic) {
            let name = self.carried_craft_name(original).unwrap_or_default();
            self.set_craft_name(copy, &name);
            return;
        }
        self.assign_craft_names();
        if let Some(class) = self.units.get(copy).map(|unit| unit.def)
            && let Some(row) = self.craft_names.rows.get(original).map(|name| name.row)
        {
            self.craft_names.forget(copy, class);
            self.craft_names.take(copy, class, row, false);
        }
    }
}
