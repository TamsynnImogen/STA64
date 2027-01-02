//! Tech availability (SIM-09): which defs a player may build, given what
//! they own, from the content db's tech tree (CON-06).
//!
//! - [`Owned`] is the [`TechState`] of one player, read off the entities.
//!   It counts **finished** entities of the player (a station still being
//!   welded does not count; a queue item does not exist yet) by def name,
//!   which is the ODF stem the tree uses. The race is the builder's race.
//!   Other-team requirements use confirmed relations and live, finished
//!   holdings. Everything is read by ascending entity id and a sorted
//!   player list, so it is deterministic and holds no state of its own:
//!   nothing here goes in the snapshot or the digest.
//! - [`build_allowed`] gates `Order::Build` (called from `Sim::apply`). A
//!   refusal is the ordinary rejection, [`SimEvent::Rejected`](crate::SimEvent),
//!   like every other refused build.
//! - A db without a tech tree (`ContentDb::tech_tree()` is `None`, as for
//!   `fake::db()`) allows everything. When there is a tree, a def it does not
//!   list ([`Availability::NotListed`]) is blocked for every seat, AI seats
//!   included, in either tree form (read from the executables and hooks,
//!   static); an AI plan that skips the technology check is
//!   [`sta_content::TechTree::allows_ai_build`]'s. The HUD's build page asks
//!   the same function.
//! - Orders check technology on admission, a mission script's where the game
//!   does ([`ScriptBuildTech`]). Deferred FO 4 yards also recheck at the head,
//!   after earlier products have entered the world.

use sta_content::{ContentDb, TechState};
use sta_content::techtree::TeamRequirement;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId};

use crate::production::rules::ScriptBuildTech;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags, WorldView};
use crate::world::{Entities, Entity, EntityKind};

/// One player's holdings as the tech tree asks for them.
pub struct Owned<'a> {
    db: &'a ContentDb,
    units: &'a Entities,
    player: PlayerId,
    race: String,
    diplomacy: Diplomacy<'a>,
    live: Option<LiveTech<'a>>,
    exclude: Option<EntityId>,
    live_only: bool,
    projected_members: std::collections::BTreeMap<ContentKey, u32>,
}

/// The live rules used by command admission and by a deferred producer queue.
#[derive(Clone, Copy)]
pub(crate) struct BuildContext<'a> {
    pub diplomacy: Diplomacy<'a>,
    pub attrs: &'a crate::attrs::Attrs,
    pub factions: &'a [(PlayerId, String)],
    pub victory: &'a crate::victory::Victory,
    pub ai_seats: &'a [PlayerId],
    /// The computer players whose current plan skips the tech test
    /// ([`CommandKind::PlanSkipsTech`](crate::command::CommandKind::PlanSkipsTech)), ascending.
    pub plan_skips_tech: &'a [PlayerId],
}

impl<'a> BuildContext<'a> {
    pub(crate) fn seat_race(self, player: PlayerId) -> Option<&'a str> {
        crate::team_pool::seat_race(self.attrs, self.factions, player)
    }

    /// The race the tech tree asks about for something `player` owns: the seat's, whatever the race of the class. The
    /// class's race stands in for a seat without one.
    fn tree_race(self, player: PlayerId, class: Option<&'a sta_content::UnitDef>) -> &'a str {
        owner_race(self.seat_race(player), class)
    }
}

/// See [`BuildContext::tree_race`].
fn owner_race<'a>(seat: Option<&'a str>, class: Option<&'a sta_content::UnitDef>) -> &'a str {
    seat.filter(|race| !race.is_empty()).unwrap_or_else(|| class.map_or("", |def| def.race.as_str()))
}

/// The race the tech tree asks about for a producer of `class` that `player` owns, as the sim's build test does: a
/// captured station follows its new owner (the tree belongs to the team; read from the hooks, static).
pub fn producer_race_in_view<'a>(view: &'a WorldView, player: PlayerId, class: &'a sta_content::UnitDef) -> &'a str {
    owner_race(view.attrs.seats.iter().find(|seat| seat.player == player).and_then(|seat| seat.race.as_deref()), Some(class))
}

#[derive(Clone, Copy)]
struct LiveTech<'a> {
    production: &'a crate::production::Production,
    context: BuildContext<'a>,
}

impl<'a> Owned<'a> {
    pub fn new(
        db: &'a ContentDb,
        units: &'a Entities,
        seats: &'a [(PlayerId, TeamId)],
        player: PlayerId,
        race: &str,
    ) -> Owned<'a> {
        Self::with_diplomacy(db, units, Diplomacy::plain(seats), player, race)
    }

    pub(crate) fn with_diplomacy(
        db: &'a ContentDb, units: &'a Entities, diplomacy: Diplomacy<'a>, player: PlayerId, race: &str,
    ) -> Self {
        Self { db, units, player, race: race.to_ascii_lowercase(), diplomacy, live: None, exclude: None, live_only: false, projected_members: Default::default() }
    }

    fn in_sim(db: &'a ContentDb, sim: &'a crate::Sim, player: PlayerId, race: &str) -> Self {
        Self::with_production(db, &sim.units, &sim.production, sim.build_context(), player, race)
    }

    fn with_production(
        db: &'a ContentDb, units: &'a Entities, production: &'a crate::production::Production,
        context: BuildContext<'a>, player: PlayerId, race: &str,
    ) -> Self {
        let mut state = Self::with_diplomacy(db, units, context.diplomacy, player, race);
        state.live = Some(LiveTech { production, context });
        state
    }

    fn held(&self, entity: &Entity) -> bool {
        entity.owner == self.player && finished(entity)
            && (!self.live_only || (entity.hull[0] > Fixed::ZERO && !entity.flags.contains(UnitFlags::DYING)))
    }

    fn excluding(mut self, id: Option<EntityId>) -> Self {
        self.exclude = id;
        self
    }
}

fn finished(e: &Entity) -> bool {
    e.progress.is_none_or(|p| p >= Fixed::ONE)
}

impl TechState for Owned<'_> {
    fn count(&self, odf: &str) -> u32 {
        let Some(key) = self.db.key(odf) else { return 0 };
        self.units
            .iter()
            .filter(|e| self.held(e) && self.db.research_satisfies(e.def, key))
            .count() as u32
    }

    fn capacity_count(&self, odf: &str) -> u32 {
        let Some(key) = self.db.key(odf) else { return 0 };
        self.units.iter()
            .filter(|e| Some(e.id) != self.exclude && self.held(e) && e.def == key)
            .count() as u32 + self.projected_members.get(&key).copied().unwrap_or(0)
    }

    fn construction_count(&self, odf: &str) -> u32 {
        let (Some(live), Some(key)) = (self.live, self.db.key(odf)) else { return 0 };
        live.production.constructions(self.db, self.units).filter(|entry| *entry == (self.player, key)).count() as u32
    }

    fn race(&self) -> &str {
        &self.race
    }

    fn module_count(&self, odf: &str) -> u32 {
        let Some(key) = self.db.key(odf) else { return 0 };
        self.units.iter().filter(|unit| {
            unit.owner == self.player && unit.def == key && finished(unit) && unit.hull[0] > Fixed::ZERO
                && !unit.flags.contains(UnitFlags::DYING)
        }).count() as u32
    }

    fn module_race(&self) -> &str {
        self.live.and_then(|live| live.context.seat_race(self.player)).unwrap_or(&self.race)
    }

    fn has_module_peer(&self, requirement: &TeamRequirement) -> bool {
        let relation = if requirement.ally { Relation::Ally } else { Relation::Enemy };
        self.diplomacy.players.iter().any(|&(other, _)| {
            if other == self.player || self.diplomacy.view(self.player, other) != relation
                || self.live.is_some_and(|live| live.context.victory.is_eliminated(other))
            {
                return false;
            }
            let holdings = self.units.iter().filter(|unit| {
                unit.owner == other && unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING) && finished(unit)
            });
            module_holdings_match(self.db, requirement, self.live.and_then(|live| live.context.seat_race(other)), holdings.map(|unit| unit.def))
        })
    }

    fn has_ally(&self, race: &str) -> bool {
        self.has_other_team(&TeamRequirement { ally: true, race: Some(race.to_owned()), objects: Vec::new() })
    }

    fn has_other_team(&self, requirement: &TeamRequirement) -> bool {
        let relation = if requirement.ally { Relation::Ally } else { Relation::Enemy };
        self.diplomacy.players.iter().any(|&(other, _)| {
            if other == self.player || self.diplomacy.confirmed(self.player, other) != relation
                || self.live.is_some_and(|live| live.context.victory.is_eliminated(other))
            {
                return false;
            }
            let holdings = self.units.iter().filter(|e| {
                e.owner == other && e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING) && finished(e)
            });
            other_holdings_match(self.db, requirement, self.live.and_then(|live| live.context.seat_race(other)), holdings.map(|e| e.def))
        })
    }
}

fn other_holdings_match(
    db: &ContentDb, requirement: &TeamRequirement, race: Option<&str>, holdings: impl Iterator<Item = ContentKey> + Clone,
) -> bool {
    let matches_race = |race: &str| requirement.race.as_deref().is_none_or(|needed| race.eq_ignore_ascii_case(needed));
    let qualified = match race.filter(|race| !race.is_empty()) {
        Some(race) => matches_race(race),
        None => holdings.clone().any(|key| db.unit(key).is_some_and(|def| matches_race(&def.race))),
    };
    qualified && requirement.matches_objects(|odf| {
        db.key(odf).is_some_and(|needed| holdings.clone().any(|held| db.research_satisfies(held, needed)))
    })
}

/// The same other-team test for consumers of a world view, such as HUD and AI.
pub fn other_team_in_view(db: &ContentDb, view: &WorldView, player: PlayerId, requirement: &TeamRequirement) -> bool {
    let Some(me) = view.player(player) else { return false };
    view.players.iter().filter(|other| other.id != player && !other.eliminated).any(|other| {
        let fallback = if me.team == other.team { Relation::Ally } else { Relation::Enemy };
        let relation = |from: &crate::view::PlayerView, to| {
            from.relations.iter().find_map(|&(id, relation)| (id == to).then_some(relation)).unwrap_or(fallback)
        };
        let a = relation(me, other.id);
        let b = relation(other, player);
        let qualifies = if requirement.ally {
            a == Relation::Ally && b == Relation::Ally
        } else {
            a == Relation::Enemy || b == Relation::Enemy
        };
        let race = view.attrs.seats.iter().find(|seat| seat.player == other.id).and_then(|seat| seat.race.as_deref());
        qualifies && other_holdings_match(db, requirement, race, view.units.iter().filter(|u| {
            u.owner == other.id && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)
                && u.progress.is_none_or(|p| p >= Fixed::ONE)
        }).map(|u| u.def))
    })
}

// The class restrictions are independent of the slot visibility flags and
// of XML other-team requirements. A captured producer keeps its class race.
fn races_allow(product: &sta_content::UnitDef, owner: Option<&str>, ally: impl FnOnce(&str) -> bool) -> bool {
    (!product.buildable_by_owner_race_only || owner.is_some_and(|r| r.eq_ignore_ascii_case(&product.race)))
        && product.required_allied_race.as_deref().is_none_or(ally)
}

/// Active alternative objectives keep eliminated allies eligible for this test.
pub fn build_requires_living_ally(view: &WorldView) -> bool {
    view.collect_latinum.is_none() && view.match_flags.is_empty() && view.planet_majority.is_none()
        && view.defended_planets.is_empty() && view.assault.is_none()
}

/// Product race gates for the palette, its hotkeys and other view consumers.
pub fn build_races_in_view(view: &WorldView, player: PlayerId, product: &sta_content::UnitDef) -> bool {
    let owner = view.attrs.seats.iter().find(|s| s.player == player).and_then(|s| s.race.as_deref());
    races_allow(product, owner, |race| required_ally_in_view(view, player, race, build_requires_living_ally(view)))
}

/// The Dominion War `requiredAlliedRace` test for consumers of a world view: a seat of `race` with an
/// alliance both sides confirmed, `player`'s own seat included
/// ([`sta_content::build_availability::required_ally_present`]). `to_the_death`: the match is to the
/// death, where an eliminated seat no longer counts.
pub fn required_ally_in_view(view: &WorldView, player: PlayerId, race: &str, to_the_death: bool) -> bool {
    let Some(me) = view.player(player) else { return false };
    let relation = |from: &crate::view::PlayerView, to: PlayerId, fallback| {
        from.relations.iter().find_map(|&(id, relation)| (id == to).then_some(relation)).unwrap_or(fallback)
    };
    let teams = view.players.iter().map(|other| {
        let fallback = if me.team == other.team { Relation::Ally } else { Relation::Enemy };
        sta_content::build_availability::AllyTeam {
            race: view.attrs.seats.iter().find(|seat| seat.player == other.id).and_then(|seat| seat.race.as_deref()),
            confirmed_ally: other.id == player
                || (relation(me, other.id, fallback) == Relation::Ally && relation(other, player, fallback) == Relation::Ally),
            eliminated: other.eliminated,
        }
    });
    sta_content::build_availability::required_ally_present(race, to_the_death, teams)
}

fn module_holdings_match(
    db: &ContentDb, requirement: &TeamRequirement, race: Option<&str>, holdings: impl Iterator<Item = ContentKey> + Clone,
) -> bool {
    let has_race = |expected: &str| race.filter(|race| !race.is_empty()).map_or_else(
        || holdings.clone().any(|key| db.unit(key).is_some_and(|unit| unit.race == expected)),
        |actual| actual == expected,
    );
    requirement.race.as_deref().is_none_or(has_race) && requirement.matches_objects(|odf| {
        db.key(odf).is_some_and(|wanted| holdings.clone().any(|held| held == wanted))
    })
}

pub fn module_peer_in_view(db: &ContentDb, view: &WorldView, player: PlayerId, requirement: &TeamRequirement) -> bool {
    let Some(me) = view.player(player) else { return false };
    let required = if requirement.ally { Relation::Ally } else { Relation::Enemy };
    view.players.iter().filter(|other| other.id != player && !other.eliminated).any(|other| {
        let fallback = if me.team == other.team { Relation::Ally } else { Relation::Enemy };
        let relation = me.relations.iter().find_map(|&(id, relation)| (id == other.id).then_some(relation)).unwrap_or(fallback);
        let race = view.attrs.seats.iter().find(|seat| seat.player == other.id).and_then(|seat| seat.race.as_deref());
        relation == required && module_holdings_match(db, requirement, race, view.units.iter().filter(|unit| {
            unit.owner == other.id && unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING)
                && unit.progress.is_none_or(|progress| progress >= Fixed::ONE)
        }).map(|unit| unit.def))
    })
}

pub(crate) fn gift_allowed(db: &ContentDb, sim: &crate::Sim, to: PlayerId, def: &sta_content::UnitDef) -> bool {
    use sta_content::techtree::Availability;
    let state = Owned::in_sim(db, sim, to, sim.seat_race(to).unwrap_or(""));
    db.tech_tree().is_none_or(|tree| matches!(tree.availability(&def.odf, &state), Availability::Available | Availability::NotListed))
}

/// Whether the order being applied may have `builder` build `what` now. False for an unknown builder (the order is
/// refused anyway). A mission script's order passes the tech tree where the game does not ask it for one
/// ([`ScriptBuildTech`]); the class gates and the yard's modules hold for every order.
pub(crate) fn build_allowed(
    db: &ContentDb,
    sim: &crate::Sim,
    builder: EntityId,
    what: ContentKey,
) -> bool {
    let Some(b) = sim.units.get(builder) else { return false };
    let definition = db.unit(b.def);
    // Class gates apply to human and AI orders even without a tech tree (#1818).
    if let Some(product) = db.unit(what)
        && !races_allow(product, sim.seat_race(b.owner), |race| {
            use sta_content::build_availability::{AllyTeam, required_ally_present};
            let diplomacy = sim.diplomacy();
            required_ally_present(race, !sim.objectives.special_mode_on(), sim.players.iter().map(|&(id, _)| AllyTeam {
                race: sim.seat_race(id),
                confirmed_ally: id == b.owner || diplomacy.confirmed(b.owner, id) == Relation::Ally,
                eliminated: sim.is_eliminated(id),
            }))
        })
    {
        return false;
    }
    // Every FO hook build refuses a yard's allied-repair upgrade once it is built or queued (read from
    // the hooks, static).
    if db.profile().has_fo_hook() && let Some(def) = definition
        && def.repair.allied_upgrade.as_deref() == db.name(what) && def.repair.allied_upgrade.is_some()
        && (sim.fleet_ops4.ally_yards.contains(&builder) || sim.production.queue(builder).iter().any(|&(key, _)| key == what))
    {
        return false;
    }
    // `isResearchedByYard`: every Fleet Operations hook sends a computer player's request for a
    // research pod with the flag to its yards instead of its research stations (read from the
    // hooks, static: the same detour in the 3.x, 4.x and Roots hooks).
    if db.profile().has_fo_hook() && let Some(def) = definition
        && sim.ai_seats.contains(&b.owner) && db.unit(what).is_some_and(|product| product.yard_research)
        && !matches!(def.class.0.as_str(), "shipyard" | "buildyard")
    {
        return false;
    }
    if db.tech_tree().is_none() && definition.and_then(|d| db.build_modules(d)).is_none() { return true; }
    let context = sim.build_context();
    let mut state = Owned::in_sim(db, sim, b.owner, context.tree_race(b.owner, definition));
    if !squad_fits(db, what, &mut state, context.ai_seats.contains(&b.owner)) { return false; }
    let asks_tree = !sim.script_order || match ScriptBuildTech::of(db.profile()) {
        ScriptBuildTech::AsOrdered => true,
        // A structure a rig places has no queue to be tested in.
        ScriptBuildTech::AsTheJobStarts => !definition.is_some_and(EntityKind::producer_def),
        ScriptBuildTech::Never => false,
    };
    modules_permit(db, b, what, &state) && (!asks_tree || tree_offers(db, b, what, &state, context))
}

/// An unpaid head contributes no capacity until construction starts.
pub(crate) fn head_allowed(
    db: &ContentDb, units: &Entities, production: &crate::production::Production,
    context: BuildContext<'_>, builder: EntityId, what: ContentKey,
) -> bool {
    let Some(b) = units.get(builder) else { return false };
    if db.tech_tree().is_none() && db.unit(b.def).and_then(|d| db.build_modules(d)).is_none() { return true; }
    let race = context.tree_race(b.owner, db.unit(b.def));
    let mut state = Owned::with_production(db, units, production, context, b.owner, race);
    state.live_only = true;
    if !squad_fits(db, what, &mut state, context.ai_seats.contains(&b.owner)) { return false; }
    modules_permit(db, b, what, &state) && tree_offers(db, b, what, &state, context)
}

/// Project the ordered physical complement through the same fleet/class-cap checks as individual builds.
fn squad_fits(db: &ContentDb, what: ContentKey, state: &mut Owned<'_>, ai: bool) -> bool {
    let Some(squad) = db.unit(what).and_then(|u| u.squadron.as_ref()) else { return true };
    let Some(tree) = db.tech_tree() else { return true };
    for name in squad.members() {
        if !tree.capacity_available_for(db, name, state, ai) { return false; }
        let Some(key) = db.key(name) else { return false };
        *state.projected_members.entry(key).or_default() += 1;
    }
    state.projected_members.clear();
    true
}

/// Whether the modules of `b` permit `what`; a producer without modules permits everything.
fn modules_permit(db: &ContentDb, b: &Entity, what: ContentKey, state: &Owned<'_>) -> bool {
    db.unit(b.def).and_then(|def| db.build_modules(def))
        .is_none_or(|modules| modules.permits_product(what, |slot| slot.missing_technology(db, state).is_none()))
}

/// Whether the tech tree offers `what` to the owner of `b`; content without a tree offers everything.
fn tree_offers(db: &ContentDb, b: &Entity, what: ContentKey, state: &Owned<'_>, context: BuildContext<'_>) -> bool {
    let Some(name) = db.name(what) else { return false };
    db.tech_tree().is_none_or(|tree| {
        let builder = db.name(b.def).unwrap_or("");
        let skips = context.plan_skips_tech.binary_search(&b.owner).is_ok();
        // A mission's computer seat is no AI seat of the match, but reports its plan like one.
        if skips || context.ai_seats.contains(&b.owner) {
            tree.allows_ai_build(db, name, builder, state, skips)
        } else {
            tree.availability_for_builder(db, name, builder, state, false).is_available()
        }
    })
}

/// Replacement checks tech and fleet capacity independently. The projected
/// census omits the retiring source; a source kept as a parent still counts.
#[allow(clippy::too_many_arguments)] // the replacement inputs, kept as separate seams
pub(crate) fn replacement_allowed(
    db: &ContentDb, sim: &crate::Sim,
    source: EntityId, what: ContentKey, ignore_tech: bool, ignore_cap: bool,
    keep_source: bool, reverse_tech: bool,
) -> (bool, bool) {
    if db.tech_tree().is_none() { return (true, true) };
    let Some(b) = sim.units.get(source) else { return (false, false) };
    replacement_allowed_for(db, sim, b.owner, b.def, (!keep_source).then_some(source), what, ignore_tech, ignore_cap, reverse_tech)
}

/// [`replacement_allowed`] for `owner`, with `builder` as the class asking and `exclude` left out
/// of the census: the test a warping-in replacement result takes on arrival
/// ([`crate::warp_in`]), when its source may be gone.
#[allow(clippy::too_many_arguments)] // the replacement inputs, kept as separate seams
pub(crate) fn replacement_allowed_for(
    db: &ContentDb, sim: &crate::Sim, owner: PlayerId, builder: ContentKey, exclude: Option<EntityId>,
    what: ContentKey, ignore_tech: bool, ignore_cap: bool, reverse_tech: bool,
) -> (bool, bool) {
    let Some(tree) = db.tech_tree() else { return (true, true) };
    let race = sim.build_context().tree_race(owner, db.unit(builder));
    let Some(name) = db.name(what) else { return (false, false) };
    let Some(builder) = db.name(builder) else { return (false, false) };
    let state = Owned::in_sim(db, sim, owner, race).excluding(exclude);
    let ai = sim.ai_seats.contains(&owner);
    let capacity = ignore_cap || tree.capacity_available_for(db, name, &state, ai);
    let tech = ignore_tech || if reverse_tech || ignore_cap {
        tree.availability_for_builder_without_capacity(db, name, builder, &state, ai).is_available()
    } else {
        // Keep XML logic groups intact: tech and capacity must hold in the
        // same alternative group, not independently in different groups.
        tree.availability_for_builder(db, name, builder, &state, ai).is_available()
    };
    (tech, capacity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, CommandKind, Edit, Order};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::{Sim, SimEvent, WorldSource};
    use sta_content::{TechTree, UnitDef};
    use sta_core::Vec3;
    use std::sync::Arc;

    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    /// `fake::db()` rebuilt, with a tech tree when given.
    fn game(tree: Option<&str>, teams: [u8; 2]) -> Sim {
        game_with(tree, teams, |_| {})
    }

    /// [`game`] with every unit passed through `patch` first, and an
    /// `edit_page` unit (a map-editor page) added.
    fn game_with(tree: Option<&str>, teams: [u8; 2], patch: impl Fn(&mut UnitDef)) -> Sim {
        game_with_extra_unit(tree, teams, patch, None)
    }

    fn game_with_extra_unit(
        tree: Option<&str>,
        teams: [u8; 2],
        patch: impl Fn(&mut UnitDef),
        extra: Option<UnitDef>,
    ) -> Sim {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            patch(&mut u);
            b = b.unit(u);
        }
        if let Some(extra) = extra {
            b = b.unit(extra);
        }
        if tree.is_some() {
            b = b.unit(UnitDef::new("edit_page", "craft"));
        }
        if let Some(t) = tree {
            // A tree starting with `#xml` stands for the XML form.
            let path = if t.trim_start().starts_with('<') { "t.xml" } else { "t.tt" };
            let (t, w) = TechTree::parse(path, t.trim_start_matches("#xml\n"));
            assert!(w.is_empty(), "{w:?}");
            let mut t = t;
            if tree.is_some_and(|x| x.starts_with("#xml")) {
                t.name = "t.xml".into();
            }
            b = b.tech_tree(t);
        }
        let seat = |id: u8, team: u8| PlayerSetup {
            id: PlayerId(id),
            team: TeamId(team),
            race: "fx".into(),
            control: if id == 0 { Control::Human } else { Control::Ai("test".into()) },
        };
        Sim::from_setup(&GameSetup {
            seed: 3,
            map: Arc::new(sta_content::MapDef::empty()),
            content: Arc::new(b.build().unwrap()),
            players: vec![seat(0, teams[0]), seat(1, teams[1])],
            options: GameOptions::default(),
        })
    }

    fn at() -> Vec3 {
        Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO }
    }

    fn spawn(sim: &mut Sim, odf: &str, owner: PlayerId) -> EntityId {
        let k = sim.content().unwrap().key(odf).unwrap();
        sim.spawn_def(k, owner, at(), (Fixed::ZERO, Fixed::ONE)).unwrap()
    }

    /// Whether the build order is accepted.
    fn build(sim: &mut Sim, who: PlayerId, yard: EntityId, odf: &str) -> bool {
        let what = sim.content().unwrap().key(odf).unwrap();
        let c = Command { player: who, seq: 1, kind: CommandKind::Order(Order::Build { builder: yard, what, at: None }) };
        !sim.step(&[c]).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
    }

    const TREE: &str = "fx_cruiser 0\nfx_frigate 1 fx_station\nfx_yard 0\nfx_station 0\n";

    #[test]
    fn symbolic_module_gates_use_completed_objects_and_one_eligible_peer() {
        use sta_content::{Overrides, Profile};

        let definitions = [
            ("yard", "classLabel = \"buildyard\"\nmaxHealth = 100\nmoduleConf = \"choices\"\nbuildItem0 = \"scout\""),
            ("choices", "numberOfModules = 1\nModule0Type = \"a\"\nModule0RequiredTechnology = \"lab\"\nModule0PseudoTechnology = \"slot_gate\"\naTypeAllowed = 1\nbuildItem0code = \"a\""),
            ("scout", "classLabel = \"craft\"\nmaxHealth = 100"),
            ("lab", "classLabel = \"research\"\nmaxHealth = 100"),
            ("relay", "classLabel = \"sensor\"\nmaxHealth = 100"),
            ("station", "classLabel = \"starbase\"\nmaxHealth = 100"),
            ("prohibited", "classLabel = \"research\"\nmaxHealth = 100"),
        ];
        let names: Vec<_> = definitions.iter().map(|(name, _)| name.to_string()).collect();
        let (db, _) = sta_content::odf::load_with(Profile::FleetOps4, &Overrides::default(), &names, &mut |key, _| {
            definitions.iter().find(|(name, _)| *name == key.trim_end_matches(".odf")).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let (tree, warnings) = TechTree::load("custom.xml", &mut |name| Some(match name {
            "custom.xml" => r#"<techtree>
                <include File="included.xml"/>
                <object ODF="scout"/>
                <object MODULE="SLOT_GATE">
                    <requirement logicGroups="1,2"><obj>relay</obj></requirement>
                    <requirement logicGroups="2"><obj mustNotHave="true">undefined</obj></requirement>
                    <requirement/>
                </object>
            </techtree>"#,
            "included.xml" => r#"<techtree><object MODULE="slot_gate.odf">
                <requirement race="fixture" logicGroups="1">
                    <obj mustNotHave="true">prohibited</obj>
                    <ally race="peer"><obj>station</obj><obj>lab</obj></ally>
                </requirement>
            </object></techtree>"#,
            _ => return None,
        }.into()));
        assert!(warnings.is_empty(), "{warnings:?}");
        let legacy = db.with_tech_tree(tree);
        let db = Arc::new(legacy.clone().with_rules(legacy.rules().clone().with_a2fo_module_technology(true)));
        assert_ne!(db.hash(), legacy.hash());
        assert!(!db.with_legacy_feature_rules(legacy.hash()).unwrap().rules().a2fo_module_technology());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 1, content: db.clone(), map: Arc::new(sta_content::MapDef::empty()),
            players: (0..3).map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(0),
                race: if id == 0 { "fixture" } else { "peer" }.into(), control: Control::Human }).collect(),
            options: GameOptions::default(),
        });
        let yard = spawn(&mut sim, "yard", P0);
        let relay = spawn(&mut sim, "relay", P0);
        sim.units.get_mut(relay).unwrap().progress = Some(Fixed::from_f64(0.5));
        spawn(&mut sim, "station", P1);
        spawn(&mut sim, "lab", PlayerId(2));
        assert!(!build(&mut sim, P0, yard, "scout"));
        spawn(&mut sim, "lab", P1);
        assert!(!build(&mut sim, P0, yard, "scout"), "the native gate also requires our own lab");
        spawn(&mut sim, "lab", P0);
        assert!(!build(&mut sim, P0, yard, "scout"), "an unfinished relay does not count");
        sim.units.get_mut(relay).unwrap().progress = None;
        let banned = spawn(&mut sim, "prohibited", P0);
        assert!(!build(&mut sim, P0, yard, "scout"));
        sim.despawn_removed(banned);
        assert!(build(&mut sim, P0, yard, "scout"));
    }

    #[test]
    fn rejected_until_the_prerequisite_exists() {
        let mut sim = game(Some(TREE), [0, 1]);
        let yard = spawn(&mut sim, "fx_yard", P0);
        assert!(build(&mut sim, P0, yard, "fx_cruiser"));
        assert!(!build(&mut sim, P0, yard, "fx_frigate"));
        // Another player's station does not unlock it.
        spawn(&mut sim, "fx_station", P1);
        assert!(!build(&mut sim, P0, yard, "fx_frigate"));
        // One still welding does not either.
        let welding = spawn(&mut sim, "fx_station", P0);
        sim.units.get_mut(welding).unwrap().progress = Some(Fixed::from_f64(0.5));
        assert!(!build(&mut sim, P0, yard, "fx_frigate"));
        sim.units.get_mut(welding).unwrap().progress = None;
        assert!(build(&mut sim, P0, yard, "fx_frigate"));
    }

    /// A yard that also lists an editor page.
    fn yard_game(tree: &str) -> Sim {
        game_with(Some(tree), [0, 1], |u| {
            if u.odf == "fx_yard" {
                u.build.list.push(sta_content::DefRef::new("edit_page"));
            }
        })
    }

    /// An XML tree that does not list the cruiser: no seat may build it, AI seats included,
    /// and no editor page either (no game offers an unlisted item; read from the executables
    /// and hooks, static).
    #[test]
    fn an_xml_tree_that_omits_an_item_refuses_it_for_every_seat() {
        let mut sim = yard_game("#xml\nfx_yard 0\nfx_frigate 0\n");
        let mine = spawn(&mut sim, "fx_yard", P0);
        let theirs = spawn(&mut sim, "fx_yard", P1);
        assert!(build(&mut sim, P0, mine, "fx_frigate"), "listed: unchanged");
        assert!(!build(&mut sim, P0, mine, "fx_cruiser"), "omitted: refused");
        assert!(!build(&mut sim, P1, theirs, "fx_cruiser"), "omitted: refused for the AI seat");
        assert!(!build(&mut sim, P1, theirs, "edit_page"));
    }

    /// `isResearchedByYard`: every Fleet Operations hook sends a computer player's research pod
    /// with the flag to its yards (read from the hooks, static); stock Armada II has no such key.
    #[test]
    fn a_computer_players_yard_researched_pod_is_built_by_yards_under_every_hook() {
        use sta_content::{DefRef, Profile};
        for (profile, routed) in [(Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Sta2Classic, false)] {
            let mut pod = UnitDef::new("pod", "researchpod");
            pod.hull = Fixed::from_int(10);
            pod.yard_research = true;
            let mut station = UnitDef::new("lab", "starbase");
            station.hull = Fixed::from_int(100);
            station.build.list = vec![DefRef::new("pod")];
            let mut yard = UnitDef::new("dock", "shipyard");
            yard.hull = Fixed::from_int(100);
            yard.build.list = vec![DefRef::new("pod")];
            let db = ContentDb::builder().profile(profile).features(profile.features()).unit(pod).unit(station).unit(yard).build().unwrap();
            let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(),
                control: if id == 0 { Control::Human } else { Control::Ai("test".into()) } };
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db),
                players: vec![seat(0), seat(1)], options: GameOptions::default(),
            });
            let (lab, dock, human_lab) = (spawn(&mut sim, "lab", P1), spawn(&mut sim, "dock", P1), spawn(&mut sim, "lab", P0));
            assert_eq!(build(&mut sim, P1, lab, "pod"), !routed, "{profile:?}: the computer's research station");
            assert!(build(&mut sim, P1, dock, "pod"), "{profile:?}: the computer's yard");
            assert!(build(&mut sim, P0, human_lab, "pod"), "{profile:?}: a player is not routed");
        }
    }

    #[test]
    fn a_withheld_def_stays_blocked_even_for_ai() {
        let mut sim = yard_game("fx_yard 0\nfx_cruiser -1\n");
        let mine = spawn(&mut sim, "fx_yard", P0);
        let theirs = spawn(&mut sim, "fx_yard", P1);
        assert!(!build(&mut sim, P0, mine, "fx_cruiser"));
        assert!(!build(&mut sim, P1, theirs, "fx_cruiser"));
    }

    /// A map's own text tree restricts by leaving items out: the sim refuses an unlisted item
    /// even for a builder without flagged slots, for humans and AI seats alike; listed items are
    /// unchanged. (Armada I and II executables, static.)
    #[test]
    fn a_text_tree_that_omits_an_item_refuses_it_for_every_seat() {
        let mut sim = yard_game("fx_yard 0\nfx_frigate 0\n");
        let mine = spawn(&mut sim, "fx_yard", P0);
        let theirs = spawn(&mut sim, "fx_yard", P1);
        assert!(build(&mut sim, P0, mine, "fx_frigate"), "listed: unchanged");
        assert!(!build(&mut sim, P0, mine, "fx_cruiser"), "omitted: refused");
        assert!(!build(&mut sim, P1, theirs, "fx_cruiser"), "omitted: refused for the AI seat");
    }

    /// The restriction is part of the content, so it survives a snapshot reload with the same
    /// content and a reload with the default tree is refused loudly.
    #[test]
    fn the_restriction_survives_a_snapshot_reload_and_a_wrong_tree_is_refused() {
        let mut sim = yard_game("fx_yard 0\nfx_frigate 0\n");
        spawn(&mut sim, "fx_yard", P0);
        let bytes = sim.snapshot();
        let db = sim.content().unwrap().clone();
        let mut loaded = Sim::from_snapshot(&bytes, Some(db.clone())).unwrap();
        let yard = loaded.units.iter().find(|e| e.owner == P0).map(|e| e.id).unwrap();
        assert!(build(&mut loaded, P0, yard, "fx_frigate"));
        assert!(!build(&mut loaded, P0, yard, "fx_cruiser"));
        let other = yard_game("fx_yard 0\nfx_frigate 0\nfx_cruiser 0\n");
        let wrong = other.content().unwrap().clone();
        assert!(matches!(Sim::from_snapshot(&bytes, Some(wrong)), Err(crate::snapshot::SnapshotError::ContentMismatch { .. })));
    }

    #[test]
    fn no_tree_allows_everything() {
        let mut sim = game(None, [0, 1]);
        let yard = spawn(&mut sim, "fx_yard", P0);
        assert!(build(&mut sim, P0, yard, "fx_cruiser"));
        assert!(build(&mut sim, P0, yard, "fx_frigate"));
    }

    #[test]
    fn allies_are_teammates_owning_the_race() {
        let mut sim = game(None, [0, 0]);
        spawn(&mut sim, "fx_cruiser", P1);
        let db = sim.content().unwrap().clone();
        let race = db.unit(db.key("fx_cruiser").unwrap()).unwrap().race.clone();
        let team = [(P0, TeamId(0)), (P1, TeamId(0))];
        let o = Owned::new(&db, &sim.units, &team, P0, "FX");
        assert_eq!(o.race(), "fx");
        assert!(o.has_ally(&race));
        let apart = [(P0, TeamId(0)), (P1, TeamId(1))];
        assert!(!Owned::new(&db, &sim.units, &apart, P0, "fx").has_ally(&race));
    }

    #[test]
    fn class_race_gates_follow_the_current_owner_and_confirmed_alliances_without_a_tree() {
        let mut sim = game_with(None, [0, 1], |unit| {
            if unit.odf == "fx_cruiser" {
                unit.race = "visitors".into();
                unit.buildable_by_owner_race_only = true;
                unit.required_allied_race = Some("fx".into());
            }
        });
        let yard = spawn(&mut sim, "fx_yard", P0);
        let db = sim.content().unwrap().clone();
        let product = db.key("fx_cruiser").unwrap();
        let check = |sim: &Sim, expected| {
            let owner = sim.unit(yard).unwrap().owner;
            assert_eq!(build_allowed(&db, sim, yard, product), expected);
            assert_eq!(build_races_in_view(&sim.view(), owner, db.unit(product).unwrap()), expected);
        };
        check(&sim, false);
        sim.attrs.set_player_race(P1, "visitors");
        sim.units.get_mut(yard).unwrap().owner = P1;
        check(&sim, false);
        sim.set_relation(P1, P0, Relation::Ally);
        check(&sim, false);
        sim.set_relation(P0, P1, Relation::Ally);
        check(&sim, true);
        sim.set_relation(P1, P0, Relation::Enemy);
        check(&sim, false);
        sim.set_relation(P1, P0, Relation::Ally);
        sim.objectives.eliminate(P0, &mut Vec::new());
        check(&sim, false);
        sim.objectives.set_latinum_goal(Fixed::ONE);
        check(&sim, true);
    }

    /// A captured yard builds by its new owner's race: at the order, for the head of its queue and in the view.
    #[test]
    fn a_captured_yard_asks_the_tree_for_its_owners_race() {
        let xml = "<techtree><object ODF=\"fx_yard.odf\"/>\
            <object ODF=\"fx_cruiser.odf\"><requirement race=\"fx\"/></object>\
            <object ODF=\"fx_frigate.odf\"><requirement race=\"visitors\"/></object></techtree>";
        let mut sim = game(Some(xml), [0, 1]);
        sim.attrs.set_player_race(P1, "visitors");
        let yard = spawn(&mut sim, "fx_yard", P0);
        let db = sim.content().unwrap().clone();
        let [cruiser, frigate] = ["fx_cruiser", "fx_frigate"].map(|odf| db.key(odf).unwrap());
        let class = db.unit(db.key("fx_yard").unwrap()).unwrap();
        for (owner, race, allowed) in [(P0, "fx", cruiser), (P1, "visitors", frigate)] {
            sim.units.get_mut(yard).unwrap().owner = owner;
            for what in [cruiser, frigate] {
                assert_eq!(build_allowed(&db, &sim, yard, what), what == allowed, "{owner:?}");
                assert_eq!(head_allowed(&db, &sim.units, &sim.production, sim.build_context(), yard, what), what == allowed, "{owner:?}");
            }
            assert_eq!(producer_race_in_view(&sim.view(), owner, class), race);
        }
    }

    /// Armada II family: a mission script's build of an item the tree does not offer is queued. Armada II and Fleet
    /// Operations 3.x build it; Fleet Operations 4 and Roots ask the tree as the job starts, and it leaves the queue.
    #[test]
    fn a_script_queues_a_build_the_tech_tree_does_not_offer() {
        use sta_content::Profile;
        let fake = sta_content::fake::db();
        for (profile, queued, started) in [
            (Profile::Sta1Classic, false, false), (Profile::Native, false, false),
            (Profile::Sta2Classic, true, true), (Profile::Fo3, true, true),
            (Profile::FleetOps4, true, false), (Profile::Fo4, true, false),
        ] {
            let mut b = ContentDb::builder().profile(profile).features(profile.features());
            for w in fake.weapons() {
                b = b.weapon(w.clone());
            }
            for u in fake.units() {
                b = b.unit(u.clone());
            }
            let (tree, warnings) = TechTree::parse("t.tt", TREE);
            assert!(warnings.is_empty(), "{warnings:?}");
            let content = Arc::new(b.tech_tree(tree).build().unwrap());
            let what = content.key("fx_frigate").unwrap();
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 3, map: Arc::new(sta_content::MapDef::empty()), content,
                players: vec![PlayerSetup { id: P0, team: TeamId(0), race: "fx".into(), control: Control::Human }],
                options: GameOptions::default(),
            });
            let yard = spawn(&mut sim, "fx_yard", P0);
            for slot in 0..4 {
                sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(P0, slot, Fixed::from_int(5000))) }]);
            }
            assert!(!build(&mut sim, P0, yard, "fx_frigate"), "{profile:?}: a player");
            let order = Order::Build { builder: yard, what, at: None };
            let events = sim.step(&[Command { player: P0, seq: 2, kind: CommandKind::ScriptOrder(order) }]).events;
            assert_eq!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), queued, "{profile:?}: queued");
            assert_eq!(events.iter().any(|e| matches!(e, SimEvent::BuildStarted { .. })), started, "{profile:?}: started");
            assert_eq!(sim.production.queue(yard).len(), usize::from(started), "{profile:?}: still in the queue");
        }
    }

    #[test]
    fn the_owners_own_race_satisfies_the_product_alliance_gate() {
        let mut sim = game_with(None, [0, 1], |unit| {
            if unit.odf == "fx_cruiser" {
                unit.required_allied_race = Some("FX".into());
            }
        });
        sim.attrs.set_player_race(P1, "visitors");
        let yard = spawn(&mut sim, "fx_yard", P0);
        let db = sim.content().unwrap();
        assert!(build_allowed(db, &sim, yard, db.key("fx_cruiser").unwrap()));
    }

    #[test]
    fn enemy_and_ally_prerequisites_check_the_other_seats_holdings() {
        let (tree, warnings) = TechTree::parse("test.xml", r#"
            <techtree>
                <object ODF="fx_frigate"><requirement><enemy><obj>fx_cruiser</obj></enemy></requirement></object>
                <object ODF="fx_cruiser"><requirement><ally><obj>fx_frigate</obj></ally></requirement></object>
            </techtree>
        "#);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut sim = game(None, [0, 1]);
        spawn(&mut sim, "fx_cruiser", P0);
        let db = sim.content().unwrap().clone();
        let state = Owned::new(&db, &sim.units, &sim.players, P0, "fx");
        assert!(!tree.availability("fx_frigate", &state).is_available(), "own holdings do not qualify");
        spawn(&mut sim, "fx_cruiser", P1);
        let state = Owned::new(&db, &sim.units, &sim.players, P0, "fx");
        assert!(tree.availability("fx_frigate", &state).is_available());
        let teamed = [(P0, TeamId(0)), (P1, TeamId(0))];
        let state = Owned::new(&db, &sim.units, &teamed, P0, "fx");
        assert!(!tree.availability("fx_frigate", &state).is_available());
        assert!(!tree.availability("fx_cruiser", &state).is_available());
        spawn(&mut sim, "fx_frigate", P1);
        let state = Owned::new(&db, &sim.units, &teamed, P0, "fx");
        assert!(tree.availability("fx_cruiser", &state).is_available());
    }

    #[test]
    fn other_team_race_follows_the_seat_even_when_its_ships_have_a_different_race() {
        let mut sim = game(None, [0, 1]);
        spawn(&mut sim, "fx_yard", P0);
        spawn(&mut sim, "fx_cruiser", P1);
        let db = sim.content().unwrap().clone();
        let requirement = TeamRequirement { ally: false, race: Some("fx".into()), objects: vec![("fx_cruiser".into(), false)] };
        let checks = |sim: &Sim| (
            Owned::in_sim(&db, sim, P0, "fx").has_other_team(&requirement),
            other_team_in_view(&db, &sim.view(), P0, &requirement),
        );
        assert_eq!(checks(&sim), (true, true));
        sim.attrs.set_player_race(P1, "other");
        assert_eq!(checks(&sim), (false, false));
    }

    #[test]
    fn tree_changes_the_content_hash_only_when_present() {
        let a = game(None, [0, 1]);
        let b = game(Some(TREE), [0, 1]);
        let c = game(Some(TREE), [0, 1]);
        assert_ne!(a.content().unwrap().hash(), b.content().unwrap().hash());
        assert_eq!(b.content().unwrap().hash(), c.content().unwrap().hash());
    }

    /// SIM-44: a unit's `fleetCapFile` list refuses the build at the cap, without a charge.
    #[test]
    fn a_fleet_cap_refuses_the_build_at_the_cap_and_charges_nothing() {
        let cap = std::sync::Arc::new(sta_content::CapacityList { name: "cruisercap".into(), max: 2, members: vec![("fx_cruiser".into(), 1)], ..Default::default() });
        let mut sim = game_with(Some(TREE), [0, 1], |u| if u.odf == "fx_cruiser" { u.fleet_cap = Some(cap.clone()) });
        let yard = spawn(&mut sim, "fx_yard", P0);
        spawn(&mut sim, "fx_cruiser", P0);
        assert!(build(&mut sim, P0, yard, "fx_cruiser"), "1 of 2: room");
        spawn(&mut sim, "fx_cruiser", P0);
        let before = sim.economy.stock_of(P0);
        assert!(!build(&mut sim, P0, yard, "fx_cruiser"), "2 of 2: full");
        assert_eq!(sim.economy.stock_of(P0), before, "a refused build is not charged");
        // Another player's cruisers do not count.
        let mut other = game_with(Some(TREE), [0, 1], |u| if u.odf == "fx_cruiser" { u.fleet_cap = Some(cap.clone()) });
        let yard = spawn(&mut other, "fx_yard", P0);
        spawn(&mut other, "fx_cruiser", P1);
        spawn(&mut other, "fx_cruiser", P1);
        assert!(build(&mut other, P0, yard, "fx_cruiser"));
    }

    /// The view tells the computer player and the HUD what a fleet cap counts as being built, with a text tree too: else
    /// they offer a build the sim refuses.
    #[test]
    fn the_view_counts_builds_for_a_fleet_cap_under_a_text_tree() {
        let cap = std::sync::Arc::new(sta_content::CapacityList {
            name: "cruisercap".into(), max: 1, count_constructions: true, members: vec![("fx_cruiser".into(), 1)], ..Default::default()
        });
        let mut sim = game_with(Some(TREE), [0, 1], |u| if u.odf == "fx_cruiser" { u.fleet_cap = Some(cap.clone()) });
        assert!(sim.content().unwrap().tech_tree().unwrap().is_text());
        let cruiser = sim.content().unwrap().key("fx_cruiser").unwrap();
        let yard = spawn(&mut sim, "fx_yard", P0);
        for slot in 0..4 {
            sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Cargo(P0, slot, Fixed::from_int(5000))) }]);
        }
        assert_eq!(sim.view().construction_count(P0, cruiser), 0);
        assert!(build(&mut sim, P0, yard, "fx_cruiser"));
        assert_eq!(sim.view().construction_count(P0, cruiser), 1);
        assert!(!build(&mut sim, P0, yard, "fx_cruiser"), "the one being built fills the cap");
    }

    #[test]
    fn xml_limits_count_the_prepaid_queue_but_only_active_deferred_jobs() {
        let tree = r#"<techtree>
            <object ODF="fx_cruiser"><requirement><cap maxCapValue="2"/></requirement></object>
            <object ODF="fx_frigate"><requirement><cap maxCapValue="1" countConstructions="false"/></requirement></object>
        </techtree>"#;
        for prepaid in [false, true] {
            let mut sim = game_with(Some(tree), [0, 1], |u| {
                if u.odf == "fx_yard" {
                    let mut features = sta_content::fake::db().features().clone();
                    features.pay_on_queue = prepaid;
                    u.features = Some(features);
                }
            });
            let yard = spawn(&mut sim, "fx_yard", P0);
            sim.step(&[Command { player: PlayerId::BENCH, seq: 0,
                kind: CommandKind::Edit(Edit::Cargo(P0, 0, Fixed::from_int(5000))) }]);
            assert_eq!(sim.economy.stock_of(P0)[0], Fixed::from_int(5000));
            assert!(build(&mut sim, P0, yard, "fx_cruiser"));
            assert!(build(&mut sim, P0, yard, "fx_cruiser"));
            let cruiser = sim.content().unwrap().key("fx_cruiser").unwrap();
            let restored = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
            assert_eq!(sim.view().construction_count(P0, cruiser), if prepaid { 2 } else { 1 });
            assert_eq!(sim.view().construction_count(P0, cruiser), restored.view().construction_count(P0, cruiser));
            assert_eq!(build(&mut sim, P0, yard, "fx_cruiser"), !prepaid);
            assert!(build(&mut sim, P0, yard, "fx_frigate"));
            assert!(build(&mut sim, P0, yard, "fx_frigate"));
        }
    }

    #[test]
    fn a_fleet_cap_pod_counts_only_when_owned_and_finished_and_survives_snapshot() {
        // The installed Roots tech1.xml uses a signed cap weight for all_ai_pod.
        let cap = std::sync::Arc::new(sta_content::CapacityList {
            name: "fx_unitcap_pod".into(),
            max: 2,
            members: vec![("fx_cruiser".into(), 1), ("fx_unitcap_pod".into(), -1)],
            ..Default::default()
        });
        let mut pod = UnitDef::new("fx_unitcap_pod", "pod");
        pod.race = "fx".into();
        pod.hull = Fixed::from_int(100);
        let mut sim = game_with_extra_unit(Some(TREE), [0, 1], |u| {
            if u.odf == "fx_cruiser" {
                u.fleet_cap = Some(cap.clone());
            }
        }, Some(pod));
        let yard = spawn(&mut sim, "fx_yard", P0);
        spawn(&mut sim, "fx_cruiser", P0);
        spawn(&mut sim, "fx_cruiser", P0);
        let before = sim.economy.stock_of(P0);
        assert!(!build(&mut sim, P0, yard, "fx_cruiser"), "2 owned cruisers fill the cap");
        assert_eq!(sim.economy.stock_of(P0), before, "a refused build is not charged");

        spawn(&mut sim, "fx_unitcap_pod", P1);
        assert!(!build(&mut sim, P0, yard, "fx_cruiser"), "a rival pod does not free capacity");
        let unfinished = spawn(&mut sim, "fx_unitcap_pod", P0);
        sim.units.get_mut(unfinished).unwrap().progress = Some(Fixed::from_f64(0.5));
        assert!(!build(&mut sim, P0, yard, "fx_cruiser"), "an unfinished own pod does not free capacity");
        sim.units.get_mut(unfinished).unwrap().progress = None;

        let snapshot = sim.snapshot();
        let mut restored = Sim::from_snapshot(&snapshot, sim.content().cloned()).unwrap();
        assert_eq!(restored.snapshot(), snapshot);
        assert_eq!(restored.digest(), sim.digest());

        assert!(build(&mut sim, P0, yard, "fx_cruiser"), "the finished own pod leaves room for a third cruiser");
        assert!(build(&mut restored, P0, yard, "fx_cruiser"), "the third cruiser is admitted after restore");
        assert_eq!(sim.production_view(), restored.production_view());
        assert_eq!(sim.digest(), restored.digest());
    }
}
