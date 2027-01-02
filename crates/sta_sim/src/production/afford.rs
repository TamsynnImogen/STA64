//! Why a player cannot pay for a build, from what a client sees ([`WorldView`]).
//!
//! The sim's own payment test ([`super::can_pay`]) and this one share [`first_short`] and
//! [`crew_short`], and both test the cost the player pays ([`WorldView::build_cost`]: the race's
//! cost rules, the match's unit cost modifier and a computer seat's handicap), so a client that asks before it sends an order gets the answer the sim will give,
//! and can name what is short. The officer test is the admission rule of [`super::officers`] over
//! the view's `[census, limit]`. Armada I's officer-quarters crew is not tested here.

use sta_content::resources::DILITHIUM;
use sta_content::{ContentDb, UnitDef};
use sta_core::{ContentKey, Fixed, PlayerId};

use super::rules::{BuildCrewRules, CrewCharge, PriceTest};
use crate::view::WorldView;

/// What is missing for a build; also what a refused start lacked first ([`crate::SimEvent::StartRefused`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Shortfall {
    /// The stock of this resource id does not cover the cost.
    Resource(usize),
    /// The officer census plus the build's officers would pass the limit.
    Officers,
    /// The Armada II family: the team crew is below the build's `crewCost`.
    Crew,
}

/// The first resource id of which `have` does not cover a positive `cost`.
pub(crate) fn first_short(price: PriceTest, have: &[Fixed], cost: &[Fixed]) -> Option<usize> {
    (0..cost.len()).find(|&i| cost[i] > Fixed::ZERO && have.get(i).is_none_or(|&h| price.lacks(i, h, cost[i])))
}

/// What a start lacks first in the order the Armada II family engines test it at the start (the producer's build start, and
/// the Fleet Operations 4 and Roots hooks' replacement activation): dilithium, officers, crew, then latinum, metal and
/// biomatter (read from the executable and the hooks, static). `stock` and `cost` are by resource id, cost already
/// scaled; the officer and crew answers come from [`super::Production::officers_admit`] and [`crew_short`].
pub(crate) fn start_shortfall(
    price: PriceTest, stock: &[Fixed], cost: &[Fixed], officers_short: bool, crew_short: bool,
) -> Option<Shortfall> {
    let resource = first_short(price, stock, cost);
    if resource == Some(DILITHIUM) {
        return Some(Shortfall::Resource(DILITHIUM));
    }
    if officers_short {
        return Some(Shortfall::Officers);
    }
    if crew_short {
        return Some(Shortfall::Crew);
    }
    resource.map(Shortfall::Resource)
}

/// Whether a team holding `crew` (`None`: no crew pool, not tested) cannot start a build of `d`:
/// in the Armada II family a build starts only when the built class's `crewCost` is at most the
/// team crew, with no exception for a cost of 0 (read from the executables and hooks, static).
/// `uses_crew`: whether the team's race pays crew ([`WorldView::uses_crew`]).
pub fn crew_short(db: &ContentDb, d: &UnitDef, uses_crew: bool, crew: Option<Fixed>) -> bool {
    let charge = BuildCrewRules::of(db.profile()).charge;
    charge == CrewCharge::WholeCrewCost && !charge.admits(d, uses_crew, crew)
}

/// The first resource id `player`'s stock lacks for the cost they pay for `d`; a player the view
/// does not hold has no stock.
pub fn resource_short(db: &ContentDb, view: &WorldView, player: PlayerId, d: &UnitDef) -> Option<usize> {
    let have = view.player(player).map_or(&[][..], |p| p.resources.as_slice());
    first_short(PriceTest::of_build(db.profile()), have, &view.build_cost(player, &d.build.cost))
}

/// Why `player` cannot start building `def` now, `None` when they can (or the view does not hold
/// them). A view limit of 0 reads as "no officer limit" (the view shows `[0, 0]` for a seat
/// without one). What is named first is what the game's own start test names.
pub fn build_shortfall(db: &ContentDb, view: &WorldView, player: PlayerId, def: ContentKey) -> Option<Shortfall> {
    use sta_content::Profile;
    let (d, p) = (db.unit(def)?, view.player(player)?);
    let officers = d.build.officers.max(Fixed::ZERO);
    let [census, limit] = p.officers;
    let officers_short = limit > Fixed::ZERO && officers > Fixed::ZERO && Fixed::from_bits(census.to_bits().saturating_add(officers.to_bits())) > limit;
    match db.profile() {
        // The order of the start itself (read from the executable and the hooks, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            let crew_short = crew_short(db, d, view.uses_crew(player), p.crew);
            start_shortfall(PriceTest::of_build(db.profile()), &p.resources, &view.build_cost(player, &d.build.cost), officers_short, crew_short)
        }
        // Every resource, then officers. Armada I: its order is not established; Native: ours, not chosen.
        Profile::Sta1Classic | Profile::Native => {
            resource_short(db, view, player, d).map(Shortfall::Resource).or(officers_short.then_some(Shortfall::Officers))
        }
    }
}
