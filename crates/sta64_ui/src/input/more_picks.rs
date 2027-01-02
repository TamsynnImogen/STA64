//! What the keys for "the next one" and "all of them" select: the next idle ship of a kind, the next trading station,
//! the next selected unit to look at.

use sta_content::UnitDef;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, Fixed, UnitView};

use crate::shared::keys::Action;

/// The kinds of the next-ship keys (read from the executable, static; Armada II family).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Combat,
    NonCombat,
    Construction,
    TradeStation,
}

/// The keys and the kind each picks.
pub const KEYS: [(Action, Kind); 4] = [
    (Action::NextCombatShip, Kind::Combat),
    (Action::NextNonCombatShip, Kind::NonCombat),
    (Action::NextConstructionShip, Kind::Construction),
    (Action::NextTradeStation, Kind::TradeStation),
];

/// The station the trade key picks beside the trading stations, by its ODF's fixed name (read from the executable,
/// static). A mod may define it.
const RECYCLE_STATION: &str = "brecycle";

impl Kind {
    /// Whether a unit of `def` is of this kind. Combat is the absence of a working class: construction, mining,
    /// cargo and repair ships say they are none, armed or not (read from the executable, static).
    pub fn has(self, def: &UnitDef) -> bool {
        let craft = sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Craft;
        let class = def.class.0.as_str();
        let works = matches!(class, "constructionrig" | "freighter" | "cargo_ship" | "repairship");
        match self {
            Kind::Combat => craft && !works,
            Kind::NonCombat => craft && works,
            Kind::Construction => craft && class == "constructionrig",
            Kind::TradeStation => class == "trading_station" || {
                let odf = def.odf.to_ascii_lowercase();
                odf.strip_suffix(".odf").unwrap_or(&odf) == RECYCLE_STATION
            },
        }
    }

    /// Whether only idle units count; a station does not work at orders.
    pub fn idle_only(self) -> bool {
        match self {
            Kind::Combat | Kind::NonCombat | Kind::Construction => true,
            Kind::TradeStation => false,
        }
    }
}

/// Whether `unit` stands still with nothing to do: not building, docked or dying (STA64's reading of "no command";
/// the original asks the unit's current command).
pub fn idle(unit: &UnitView) -> bool {
    unit.speed == Fixed::ZERO && unit.progress.is_none()
        && ![UnitFlags::BUILDING, UnitFlags::DOCKED, UnitFlags::DYING].into_iter().any(|flag| unit.flags.contains(flag))
}

/// The id after `after` in `ids`, which are in order; the first one past the end or without one before.
pub fn next(ids: &[EntityId], after: Option<EntityId>) -> Option<EntityId> {
    ids.iter().copied().find(|&id| after.is_some_and(|after| id > after)).or_else(|| ids.first().copied())
}

/// The member of `selection` after `shown`, in the selection's order; the first one when `shown` is none of them.
pub fn next_selected(selection: &[EntityId], shown: Option<EntityId>) -> Option<EntityId> {
    let place = shown.and_then(|shown| selection.iter().position(|&id| id == shown));
    selection.get(place.map_or(0, |place| (place + 1) % selection.len())).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_one_wraps() {
        let ids = [2, 5, 9].map(EntityId);
        assert_eq!(next(&ids, None), Some(ids[0]));
        assert_eq!(next(&ids, Some(ids[0])), Some(ids[1]));
        assert_eq!(next(&ids, Some(EntityId(6))), Some(ids[2]), "one that is no longer there");
        assert_eq!(next(&ids, Some(ids[2])), Some(ids[0]));
        assert_eq!(next(&[], None), None);
        let selection = [ids[2], ids[0], ids[1]];
        assert_eq!(next_selected(&selection, None), Some(ids[2]));
        assert_eq!(next_selected(&selection, Some(ids[2])), Some(ids[0]), "in the selection's order");
        assert_eq!(next_selected(&selection, Some(ids[1])), Some(ids[2]));
        assert_eq!(next_selected(&[], Some(ids[1])), None);
    }
}
