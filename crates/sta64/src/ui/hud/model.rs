//! What the HUD shows, as plain data computed from the world (no Bevy UI):
//! the info panel, the command grid with its build page, and the resources
//! strip. The systems in `panels.rs` draw these and rebuild a panel only when
//! its model changes.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::Resource;
use sta_content::{Availability, ContentDb, Owned, ResourceModel, TechState, Unmet, UnitDef};
use sta_sim::command::{CommandKind, Order};
use sta_sim::world::EntityKind;
use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_WEDGE};
use sta_sim::production::view::{ProductionView, ResearchBlock};
use sta_sim::view::Relation;
use sta_sim::{ContentKey, EntityId, Fixed, PlayerId, UnitView, WorldView};

use crate::ui::i18n::{tr, trf, tooltip_key};
use super::layout::{GRID_COLS, GRID_ROWS, InfoHeight};
use super::commands;

#[path = "craft_names.rs"]
pub(crate) mod craft_names;
#[path = "module_yard.rs"]
pub(super) mod module_yard;
pub use module_yard::ModulePage;
pub(super) use module_yard::{module_page_current, open_build_page};

/// Everything the HUD reads: the view, whose HUD it is, the selection and the
/// content. Filled from the sim link, the selection and the content resource
/// ([`feed_from_link`](super::feed_from_link)); frame runs and tests write it
/// directly.
#[derive(Resource, Clone)]
pub struct HudFeed {
    pub view: Arc<WorldView>,
    pub player: PlayerId,
    pub selected: Vec<EntityId>,
    pub content: Option<Arc<ContentDb>>,
    /// Queues and production eligibility from the same tick as `view`.
    pub production: Vec<ProductionView>,
    /// The names the map gave its objects (host-only, see [`super::instance_names`]).
    pub names: super::instance_names::InstanceNames,
    /// The game's string table in the installed language, for the unit names the HUD shows (empty: names
    /// show as the definition writes them).
    pub texts: Arc<sta_content::strings::StringTable>,
}

impl Default for HudFeed {
    fn default() -> Self {
        HudFeed { view: Arc::default(), player: PlayerId(0), selected: Vec::new(), content: None, production: Vec::new(), names: Default::default(), texts: Arc::default() }
    }
}

impl HudFeed {
    /// The selected units still in the world, in selection order.
    pub fn selected_units(&self) -> Vec<&UnitView> {
        self.selected.iter().filter_map(|&id| self.view.unit(id))
            .filter(|u| crate::input::select::selectable(u)).collect()
    }

    fn player_race(&self) -> &str {
        self.view.attrs.seats.iter().find(|s| s.player == self.player).and_then(|s| s.race.as_deref()).unwrap_or("")
    }

    /// Whether the player's race may trade (`canTrade`, on by default).
    pub(super) fn player_race_trades(&self) -> bool {
        self.content.as_deref().is_none_or(|db| db.can_trade(self.player_race()))
    }

    /// Whether the player's race calls biomatter by its other name (Roots; read from the executable, static).
    pub(super) fn alternative_biomatter(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.race_alternative_biomatter(self.player_race()))
    }

    pub(super) fn def(&self, u: &UnitView) -> Option<&UnitDef> {
        self.content.as_deref().and_then(|c| c.unit(u.def))
    }

    fn has_build_queue(&self, unit: &UnitView, def: &UnitDef) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        if !finished(unit) {
            return false;
        }
        // Site deployment and welding have no queue ID. A real queue can
        // also be populated by script or push-build without a build menu.
        self.production.iter().any(|row| {
            row.builder == unit.id && row.jobs.iter().any(|job| job.queue_id.is_some())
        }) || (db.build_queue_limit(def) > 0
            && (EntityKind::producer_def(def) || def.is_evolver())
            && def.build.list.iter().filter_map(|item| db.unit(item.key))
                .any(|product| !EntityKind::build_requires_site(def, product)))
    }

    pub(super) fn can_trade(&self, unit: &UnitView) -> bool {
        self.content.as_deref().is_some_and(|db| {
            let Some(def) = db.unit(unit.def) else { return false };
            let race = self.view.attrs.races.binary_search_by_key(&unit.id, |row| row.0)
                .ok().map_or(def.race.as_str(), |i| self.view.attrs.races[i].1.as_str());
            db.can_trade(race)
        })
    }

    pub(super) fn cargo_ship(&self, unit: &UnitView) -> bool {
        unit.owner == self.player && unit.hull[0] > Fixed::ZERO && finished(unit)
            && self.can_trade(unit)
            && self.def(unit).is_some_and(|def| {
                def.trade_cargo_capacity.is_some_and(|max| max > Fixed::ZERO)
                    && def.raw.bool("cargo_ship") != Some(false)
            })
    }


    /// The name a script gave the unit (`WorldView::attrs::names`), else the one its map gave
    /// it, as written; the ODF caption and craft-name pool apply when neither exists.
    pub(crate) fn given_name(&self, u: &UnitView) -> Option<&str> {
        let set = &self.view.attrs.names;
        set.binary_search_by_key(&u.id, |n| n.0)
            .ok()
            .map(|i| set[i].1.as_str())
            .filter(|n| !n.trim().is_empty())
            .or_else(|| self.names.get(u.id))
    }

    pub(crate) fn name(&self, u: &UnitView) -> String {
        if let Some(n) = self.given_name(u) {
            return n.to_owned();
        }
        self.def(u).map_or_else(|| format!("#{}", u.id.0), |d| craft_names::instance(d, self.view.craft_name(u.id), &self.texts))
    }

    /// The mouseover strip's name. The Armada II family's strip shows a craft's own name (the one a
    /// script set, else the map's, else the one drawn from `possibleCraftNames`; empty when it has
    /// none) when its class sets `isHero`, and the type caption for every other craft, named or not
    /// (read from the executable, static; the Fleet Operations hooks and the Roots engine leave the
    /// routine as it is). Armada I (paused, not measured) and STA64's own profile keep the given name,
    /// else the type caption.
    pub(crate) fn unit_label(&self, u: &UnitView) -> String {
        let Some(d) = self.def(u) else { return format!("#{}", u.id.0) };
        let caption = || craft_names::localized(d, &self.texts, &d.class.0).to_owned();
        if self.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
            if d.stats.is_hero != Some(true) {
                return caption();
            }
            return self.given_name(u).map(str::to_owned)
                .or_else(|| craft_names::pool_name(d, self.view.craft_name(u.id)))
                .unwrap_or_default();
        }
        self.given_name(u).map_or_else(caption, str::to_owned)
    }

    /// The selected units the player may order.
    pub fn own_selection(&self) -> Vec<EntityId> {
        self.selected_units().into_iter().filter(|u| u.owner == self.player).map(|u| u.id).collect()
    }
}

pub(super) fn finished(u: &UnitView) -> bool {
    u.progress.is_none_or(|p| p >= Fixed::ONE)
}

pub(super) fn frac(v: [Fixed; 2]) -> f32 {
    let max = v[1].to_f32();
    if max <= 0.0 { 0.0 } else { (v[0].to_f32() / max).clamp(0.0, 1.0) }
}

// ---- the info panel ----------------------------------------------------------

/// One object's card.
#[derive(Debug, Clone, PartialEq)]
pub struct Single {
    pub id: EntityId,
    /// The simulation's draw from `possibleCraftNames`, then `unitName` or ODF stem.
    pub name: String,
    /// Companion values from the same selected craft-name row, when present.
    pub captain: Option<String>,
    pub registry: Option<String>,
    /// Authored `unitName`, falling back to the definition's class label.
    pub class: String,
    pub own: bool,
    /// Hull as 0..1 and the numbers.
    pub hull: f32,
    pub hull_now: i32,
    pub hull_max: i32,
    /// All four shield facings together, 0..1 (`None`: no shields).
    pub shield: Option<f32>,
    /// Building or being built, 0..1.
    pub progress: Option<f32>,
    /// A completed unit with a build list, used by the alternate HUDs.
    pub builder: bool,
    /// A finished unit with in-place production, even while its queue is empty.
    pub has_build_queue: bool,
    /// Stock Armada II selects its builder card by the Shipyard type flag.
    pub a2_yard: bool,
}

/// One tile of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub id: EntityId,
    pub name: String,
    pub hull: f32,
    /// The shields' share over all facings; `None` without shields.
    pub shield: Option<f32>,
}

/// A unit's shields as one share over all facings, `None` without shields.
pub(super) fn shield_frac(u: &UnitView) -> Option<f32> {
    let (now, max) = u.shields.iter().fold((0.0, 0.0), |(n, m), s| (n + s[0].to_f32(), m + s[1].to_f32()));
    (max > 0.0).then(|| (now / max).clamp(0.0, 1.0))
}

/// The info panel's content.
#[derive(Debug, Clone, PartialEq)]
pub enum Info {
    /// Nothing selected: no panel.
    None,
    Single(Single),
    Group(Vec<Tile>),
}

impl Info {
    pub fn height(&self) -> Option<InfoHeight> {
        match self {
            Info::None => None,
            Info::Single(s) if s.builder => Some(InfoHeight::Middle),
            Info::Single(_) => Some(InfoHeight::Low),
            Info::Group(_) => Some(InfoHeight::High),
        }
    }
}

pub fn info(feed: &HudFeed) -> Info {
    let sel = feed.selected_units();
    match sel.as_slice() {
        [] => Info::None,
        [u] => {
            let def = feed.def(u);
            let (name, captain, registry) = def.map_or_else(
                || (format!("#{}", u.id.0), None, None),
                |d| {
                    let identity = craft_names::identity_in(d, feed.view.craft_name(u.id), &feed.texts);
                    (identity.name, identity.captain, identity.registry)
                },
            );
            let captain = feed.names.captain_override(u.id)
                .map(|value| (!value.is_empty()).then(|| value.to_owned()))
                .unwrap_or(captain);
            let registry = feed.names.registry_override(u.id)
                .map(|value| (!value.is_empty()).then(|| value.to_owned()))
                .unwrap_or(registry);
            Info::Single(Single {
                id: u.id,
                name: feed.given_name(u).map_or(name, str::to_owned),
                captain,
                registry,
                class: def.map_or_else(String::new, |d| craft_names::localized(d, &feed.texts, &d.class.0).to_owned()),
                own: u.owner == feed.player,
                hull: frac(u.hull),
                hull_now: u.hull[0].to_f32().round() as i32,
                hull_max: u.hull[1].to_f32().round() as i32,
                shield: shield_frac(u),
                progress: u.progress.map(|p| p.to_f32().clamp(0.0, 1.0)),
                builder: def.is_some_and(|d| !d.build.list.is_empty() || !d.research_build.is_empty()) && finished(u),
                has_build_queue: def.is_some_and(|d| feed.has_build_queue(u, d)),
                // Shipyard sets 0x200, and Starbase inherits it. ResearchStation
                // inherits Producer directly and uses the ordinary card.
                a2_yard: def.is_some_and(|d| matches!(d.class.0.as_str(), "shipyard" | "starbase")),
            })
        }
        many => Info::Group(many.iter().map(|u| Tile { id: u.id, name: feed.name(u), hull: frac(u.hull), shield: shield_frac(u) }).collect()),
    }
}

// ---- the grid ----------------------------------------------------------------

/// Which page of the grid is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Top,
    Build,
    Modules(ModulePage),
    Communications(Option<PlayerId>),
    VesselLog,
    Formations,
    /// Authored stock command menu; its stable ID comes from loaded ODF metadata.
    Native(u32),
    /// Armada I's Orders page: the alerts and orders submenu behind the Orders button.
    Orders,
}

/// What pressing a cell does.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    OpenBuild,
    ConfigureModules(ModulePage),
    Communications(Option<PlayerId>),
    ChatTarget(crate::game::net_match::ChatTarget),
    SetAlliedVictory(bool),
    GiftUnits(PlayerId),
    SetDiplomacy(PlayerId, Relation),
    VesselLog,
    LogVessel(EntityId),
    GiftResource { to: PlayerId, slot: u8, amount: i32 },
    OpenFormations,
    OpenNativeMenu(u32),
    /// Armada I's Orders button: open the Orders page.
    OpenOrders,
    /// One of Armada I's Orders-page orders the sim takes.
    Order(UnitOrder),
    Back,
    /// Arm a map target; completed by the HUD's target click system.
    Target(TargetMode),
    /// An immediate special button (including untargeted replace weapons), by its key: the sim slot in Native and
    /// Armada I, the palette list place in the Armada II family (`commands::palette_specials`).
    Special(u8),
    /// An immediate special from an Armada I SpeedRail position.
    RailSpecial(u8),
    /// Armada I's Orders-page Self Destruct: toggles the countdown of every own selected unit
    /// that mounts a self-destruct, each at its own slot ([`commands::self_destruct_units`]).
    SelfDestruct,
    /// UI-02's stop on the own selection.
    Stop,
    /// Station crew recovery from the player's pool.
    Recrew,
    /// An alert level for the selected units that take one.
    Alert(sta_sim::command::AlertState),
    /// UI-02's formation on the own selection.
    Formation(u8),
    /// A loaded stock command ODF whose formation parameter has no verified sim mapping.
    NativeFormation(String),
    /// An immediate command identified by its authored stock ODF.
    NativeOrder(String),
    /// The Cancel button of one builder: in the Armada II family its current build (`super::cancel`), elsewhere its
    /// whole queue (`Stop`, SIM-08's cancel).
    Cancel(EntityId),
    /// The cancel command's key: the current build of every own selected producer (`super::cancel`).
    CancelBuild,
    /// `Order::Build`; `site`: the builder is a craft and needs a place, so
    /// the press arms a placement instead.
    Build {
        builder: EntityId,
        what: ContentKey,
        odf: String,
        site: bool,
    },
}

/// The Armada I Orders-page orders that need no target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitOrder {
    SearchAndDestroy,
    Scout,
    Repair,
    PriorityRepair,
    StandDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMode {
    Move,
    Attack,
    Mine,
    Rally,
    /// The stock COLONIZE command: pick a planet for the colony ships.
    Colonize,
    /// The stock TRANSPORT command: pick a ship or station to beam crew to or board.
    Transport,
    /// Armada I special transport moves the named flag carried by a unit.
    HeroTransport,
    /// Roots TRANSPORT_ATTACK: the stock capture command uses eligible ready transporters.
    TransportAttack,
    /// The stock REPAIR command: pick a repair yard, or anywhere for the best one (SIM-40).
    Repair,
    /// A repair ship's beam, aimed at a friendly ship.
    RepairOther,
    /// The stock DECOMMISSION command: pick a yard, or anywhere for the best one or in place (SIM-45).
    Decommission,
    /// Select a trading station as a cargo ship's trade source.
    TradeSource,
    /// Select a trading station as a cargo ship's trade destination.
    TradeDestination,
    /// An aimed special button (or a replace weapon whose authored `needTarget` requires a map pick), by its key as
    /// in [`Act::Special`].
    Special(u8),
    /// An aimed special weapon's own target pick, which its input-map hotkey starts when the palette has no button of
    /// its mode (Armada II family; `special_hotkeys`): the selected craft that carry the weapon give it.
    WeaponPick(sta_content::ContentKey),
    /// An aimed special from an Armada I SpeedRail position.
    RailSpecial(u8),
    /// The PATROL command: pick a point; each craft loops between where it was and that point.
    Patrol,
    /// The GUARD command: pick the unit to guard.
    Guard,
}

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Ready,
    /// The stock does not cover it; the press still goes to the sim.
    Poor,
    /// Not buildable yet: shown, disabled.
    Locked,
}

/// Live state of the shared point-defence slot. A mixed selection keeps its
/// per-unit toggle behaviour: the button reports the mixture rather than
/// claiming every unit is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PointDefenceState {
    Off,
    On,
    Mixed,
}

/// Whether this selection can send the point-defence toggle, and what it shows.
/// The sim initializes an absent energy row to the unit's authored pool before
/// handling a special order, so use that same initial value here.
fn point_defence_state(feed: &HudFeed, members: &[(EntityId, u8)]) -> Option<(PointDefenceState, bool)> {
    let db = feed.content.as_deref()?;
    let mut on = 0;
    let mut total = 0;
    let mut ready = false;
    for &(id, slot) in members {
        let unit = feed.view.unit(id)?;
        let def = db.unit(unit.def)?;
        let (kind, weapon) = sta_sim::specials::specials_of(db, def).nth(slot as usize)?;
        if kind != sta_sim::specials::SpecialKind::PointDefence { return None; }
        let active = feed.view.point_defence_on(unit.id, slot);
        on += usize::from(active);
        total += 1;
        let energy = unit.energy.map(|pool| pool[0])
            .or_else(|| sta_sim::specials::energy_def(def).map(|pool| pool.max));
        ready |= active || if weapon.a1_special.is_some() {
            sta_sim::specials::a1_special_ready(&feed.view, db, unit.id, slot)
        } else {
            sta_sim::specials::point_defence_has_energy(db, weapon, energy)
        };
    }
    if total == 0 { return None; }
    let state = if on == 0 { PointDefenceState::Off }
        else if on == total { PointDefenceState::On }
        else { PointDefenceState::Mixed };
    Some((state, ready))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    /// 0..15, row by row (the keys Q W E R T / A S D F G / Z X C V B).
    pub cell: usize,
    pub label: String,
    pub act: Act,
    pub look: Look,
    pub tip: String,
    pub verbose: Option<String>,
    pub requirements: Vec<Unmet>,
    /// Sprite IDs in priority order; an empty list leaves the text label visible.
    pub sprite_names: Vec<String>,
    /// Keep the text alongside a resolved icon when explicitly requested.
    pub keep_label: bool,
}

/// The cell of "cancel" (key T) and "back" (key G) on every page.
pub const CANCEL_CELL: usize = 4;
pub const BACK_CELL: usize = 9;

/// What the game calls its four stock slots (0 dilithium, 1 latinum, 2 metal,
/// 3 biomatter by id): the content's own words (Fleet Operations: Tritanium
/// for the latinum slot, Supply for the biomatter one), stock's without content.
pub fn resource_model(feed: &HudFeed) -> ResourceModel {
    feed.content.as_deref().map(|db| db.resources().clone()).unwrap_or_default()
}

/// A shipyard's or builder's tech state, from the view: finished holdings,
/// its race, and allied races. Later research tiers satisfy earlier tier
/// prerequisites; capacity counts still use exact unit definitions.
pub(super) struct HudTechState<'a> {
    db: &'a ContentDb,
    view: &'a WorldView,
    player: PlayerId,
    exact: Owned,
    completed: Vec<ContentKey>,
}

impl TechState for HudTechState<'_> {
    fn count(&self, odf: &str) -> u32 {
        let Some(required) = self.db.key(odf) else { return 0 };
        self.completed.iter().filter(|&&held| self.db.research_satisfies(held, required)).count() as u32
    }

    fn capacity_count(&self, odf: &str) -> u32 { self.exact.count(odf) }
    fn construction_count(&self, odf: &str) -> u32 {
        self.db.key(odf).map_or(0, |key| self.view.construction_count(self.player, key))
    }
    fn module_count(&self, odf: &str) -> u32 {
        let Some(key) = self.db.key(odf) else { return 0 };
        self.view.units.iter().filter(|unit| unit.def == key && unit.owner == self.player && finished(unit)
            && unit.hull[0] > Fixed::ZERO && !unit.flags.contains(sta_sim::view::UnitFlags::DYING)).count() as u32
    }
    fn module_race(&self) -> &str {
        self.view.attrs.seats.iter().find(|seat| seat.player == self.player).and_then(|seat| seat.race.as_deref())
            .unwrap_or_else(|| self.race())
    }
    fn has_module_peer(&self, requirement: &sta_content::techtree::TeamRequirement) -> bool {
        sta_sim::tech::module_peer_in_view(self.db, self.view, self.player, requirement)
    }
    fn race(&self) -> &str { self.exact.race() }
    fn has_ally(&self, race: &str) -> bool { self.exact.has_ally(race) }
    fn has_other_team(&self, requirement: &sta_content::techtree::TeamRequirement) -> bool {
        sta_sim::tech::other_team_in_view(self.db, self.view, self.player, requirement)
    }
}

pub(super) fn tech_state<'a>(feed: &'a HudFeed, db: &'a ContentDb, race: &str, player: PlayerId) -> HudTechState<'a> {
    tech_state_in_view(&feed.view, db, race, player)
}

/// [`tech_state`] from a world view alone.
pub(super) fn tech_state_in_view<'a>(view: &'a WorldView, db: &'a ContentDb, race: &str, player: PlayerId) -> HudTechState<'a> {
    let mut state = Owned::new(&race.to_ascii_lowercase());
    let mut completed = Vec::new();
    let me = view.player(player);
    for u in view.units.iter().filter(|u| finished(u)) {
        let Some(def) = db.unit(u.def) else { continue };
        if u.owner == player {
            state = state.with(&def.odf.to_ascii_lowercase(), 1);
            completed.push(u.def);
        } else if me.is_some_and(|m| view.player(u.owner).is_some_and(|o| o.team == m.team)) {
            state = state.with_ally(&def.race.to_ascii_lowercase());
        }
    }
    HudTechState { db, view, player, exact: state, completed }
}

/// One slot of a builder's list.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildItem {
    pub odf: String,
    pub key: ContentKey,
    pub look: Look,
    pub cost: Vec<f32>,
    /// Why it is locked.
    pub why: Option<String>,
    requirements: Vec<Unmet>,
    /// The build cell it sits in, counted over the cells the page offers (the cancel and back
    /// cells are not counted). Items follow each other, except that in a text tech tree an item
    /// that cannot be built (withheld or not listed) leaves its own cell empty and the others
    /// keep their positions (read from the executable, static, Armada I and II; the cell position
    /// is the item's place in the builder's list, not compared with the original: interim).
    /// Without a tree, with an XML tree, and for an item a requirement hides, items are packed
    /// (as before; not compared with the original).
    pub slot: usize,
}

/// A builder's build list: through CON-06's tech tree when the content has
/// one (what the sim will accept, SIM-09), else the def's list as it stands.
/// Buttons the tree hides are left out.
pub fn build_items(feed: &HudFeed, builder: &UnitView) -> Vec<BuildItem> {
    build_layout(feed, builder).0
}

/// The build cells with no item below the last listed cell. Text trees and
/// research upgrade slots may leave cells empty without moving later buttons.
pub(super) fn build_holes(feed: &HudFeed, builder: &UnitView) -> Vec<usize> {
    let (items, cells) = build_layout(feed, builder);
    (0..cells).filter(|c| !items.iter().any(|i| i.slot == *c)).collect()
}

/// The items and the number of cells the list reaches, including empty cells.
fn build_layout(feed: &HudFeed, builder: &UnitView) -> (Vec<BuildItem>, usize) {
    let Some(db) = feed.content.as_deref() else { return (Vec::new(), 0) };
    let Some(def) = db.unit(builder.def) else { return (Vec::new(), 0) };
    let research = feed.production.iter().find(|row| row.builder == builder.id).and_then(|row| row.research.as_ref());
    let item = |odf: &str, key: ContentKey, avail: Option<&Availability>, slot: usize| -> Option<BuildItem> {
        let u = db.unit(key)?;
        // What the player pays, as the sim charges it.
        let cost: Vec<f32> = feed.view.build_cost(feed.player, &u.build.cost).iter().map(|c| c.to_f32()).collect();
        let poor = sta_sim::production::afford::resource_short(&feed.view, feed.player, u).is_some();
        let (mut look, mut why) = match avail {
            None | Some(Availability::Available) => (if poor { Look::Poor } else { Look::Ready }, None),
            Some(Availability::Locked { hidden: true, .. }) => return None,
            Some(Availability::Locked { unmet, .. }) => (Look::Locked, Some(unmet.iter()
                .map(|u| super::stock::tooltip_text::requirement(u, &str::to_owned)).collect::<Vec<_>>().join(", "))),
            Some(Availability::Withheld) => (Look::Locked, Some("cannot be built".into())),
            Some(Availability::NotListed) => (Look::Locked, Some("not in the tech tree".into())),
        };
        let requirements = match avail {
            Some(Availability::Locked { unmet, .. }) => unmet.iter().cloned().map(|u| name_requirement(db, &feed.texts, u)).collect(),
            _ => Vec::new(),
        };
        if let Some(block) = research.and_then(|r| r.unavailable.iter().find(|(what, _)| *what == key).map(|(_, block)| block)) {
            let reason = match block {
                ResearchBlock::AlreadyResearched => "already researched",
                ResearchBlock::Queued => "research already queued",
                ResearchBlock::NoSlot => "no research slot available",
                ResearchBlock::Prerequisite => "research prerequisite unavailable",
            };
            look = Look::Locked;
            why = Some(why.map_or_else(|| reason.to_owned(), |existing| format!("{existing}, {reason}")));
        }
        if !sta_sim::tech::build_races_in_view(&feed.view, builder.owner, u) {
            look = Look::Locked;
            why.get_or_insert_with(|| "Owner or allied race requirement unmet".into());
        }
        Some(BuildItem { odf: odf.to_owned(), key, look, cost, why, requirements, slot })
    };
    let hidden = availability_filter(feed, db, def);
    if let Some(slots) = research.and_then(|r| r.build_slots.as_ref()) {
        let tree = db.tech_tree();
        let state = tree.map(|_| tech_state(feed, db, &def.race, feed.player));
        let mut out = Vec::new();
        let mut cells = 0;
        for &(slot, key) in slots {
            cells = cells.max(slot.saturating_add(1));
            if hidden.as_ref().is_some_and(|hidden| hidden.slot(slot)) {
                continue;
            }
            let Some(product) = db.unit(key) else { continue };
            let availability = tree.zip(state.as_ref()).map(|(tree, state)| {
                tree.availability_for_builder(db, &product.odf, &def.odf, state, false)
            });
            if tree.is_some_and(|tree| tree.is_text())
                && matches!(availability.as_ref(), Some(Availability::Withheld | Availability::NotListed))
            {
                continue;
            }
            if let Some(button) = item(&product.odf, key, availability.as_ref(), slot) {
                out.push(button);
            }
        }
        out.sort_by_key(|item| item.slot);
        return (out, cells);
    }
    match db.tech_tree() {
        Some(tree) => {
            let state = tech_state(feed, db, &def.race, feed.player);
            let mut out: Vec<BuildItem> = Vec::new();
            let mut cells = 0;
            for (entry, o) in tree.build_options(db, &def.odf, &state, false).iter().enumerate() {
                // Hidden by its availability flags: its cell stays, empty.
                if hidden.as_ref().is_some_and(|hidden| hidden.entry(entry)) {
                    cells += 1;
                    continue;
                }
                if matches!(o.availability, Availability::Locked { hidden: true, .. }) {
                    continue;
                }
                // A text tree: what cannot be built keeps its cell, empty; the others keep theirs.
                if tree.is_text() && matches!(o.availability, Availability::Withheld | Availability::NotListed) {
                    cells += 1;
                    continue;
                }
                if let Some(b) = item(&o.def.odf, o.def.key, Some(&o.availability), cells) {
                    out.push(b);
                    cells += 1;
                }
            }
            (out, cells)
        }
        None => {
            let mut out = Vec::new();
            let mut cells = 0;
            for (entry, d) in def.build.list.iter().enumerate() {
                if hidden.as_ref().is_some_and(|hidden| hidden.entry(entry)) {
                    cells += 1;
                } else if let Some(b) = item(&d.odf, d.key, None, cells) {
                    out.push(b);
                    cells += 1;
                }
            }
            (out, cells)
        }
    }
}

/// The build slots a producer's `buildItem#Availability` flags hide from its owner (Fo3 and Native
/// read the keys; [`sta_content::build_availability`]). `None` when the producer sets no such key.
struct HiddenSlots {
    /// Per slot index.
    hidden: Vec<bool>,
    /// The slot of each `BuildDef::list` entry.
    list_slots: Vec<Option<usize>>,
}

impl HiddenSlots {
    fn slot(&self, slot: usize) -> bool {
        self.hidden.get(slot).copied().unwrap_or(false)
    }
    fn entry(&self, entry: usize) -> bool {
        self.list_slots.get(entry).copied().flatten().is_some_and(|slot| self.slot(slot))
    }
}

fn availability_filter(feed: &HudFeed, db: &ContentDb, def: &UnitDef) -> Option<HiddenSlots> {
    use sta_content::build_availability::{list_slots, slot_visible, SeatTests};
    let slots = &def.build.availability;
    if slots.is_empty() {
        return None;
    }
    // The tests ask about the owning seat, not the producer's class: a captured station tests its
    // new owner's race (read from the executable, static).
    let seat_race = feed.view.attrs.seats.iter().find(|seat| seat.player == feed.player)
        .and_then(|seat| seat.race.as_deref()).unwrap_or(&def.race);
    let state = tech_state(feed, db, seat_race, feed.player);
    let living = sta_sim::tech::build_requires_living_ally(&feed.view);
    let allied_race = |race: &str| sta_sim::tech::required_ally_in_view(&feed.view, feed.player, race, living);
    let tests = SeatTests { db, builder: &def.odf, state: &state, seat_race, ai: false, allied_race: &allied_race };
    Some(HiddenSlots {
        hidden: (0..slots.len()).map(|slot| !slot_visible(slots, slot, &tests)).collect(),
        list_slots: list_slots(slots, &def.build.list),
    })
}

/// The menu a producer's items are in. The stock palettes have three, STA64 shows each as its build page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ItemMenu {
    Build,
    Research,
    Evolve,
}

/// The item menu of a class, by its flags and not its class label: Evolve before Research before Build (measured, frame,
/// stock Armada II data; read from the executable, static).
pub(super) fn menu_of(def: &UnitDef) -> ItemMenu {
    let key = |k: &str| def.raw.bool(k) == Some(true);
    if def.is_evolver() || key("evolve") {
        ItemMenu::Evolve
    } else if key("research") {
        ItemMenu::Research
    } else {
        ItemMenu::Build
    }
}

/// The build buttons of a builder with the build cell (`BuildItem::slot`) each sits in; the
/// button's own `cell` is not set. The stock HUDs place them by that cell.
pub(super) fn build_item_buttons(feed: &HudFeed, b: &UnitView) -> Vec<(usize, Button)> {
    let items = build_items(feed, b);
    let names = resource_model(feed);
    let builder = feed.def(b);
    items
        .iter()
        .filter(|it| !(feed.view.allied_repair_yards.binary_search(&b.id).is_ok()
            && builder.and_then(|def| def.repair.allied_upgrade.as_deref()) == Some(it.odf.as_str())))
        .map(|it| {
            let definition = feed.content.as_deref().and_then(|db| db.unit(it.key));
            let site = needs_site(feed, b, &it.odf);
            let (crew, officers) = definition.map_or((0.0, 0.0), |d| (d.crew.to_f32(), d.build.officers.to_f32()));
            let cost = build_cost_text(&it.cost, &names, crew, officers);
            let verbose = match &it.why {
                Some(w) => format!("{}. Cost: {cost}", w),
                None => format!("Cost: {cost}"),
            };
            let btn = Button {
                cell: 0,
                label: short(&it.odf),
                act: Act::Build { builder: b.id, what: it.key, odf: it.odf.clone(), site },
                look: it.look,
                tip: definition.and_then(|d| d.raw.str("tooltip")).map(str::to_owned).unwrap_or_else(|| format!("Build {}", it.odf)),
                // A unit or weapon class reads `verboseTooltip` only; `verbose` is a command definition's key
                // (read from the executable, static).
                verbose: Some(definition.and_then(|d| d.raw.str("verboseTooltip")).map_or(verbose, str::to_owned)),
                requirements: it.requirements.clone(),
                sprite_names: definition.map_or_else(Vec::new, |def| build_sprite_names(&def.model, &it.odf)),
                keep_label: false,
            };
            (it.slot, btn)
        })
        .collect()
}

/// The key a build item's `hotkeyLabel` names (`HOTKEY_F1`, `HOTKEY_U`): a function key, a letter or a digit. STA64's
/// own stand-in where no input map gives the build keys (`build_hotkeys`): the originals only show the label.
/// A label naming any other key gives none (read from data: the class's `hotkeyLabel` key).
pub(super) fn hotkey_of_label(label: &str) -> Option<bevy::input::keyboard::KeyCode> {
    use bevy::input::keyboard::KeyCode::*;
    let name = label.trim().strip_prefix("HOTKEY_")?;
    const FUNCTION: [bevy::input::keyboard::KeyCode; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    const LETTERS: [bevy::input::keyboard::KeyCode; 26] = [KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
        KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ];
    const DIGITS: [bevy::input::keyboard::KeyCode; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<usize>().ok()) {
        return n.checked_sub(1).and_then(|i| FUNCTION.get(i)).copied();
    }
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    match c {
        'A'..='Z' => Some(LETTERS[c as usize - 'A' as usize]),
        '0'..='9' => Some(DIGITS[c as usize - '0' as usize]),
        _ => None,
    }
}

/// A class's `hotkeyLabel` key. Armada I has no such key (read from the executable, static), so
/// under its profile no class has a hotkey label.
fn hotkey_label<'a>(db: &ContentDb, def: &'a UnitDef) -> Option<&'a str> {
    (db.profile() != sta_content::Profile::Sta1Classic).then(|| def.raw.str("hotkeyLabel")).flatten()
}

/// Whether `unit` is a producer: a finished unit with something on its build list.
pub(super) fn produces(feed: &HudFeed, unit: &UnitView) -> bool {
    finished(unit) && feed.def(unit).is_some_and(|def| !def.build.list.is_empty() || !def.research_build.is_empty())
}

/// Whether the item `odf` is on `producer`'s build list, a research station's upgrades included, buildable now or not.
pub(super) fn lists_item(feed: &HudFeed, producer: &UnitView, odf: &str) -> bool {
    let research = feed.production.iter().find(|row| row.builder == producer.id)
        .and_then(|row| row.research.as_ref()).and_then(|research| research.build_slots.as_ref());
    feed.def(producer).is_some_and(|def| def.build.list.iter().any(|item| item.odf.eq_ignore_ascii_case(odf)))
        || research.zip(feed.content.as_deref()).is_some_and(|(slots, db)| slots.iter()
            .any(|&(_, key)| db.unit(key).is_some_and(|item| item.odf.eq_ignore_ascii_case(odf))))
}

/// Whether `producer` builds the item `odf` on a site the player picks.
pub(super) fn needs_site(feed: &HudFeed, producer: &UnitView, odf: &str) -> bool {
    let item = feed.content.as_deref().and_then(|db| db.unit(db.key(odf)?));
    feed.def(producer).zip(item).is_some_and(|(builder, item)| EntityKind::build_requires_site(builder, item))
}

/// What a click on `producer`'s button for the item `odf` gives, whatever page is open; `None` when the item has no
/// button or a greyed one, or the producer is busy welding.
pub(super) fn ready_item(feed: &HudFeed, producer: &UnitView, odf: &str) -> Option<Act> {
    if producer.flags.contains(sta_sim::view::UnitFlags::BUILDING) {
        return None;
    }
    build_item_buttons(feed, producer).into_iter().map(|(_, button)| button)
        .find(|button| button.look != Look::Locked && matches!(&button.act, Act::Build { odf: item, .. } if item.eq_ignore_ascii_case(odf)))
        .map(|button| button.act)
}

/// How the stock look composes the tooltip of a special-weapon button: with the weapon's `hotkeyLabel` when it sets
/// one (read from the executable, static). Only in the games with build keys
/// ([`BuildKeyRules`](super::build_hotkeys::rules::BuildKeyRules)): the same input map names both.
pub(super) fn special_tip(feed: &HudFeed, act: &Act) -> Option<super::stock::tooltip_text::StockTip> {
    let (Act::Special(key) | Act::Target(TargetMode::Special(key))) = act else { return None };
    super::build_hotkeys::rules::BuildKeyRules::of(feed.content.as_deref()?.profile())?;
    let weapon = selected_special_weapon(feed, *key)?;
    let label = weapon.raw.str("hotkeyLabel").map(str::trim).filter(|label| !label.is_empty());
    let hotkey = label.map(str::to_owned);
    Some(super::stock::tooltip_text::StockTip::Special { hotkey, requirements: weapon_requirements(feed, weapon) })
}

/// What the player's technology still lacks for `weapon`, by the technology tree.
fn weapon_requirements(feed: &HudFeed, weapon: &sta_content::WeaponDef) -> Vec<Unmet> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let race = feed.selected_units().first().and_then(|unit| feed.def(unit)).map_or("", |def| def.race.as_str());
    match db.tech_tree().map(|tree| tree.availability(&weapon.odf, &tech_state(feed, db, race, feed.player))) {
        Some(Availability::Locked { unmet, .. }) => unmet.into_iter().map(|unmet| name_requirement(db, &feed.texts, unmet)).collect(),
        _ => Vec::new(),
    }
}

/// Index of the first build item that is not locked whose hotkey label names a key `pressed` reports.
pub(super) fn build_item_for_key<'a>(
    items: impl IntoIterator<Item = (Look, Option<&'a str>)>,
    pressed: impl Fn(bevy::input::keyboard::KeyCode) -> bool,
) -> Option<usize> {
    items.into_iter().position(|(look, label)| look != Look::Locked && label.and_then(hotkey_of_label).is_some_and(&pressed))
}

/// The build item of `builder` that the hotkey press selects: the same [`Act::Build`] a click on its button gives.
pub(super) fn build_item_hotkey(feed: &HudFeed, builder: &UnitView, pressed: impl Fn(bevy::input::keyboard::KeyCode) -> bool) -> Option<Act> {
    let buttons = build_item_buttons(feed, builder);
    let db = feed.content.as_deref()?;
    let labels = buttons.iter().map(|(_, b)| {
        let label = match &b.act {
            Act::Build { what, .. } => db.unit(*what).and_then(|d| hotkey_label(db, d)),
            _ => None,
        };
        (b.look, label)
    });
    build_item_for_key(labels, pressed).map(|i| buttons[i].1.act.clone())
}

/// What the Armada II stock tooltip of a build item is made of: the class's `tooltip`, `verboseTooltip`
/// (never `verbose`, a command definition's key) and `hotkeyLabel` keys and its costs in the fixed order dilithium, metal, latinum, biomatter, crew,
/// officers (keys `GUI_CP_*_RES`; read from the executable, static; the composition measured at one window
/// size). The officer word is the text of the player's race's `officerRes` key.
///
/// Roots (read from the executable, static): the five costs before the officers are listed when they are
/// not zero, so negative costs show; the officer cost stays listed only above zero. Its build-tooltip mode
/// ([`sta_content::BuildTimeTooltip`], the `cfgBUILDTIME_TOOLTIP` entry) adds a build-time entry with the
/// item's build time for the user's team, scaled by the game-setup modifier where the item's class takes it
/// and truncated to whole seconds (listed in the short form when the time as read is not zero, in the
/// verbose form when it is not below [`ROOTS_VERBOSE_BUILD_TIME_MIN`]), or shows the officer cost times the
/// game-setup modifier, truncated (no class test, exempt name or computer factor). STA64's own: the
/// build-time entry follows the officer entry in the cost line's form (not measured).
pub(super) fn build_tip_parts(feed: &HudFeed, what: ContentKey, requirements: &[Unmet]) -> Option<crate::ui::hud::stock::tooltip_text::BuildTipParts> {
    use crate::ui::hud::stock::tooltip_text::{BuildTipParts, CostPart, Shown};
    use sta_content::BuildTimeTooltip;
    let db = feed.content.as_deref()?;
    let def = db.unit(what)?;
    let names = resource_model(feed);
    let key = |k: &str| def.raw.str(k).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned);
    // The officer word is the user team's race's `officerRes`, not the builder's (read from the executable, static).
    let player_race = feed.view.attrs.seats.iter().find(|s| s.player == feed.player).and_then(|s| s.race.as_deref()).unwrap_or("");
    let officers = crate::ui::hud::officer_text::res_key(Some(db), player_race);
    // Roots: the user team's race may call biomatter by its other name (read from the executable, static).
    let biomatter = if feed.alternative_biomatter() { "GUI_CP_BIOMA_ALT_RES" } else { "GUI_CP_BIOMATTER_RES" };
    let roots = db.profile() == sta_content::Profile::Fo4;
    let cost_shown = if roots { Shown::NonZero } else { Shown::AboveZero };
    // The resource costs are the user team's, from the same getters a build is charged by; crew and
    // officers are the class's own (read from the executable, static).
    let paid = feed.view.build_cost(feed.player, &def.build.cost);
    let slot = |slot: usize, key: &'static str| CostPart {
        key: key.into(),
        fallback: names.name(slot).to_lowercase(),
        amount: paid.get(slot).map_or(0.0, |c| c.to_f32()),
        shown: cost_shown,
    };
    let build_seconds = if db.rules().a2fo_build_tooltips() {
        let hz = u64::from(sta_core::TICK_HZ);
        u32::try_from(def.build.ticks.saturating_add(hz / 2) / hz).ok()
    } else {
        None
    };
    let mode = db.rules().build_time_tooltip(db.profile());
    // The engine's modifier is 1 where the match leaves it at the default.
    let setup = feed.view.attrs.build_time_factor.unwrap_or(1.0);
    let raw_officers = def.build.officers.to_f32();
    let officer_part = CostPart {
        key: officers.into(),
        fallback: "officers".into() /* STA64's own fallback word */,
        amount: if mode == BuildTimeTooltip::ScaledOfficers { (f64::from(raw_officers) * f64::from(setup)).trunc() as f32 } else { raw_officers },
        shown: Shown::Forms { short: raw_officers > 0.0, verbose: raw_officers > 0.0 },
    };
    let mut cost = vec![
        slot(0, "GUI_CP_DILITHIUM_RES"),
        slot(2, "GUI_CP_METAL_RES"),
        slot(1, "GUI_CP_LATINUM_RES"),
        slot(3, biomatter),
        CostPart { key: "GUI_CP_CREW_RES".into(), fallback: "crew".into(), amount: def.crew.to_f32(), shown: cost_shown },
        officer_part,
    ];
    if mode == BuildTimeTooltip::BuildTime {
        let raw = def.build.seconds().unwrap_or(def.build.ticks as f32 / sta_core::TICK_HZ as f32);
        let raw_is_zero = def.build.seconds_bits.map_or(def.build.ticks == 0, |bits| bits == 0);
        // The user's team is never a computer team, so only the game-setup modifier applies.
        let scaled = if def.build.setup_scale.build { raw * setup } else { raw };
        cost.push(CostPart {
            key: ROOTS_BUILD_TIME_KEY.into(),
            fallback: "build time".into() /* STA64's own fallback word */,
            amount: scaled.trunc(),
            shown: Shown::Forms { short: !raw_is_zero, verbose: raw >= ROOTS_VERBOSE_BUILD_TIME_MIN },
        });
    }
    Some(BuildTipParts {
        tooltip: key("tooltip").unwrap_or_else(|| format!("Build {}", def.odf)),
        verbose: key("verboseTooltip"),
        hotkey: hotkey_label(db, def).map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned),
        requirements: requirements.to_vec(),
        build_seconds,
        cost,
    })
}

/// The string-table key of the Roots build-time entry's name (read from the executable, static).
const ROOTS_BUILD_TIME_KEY: &str = "GUI_CP_BUILDTIME_RES";
/// The Roots verbose build tooltip lists the build-time entry only for a build time, as read, not below
/// this many seconds (read from the executable, static).
const ROOTS_VERBOSE_BUILD_TIME_MIN: f32 = 0.2;

fn name_requirement(db: &ContentDb, texts: &sta_content::strings::StringTable, mut requirement: Unmet) -> Unmet {
    if let Unmet::Missing(odf) | Unmet::Unobtainable(odf) | Unmet::Forbidden(odf) = &mut requirement
        && let Some(caption) = db.key(odf).and_then(|key| db.unit(key))
            .and_then(|def| craft_names::unit_name(def).map(|name| texts.get_or_key(name)).or_else(|| def.raw.str("tooltip")))
            .map(str::trim).filter(|caption| !caption.is_empty())
    {
        *odf = caption.to_owned();
    }
    requirement
}

fn cost_text(cost: &[f32], names: &ResourceModel) -> String {
    let parts: Vec<String> = cost.iter().enumerate().filter(|(_, c)| **c > 0.0).map(|(i, c)| format!("{} {}", *c as i64, names.name(i))).collect();
    if parts.is_empty() { "free".into() } else { parts.join(", ") }
}

fn build_cost_text(cost: &[f32], names: &ResourceModel, crew: f32, officers: f32) -> String {
    let resources = cost_text(cost, names);
    let mut parts = Vec::new();
    if resources != "free" {
        parts.push(resources);
    }
    if crew > 0.0 {
        parts.push(format!("{} crew", crew as i64));
    }
    if officers > 0.0 {
        parts.push(format!("{} officers", officers as i64));
    }
    if parts.is_empty() { "free".into() } else { parts.join(", ") }
}

/// A label that fits a cell (it wraps over two lines): the name in capitals, cut short.
pub fn short(name: &str) -> String {
    name.chars().take(12).collect::<String>().to_uppercase()
}

pub(super) fn button(cell: usize, label: &str, act: Act, tip: &str) -> Button {
    let (sprite_names, keep_label) = match &act {
        Act::OpenBuild => (vec!["b_build".into()], false),
        Act::OpenFormations => (vec!["b_form".into()], false),
        Act::Target(TargetMode::Move) => (vec!["b_move".into()], false),
        Act::Target(TargetMode::Attack) => (vec!["b_attack".into()], false),
        Act::Target(TargetMode::Rally) => (vec!["b_rally".into()], false),
        Act::Stop => (vec!["b_stop".into()], false),
        Act::Recrew => (vec!["b_recrew".into()], false),
        Act::Back => (vec!["b_back".into()], false),
        Act::Target(TargetMode::Mine) => (vec!["b_harvest".into()], false),
        Act::Target(TargetMode::Colonize) => (vec!["b_colonize".into()], false),
        Act::Target(TargetMode::Transport | TargetMode::HeroTransport) => (vec!["b_transport".into()], false),
        Act::Target(TargetMode::TransportAttack) => (vec!["b_capture".into()], false),
        Act::Target(TargetMode::Repair) | Act::Order(UnitOrder::Repair) => (vec!["b_repair".into()], false),
        Act::Target(TargetMode::RepairOther) => (vec!["b_repOther".into()], false),
        Act::Target(TargetMode::TradeSource) => (vec!["b_strade".into()], false),
        Act::Target(TargetMode::TradeDestination) => (vec!["b_etrade".into()], false),
        Act::Target(TargetMode::Decommission) => (vec!["b_decom".into()], false),
        Act::Target(TargetMode::Patrol) => (vec!["b_patrol".into()], false),
        Act::Target(TargetMode::Guard) => (vec!["b_guard".into()], false),
        Act::Target(TargetMode::Special(_) | TargetMode::WeaponPick(_) | TargetMode::RailSpecial(_)) => (Vec::new(), false),
        Act::Cancel(_) | Act::CancelBuild => (vec!["b_cancel".into()], false),
        Act::Formation(_) => (Vec::new(), false),
        // No verified native ID for these actions; use the existing label.
        Act::Special(_) | Act::RailSpecial(_) | Act::SelfDestruct | Act::Build { .. } | Act::OpenNativeMenu(_) | Act::NativeFormation(_) | Act::OpenOrders | Act::Order(_) | Act::Alert(_) | Act::NativeOrder(_) | Act::ConfigureModules(_) | Act::Communications(_) | Act::ChatTarget(_) | Act::SetAlliedVictory(_) | Act::GiftUnits(_) | Act::SetDiplomacy(..) | Act::VesselLog | Act::LogVessel(_) | Act::GiftResource { .. } => (Vec::new(), false),
    };
    Button { cell, label: label.to_uppercase(), act, look: Look::Ready, tip: tip.to_owned(), verbose: None, requirements: Vec::new(), sprite_names, keep_label }
}

/// A build icon follows the resolved model basename before the ODF stem.
pub(super) fn build_sprite_names(model: &str, odf: &str) -> Vec<String> {
    let mut names = Vec::new();
    for source in [model, odf] {
        let basename = source.rsplit(['/', '\\']).next().unwrap_or(source).trim();
        let stem = match basename.rsplit_once('.') {
            Some((stem, ext)) if ["sod", "odf", "glb", "gltf", "m3d"].iter().any(|known| ext.eq_ignore_ascii_case(known)) => stem,
            _ => basename,
        };
        if !stem.is_empty() {
            let name = format!("b_{stem}");
            if !names.iter().any(|old: &String| old.eq_ignore_ascii_case(&name)) {
                names.push(name);
            }
        }
    }
    names
}

/// The first selected own unit that can build: the grid's builder.
pub fn builder(feed: &HudFeed) -> Option<&UnitView> {
    feed.selected_units().into_iter().find(|u| u.owner == feed.player && finished(u) && feed.def(u).is_some_and(|d| !d.build.list.is_empty() || !d.research_build.is_empty()))
}

fn build_enabled(feed: &HudFeed, caps: &commands::Capabilities) -> bool {
    if caps.build { return true; }
    let own: Vec<_> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).collect();
    !own.is_empty() && own.iter().all(|u| {
        finished(u) && !u.flags.contains(sta_sim::view::UnitFlags::BUILDING)
            && feed.def(u).is_some_and(|d| !d.build.list.is_empty() || !d.research_build.is_empty())
    })
}

/// The build buttons of the selected builder with the build cell each sits in (`BuildItem::slot`),
/// the buttons' own `cell` unset: the stock HUDs place them themselves.
pub(super) fn build_buttons_by_slot(feed: &HudFeed) -> Vec<(usize, Button)> {
    if feed.own_selection().is_empty() {
        return Vec::new();
    }
    let builder = build_enabled(feed, &commands::shared(feed)).then(|| builder(feed)).flatten();
    builder.map(|b| build_item_buttons(feed, b)).unwrap_or_default()
}

/// The empty build cells of the selected builder's page (a text tree's unbuildable items).
pub(super) fn build_holes_of(feed: &HudFeed) -> Vec<usize> {
    if feed.own_selection().is_empty() {
        return Vec::new();
    }
    let builder = build_enabled(feed, &commands::shared(feed)).then(|| builder(feed)).flatten();
    builder.map(|b| build_holes(feed, b)).unwrap_or_default()
}

/// How many empty build cells lie below a build button's own cell, given the empty cells
/// (`holes`): a stock palette that packs its buttons adds this to the button's place in the list.
/// A build button is found by its cell in the full-capacity grid. Zero for any other button.
pub(super) fn holes_before(button: &Button, holes: &[usize]) -> usize {
    let Act::Build { .. } = button.act else { return 0 };
    let slot = button.cell - usize::from(button.cell > CANCEL_CELL) - usize::from(button.cell > BACK_CELL);
    holes.iter().filter(|h| **h < slot).count()
}

/// The cells of the grid for the selection.
///
/// Top page: Build (Q) when a builder is selected; Stop (S) and the three
/// formations (D F G) for own units; nothing for an enemy or nothing selected.
/// Build page: the builder's list fills the cells but cancel (T) and back (G).
pub fn grid(feed: &HudFeed, page: Page) -> Vec<Button> {
    grid_with_capacity(feed, page, GRID_COLS * GRID_ROWS)
}

/// Shared action construction with a presentation-specific build capacity.
/// Stock palettes page the full list; the LCARS wrapper preserves its 15 cells.
pub(super) fn grid_with_capacity(feed: &HudFeed, page: Page, capacity: usize) -> Vec<Button> {
    grid_with(feed, page, capacity, false)
}

/// The grid of the stock palette (Armada II and the mod family's stock HUD; Armada I has its own): the full build list and
/// the menu button rules measured on the original (`stock`, see [`grid_with`]).
pub(super) fn stock_grid(feed: &HudFeed, page: Page) -> Vec<Button> {
    grid_with(feed, page, usize::MAX, true)
}

/// The grid; `stock` is the stock palette, which follows the original's menu buttons where a frame of it measured
/// them: a class with several menu flags shows ONE menu button, Evolve before Research before Build; the Build button
/// with several builders selected is drawn greyed, not hidden (measured, frame, modded bench, one launch, stock
/// Armada II data). The mod family's stock HUD takes the same rules (INTERIM, not measured for that profile: the rule it
/// replaces was an unmeasured reading that the frames contradicted, and no reading exists for that family). Every other
/// HUD keeps its own rules.
fn grid_with(feed: &HudFeed, page: Page, capacity: usize, stock: bool) -> Vec<Button> {
    if page == Page::VesselLog {
        return vessel_log_grid(feed, capacity);
    }
    if let Page::Communications(recipient) = page {
        return communications(feed, recipient, capacity);
    }
    let own = feed.own_selection();
    if own.is_empty() {
        return Vec::new();
    }
    let caps = commands::shared(feed);
    let builder = build_enabled(feed, &caps).then(|| builder(feed)).flatten();
    if let Page::Modules(page) = page {
        return module_yard::buttons(feed, page, capacity, stock);
    }
    if page == Page::Formations && caps.move_order {
        if feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            return vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back"))];
        }
        if let Some(db) = feed.content.as_deref().filter(|db| !db.formations().is_empty()) {
            let mut out = Vec::new();
            for (slot, (f, kind)) in db
                .formations()
                .iter()
                .filter_map(|f| f.id.and_then(sta_sim::group::content_formation_kind).map(|k| (f, k)))
                .enumerate()
            {
                let Some(cell) = (0..capacity).filter(|c| *c != BACK_CELL).nth(slot) else { continue };
                out.push(button(cell, &f.name, Act::Formation(kind), &tooltip_key("Choose formation")));
            }
            out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")));
            out.sort_by_key(|b| b.cell);
            return out;
        }
        return vec![
            button(0, &tr("Line"), Act::Formation(FORM_LINE), &tooltip_key("Formation: line")),
            button(1, &tr("Column"), Act::Formation(FORM_COLUMN), &tooltip_key("Formation: column")),
            button(2, &tr("Wedge"), Act::Formation(FORM_WEDGE), &tooltip_key("Formation: wedge")),
            button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")),
        ];
    }
    if page == Page::Build
        && let Some(b) = builder
    {
        let mut out = Vec::new();
        // The capacity may be `usize::MAX` (the stock palettes), so the cells are walked, never collected.
        for (slot, mut btn) in build_item_buttons(feed, b) {
            let Some(cell) = (0..capacity).filter(|c| *c != CANCEL_CELL && *c != BACK_CELL).nth(slot) else { continue };
            btn.cell = cell;
            out.push(btn);
        }
        let one = super::cancel::one_at_a_time(feed);
        let tip = if one { "Cancel construction" } else { "Cancel the queue" };
        let mut cancel = button(CANCEL_CELL, &tr("Cancel"), Act::Cancel(b.id), &tooltip_key(tip));
        if one && super::cancel::orders(feed).is_empty() {
            cancel.look = Look::Locked;
        }
        out.push(cancel);
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Back")));
        out.sort_by_key(|b| b.cell);
        return out;
    }
    let mut out = Vec::new();
    let mut evolve_extra = false;
    if let Some(builder) = builder {
        // A class with the research key gets the Research menu button, while its
        // contents still use the build page.
        let key = |k: &str| feed.def(builder).is_some_and(|def| def.raw.bool(k) == Some(true));
        let embryo = feed.def(builder).is_some_and(UnitDef::is_evolver);
        let research = !embryo && key("research");
        // The evolve key gives an Evolve button by the same mechanism (own sprite name and
        // tooltip keys; it opens the same item page). Read from data: the keys; that they choose
        // the button is read from the executable, static; no frame of the original yet.
        // An evolve-only class has it in the opener's place; a class with a builder key keeps
        // Build and gets Evolve in the first free cell (below). INTERIM: the position of a second
        // menu button is STA64's choice, not determined for the original.
        // The STATE of each top-level menu button is its own (read from the executable, static; the cases with a
        // single flag measured): Research is on by its class flag alone, Build needs exactly one unit selected,
        // Evolve needs every selected unit to be of one class. No state makes another exclusive.
        let selected = feed.selected_units();
        let single = selected.len() == 1;
        let one_class = selected.iter().all(|u| u.def == selected[0].def);
        let builds = !embryo && (key("builder_ship") || key("builder_facility"));
        let research_on = research;
        let evolve_on = (embryo || key("evolve")) && one_class;
        let build_on = !embryo && single && (builds || !key("evolve"));
        // The SLOTS stay as they were (INTERIM, ambiguous in the read): after the states are set the original packs
        // the buttons that are on into the grid by their configured locations, and whether two buttons that are on
        // each get a cell of their own or share one is not settled (reading one: separate cells, the second shifts
        // the rest; reading two: a cell holds several modes and one wins). Today's slots: Research takes the opener's
        // cell and hides an Evolve that is on with it; Evolve takes the opener's cell when Build is off, else the
        // first free cell. Needs the install's button location keys and one frame of the original.
        evolve_extra = evolve_on && build_on && !research_on && !stock;
        // The stock palette (`stock`) follows the frames of the original instead (measured, frame, modded bench, one
        // launch, stock Armada II data; the mod family's stock HUD follows it too, INTERIM, not measured for it):
        // one menu button by the flags, Evolve over Research over Build, and Build greyed with several builders.
        // INTERIM, two readings, for the other HUDs: a menu button whose own state is off (several builders selected, or an Evolve over
        // several classes) is NOT DRAWN here (reading one: the original hides it). Reading two: the original draws it
        // greyed and unusable. The read gives the state rule only (grade: read from the executable, static); whether
        // an off button is hidden or greyed is not settled and needs a frame of the original.
        let (caption, greyed) = if stock {
            // Measured (frame, modded bench, one launch): one menu button in the Build slot by each pair of class flags,
            // Evolve before Research before Build; Build drawn greyed with two builders of one class selected.
            // INFERRED, not seen: a class with all three flags shows Evolve (transitive from the pairs), and Build is
            // greyed for any selection of several builders (a mixed selection was not staged).
            // Not measured, so as on main: an Evolve over several classes is not drawn.
            let build_like = !embryo && (builds || !key("evolve"));
            if embryo || key("evolve") {
                (evolve_on.then_some("Evolve"), false)
            } else if research {
                (Some("Research"), false)
            } else if build_like {
                (Some("Build"), !single)
            } else {
                (None, false)
            }
        } else if research_on {
            (Some("Research"), false)
        } else if evolve_on && !build_on {
            (Some("Evolve"), false)
        } else if build_on {
            (Some("Build"), false)
        } else {
            (None, false)
        };
        if let Some(caption) = caption {
            let mut opener = button(0, &tr(caption), Act::OpenBuild, &tooltip_key(match caption { "Research" => "Research menu", "Evolve" => "Evolve menu", _ => "Build" }));
            if caption == "Research" {
                opener.sprite_names = vec!["b_research".into()];
                opener.verbose = Some(tooltip_key("Open the research menu."));
            } else if caption == "Evolve" {
                opener = evolve_button(0);
            }
            if greyed {
                opener.look = Look::Locked;
            }
            out.push(opener);
        }
    }
    if caps.rally {
        out.push(button(
            1,
            &tr("Rally"),
            Act::Target(TargetMode::Rally),
            &tooltip_key("Set rally point"),
        ));
    }
    if caps.move_order {
        out.push(button(2, &tr("Move"), Act::Target(TargetMode::Move), &tooltip_key("Move")));
        if !feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            out.push(button(7, &tr("Formations"), Act::OpenFormations, &tooltip_key("Choose formation")));
        }
    }
    if caps.stop {
        out.push(button(6, &tr("Stop"), Act::Stop, &tooltip_key("Stop")));
    }
    if caps.attack {
        out.push(button(
            3,
            &tr("Attack"),
            Act::Target(TargetMode::Attack),
            &tooltip_key("Attack"),
        ));
    }
    if caps.mine {
        out.push(button(4, &tr("Mine"), Act::Target(TargetMode::Mine), &tooltip_key("Mine")));
    }
    if caps.colonize {
        out.push(button(8, &tr("Colonize"), Act::Target(TargetMode::Colonize), &tooltip_key("Colonize")));
    }
    if caps.transport {
        let mut b = button(14, &tr("Transport"), Act::Target(TargetMode::Transport), &tooltip_key("Transport"));
        // Use the same aiming and stop rules as the stock control.
        if !super::commands::transport_can_aim(feed, &caps) && super::commands::rail_transport(feed).stop.is_empty() {
            b.look = Look::Locked;
        }
        out.push(b);
    }
    if caps.repair {
        // Cell 1 is the producers' Rally; a craft that can move is never one.
        out.push(button(1, &tr("Repair"), Act::Target(TargetMode::Repair), &tooltip_key("Repair at a shipyard")));
    }
    if caps.decommission {
        out.push(button(13, &tr("Decommission"), Act::Target(TargetMode::Decommission), &tooltip_key("Decommission")));
    }
    if caps.recrew {
        let mut b = button(9, &tr("Recrew"), Act::Recrew, &tooltip_key("Recrew"));
        if !caps.recrew_ready { b.look = Look::Locked; }
        out.push(b);
    }
    for (i, special) in commands::palette_specials(feed).iter().enumerate() {
        let (slot, kind, members) = (&special.key, &special.kind, &special.members);
        let cell = if let Some(cell) = [5, 10, 11, 12, 13, 14].get(i) {
            *cell
        } else if capacity == usize::MAX {
            9 + i
        } else {
            continue;
        };
        let weapon = special_weapon(feed, special);
        if own.len() > 1 && weapon.is_some_and(|weapon| weapon.fleet_policy.single_selection) {
            continue;
        }
        // `showOnlyIfHasTech` (3.x): hidden, not greyed, while the team lacks the weapon's technology.
        if let (Some(weapon), Some(db)) = (weapon, feed.content.as_deref())
            && weapon.fleet_policy.hide_without_tech
            && !members.iter().any(|&(id, _)| sta_sim::specials::a1_weapon_researched(&feed.view, db, id, weapon))
        {
            continue;
        }
        let channel_on = matches!(kind, sta_sim::specials::SpecialKind::A2(_))
            && members.iter().any(|&(id, slot)| sta_sim::specials::a1_special_active(&feed.view, id, slot));
        let targeted = (*kind == sta_sim::specials::SpecialKind::Replace
            && special_targeted(feed, members) == Some(true))
            || !channel_on && matches!(
                kind,
                sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point)
                | sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis)
            );
        if *kind == sta_sim::specials::SpecialKind::Replace && special_targeted(feed, members).is_none() { continue; }
        // Native: a replace weapon whose `buttonSlot` key says 0 has no button. (In the Armada II family no
        // special with a slot of zero or below has one; `commands::special_list`.)
        if *kind == sta_sim::specials::SpecialKind::Replace && weapon.is_some_and(|w| w.raw.i64("buttonSlot") == Some(0)) { continue; }
        let act = if targeted { Act::Target(TargetMode::Special(*slot)) } else { Act::Special(*slot) };
        let mut b = if *kind == sta_sim::specials::SpecialKind::PointDefence {
            let Some((state, ready)) = point_defence_state(feed, members) else { continue };
            let status = match state {
                PointDefenceState::Off => tr("Off"),
                PointDefenceState::On => tr("On"),
                PointDefenceState::Mixed => tr("Mixed"),
            };
            let label = trf("PD: {0}", &[&status]);
            let tip = trf("Point defence: {0}", &[&status]);
            let mut b = button(cell, &label, act, &tip);
            if !ready { b.look = Look::Locked; }
            b
        } else if *kind == sta_sim::specials::SpecialKind::Cloak {
            let name = weapon.filter(|w| w.class.0 == "phasecloakdevice")
                .map_or("Cloak", |w| w.raw.str("wpnName").unwrap_or("Phase Cloak"));
            button(cell, &tr(name), act, &tooltip_key("Toggle cloak"))
        } else {
            let label = weapon.map_or("Replace", |w| w.raw.str("wpnName").unwrap_or(&w.odf));
            let mut b = button(cell, &tr(label), act, &tooltip_key(label));
            if matches!(kind, sta_sim::specials::SpecialKind::A1(_) | sta_sim::specials::SpecialKind::A2(_)) {
                // Armada II family: enabled while any selected craft may use the weapon, ready or not (read from the
                // executables, static); Fleet Operations 4 and Roots fill a recharging one (`recharge_fill`).
                b.look = if feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)| match kind {
                    sta_sim::specials::SpecialKind::A1(_) => sta_sim::specials::a1_special_ready(&feed.view, db, id, slot),
                    sta_sim::specials::SpecialKind::A2(_) if db.profile().is_armada2() => sta_sim::specials::a2_special_takes_order(&feed.view, db, id, slot),
                    sta_sim::specials::SpecialKind::A2(_) => sta_sim::specials::a2_special_ready(&feed.view, db, id, slot),
                    _ => false,
                })) || super::recharge_fill::special_fill(feed, *slot).is_some()
                    && feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)| match kind {
                        // Research still greys the button out in the original (its giver test checks it).
                        sta_sim::specials::SpecialKind::A1(_) => sta_sim::specials::a1_special_researched(&feed.view, db, id, slot),
                        _ => false,
                    })) { Look::Ready } else { Look::Locked };
            }
            b
        };
        if let Some(weapon) = weapon {
            if matches!(kind, sta_sim::specials::SpecialKind::Replace | sta_sim::specials::SpecialKind::Resource | sta_sim::specials::SpecialKind::A1(_) | sta_sim::specials::SpecialKind::A2(_))
                || weapon.class.0 == "phasecloakdevice"
            {
                let stem = weapon.odf.rsplit(['/', '\\']).next().unwrap_or(&weapon.odf).trim_end_matches(".odf");
                b.sprite_names = vec![format!("b_{stem}"), stem.to_owned()];
            }
            if let Some(tip) = weapon.raw.str("tooltip") {
                b.tip = tip.to_owned();
            }
            // The weapon class reads `verboseTooltip` only (read from the executable, static).
            b.verbose = weapon.raw.str("verboseTooltip").map(str::to_owned);
        }
        out.push(b);
    }
    if evolve_extra {
        let cell = (0..).find(|c| !out.iter().any(|b| b.cell == *c)).unwrap_or(0);
        out.push(evolve_button(cell));
    }
    out.sort_by_key(|b| b.cell);
    out
}

/// The Evolve menu button: it opens the same item page as Build (`Act::OpenBuild`).
fn evolve_button(cell: usize) -> Button {
    let mut b = button(cell, &tr("Evolve"), Act::OpenBuild, &tooltip_key("Evolve menu"));
    b.sprite_names = vec!["b_evolve".into()];
    b.verbose = Some(tooltip_key("Open the evolve menu."));
    b
}

/// The weapon a special button stands for: in the Armada II family the weapon whose entry it is (the first merged
/// unit's; the palette keeps that one's mode); elsewhere the slot's weapon when every selected owner uses the same one.
pub(super) fn selected_special_weapon(feed: &HudFeed, key: u8) -> Option<&sta_content::WeaponDef> {
    special_weapon(feed, &commands::palette_specials(feed).into_iter().find(|s| s.key == key)?)
}

/// [`selected_special_weapon`] for a palette special already at hand.
pub(super) fn special_weapon<'a>(feed: &'a HudFeed, special: &commands::PaletteSpecial) -> Option<&'a sta_content::WeaponDef> {
    let db = feed.content.as_deref()?;
    let mut weapons = special.members.iter().map(|&(id, slot)| {
        let u = feed.view.unit(id)?;
        let (_, weapon) = sta_sim::specials::specials_in_view(db, feed.def(u)?, &feed.view, id).nth(usize::from(slot))?;
        Some(weapon)
    });
    if db.profile().is_armada2() {
        return db.weapon(special.weapon);
    }
    let weapon = weapons.next()??;
    weapons.all(|other| other.is_some_and(|w| w.key == weapon.key)).then_some(weapon)
}

/// The replace weapons of a special button's units (`members`) must agree on whether they require a map pick.
pub(super) fn special_targeted(feed: &HudFeed, members: &[(EntityId, u8)]) -> Option<bool> {
    let db = feed.content.as_deref()?;
    let need_target = |&(id, slot): &(EntityId, u8)| {
        let def = feed.def(feed.view.unit(id)?)?;
        sta_sim::specials::specials_of(db, def).nth(usize::from(slot))
            .filter(|(kind, _)| *kind == sta_sim::specials::SpecialKind::Replace)
            .map(|(_, weapon)| weapon.base.need_target == Some(true))
    };
    let targeted = need_target(members.first()?)?;
    members.iter().all(|m| need_target(m) == Some(targeted)).then_some(targeted)
}

fn vessel_log_grid(feed: &HudFeed, capacity: usize) -> Vec<Button> {
    let Some(db) = feed.content.as_deref() else { return Vec::new(); };
    let mut entries = std::collections::BTreeMap::new();
    for row in &feed.view.refit_log {
        if row.owner != feed.player { continue; }
        let Some(def) = db.unit(row.definition).filter(|def| !def.hidden && !def.fleet_policy.ignore_interface) else { continue; };
        entries.insert(row.log_id, (row, def));
    }
    let cells = (0..capacity).filter(|&cell| cell != BACK_CELL);
    let mut buttons: Vec<_> = cells.zip(entries.values().rev()).map(|(cell, (row, def))| {
        let status = if row.origin == sta_content::def::LogOrigin::Evolved { tr("Evolved") } else { tr("Replaced") };
        let mut item = button(cell, &def.odf, Act::LogVessel(row.vessel),
            &trf("{0} vessel log entry {1} at tick {2}", &[&status, &row.log_id.0, &row.clock]));
        if !feed.view.unit(row.vessel).is_some_and(|u| u.owner == feed.player) { item.look = Look::Locked; }
        item
    }).collect();
    buttons.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tooltip_key("Return to communications")));
    buttons
}

fn communications(feed: &HudFeed, recipient: Option<PlayerId>, capacity: usize) -> Vec<Button> {
    // Gifts and the vessel log: every FO hook build reads the race gift keys and the replace-weapon log keys.
    let Some(db) = feed.content.as_deref().filter(|db| db.profile().has_fo_hook()) else {
        return Vec::new();
    };
    let allies = feed.view.players.iter().filter(|peer| peer.id != feed.player && !peer.eliminated
        && sta_sim::context::is_friend(&feed.view, feed.player, peer.id)
        && sta_sim::context::is_friend(&feed.view, peer.id, feed.player));
    let cells = (0..capacity).filter(|&cell| cell != BACK_CELL);
    let mut out = Vec::new();
    if let Some(to) = recipient.filter(|&to| allies.clone().any(|peer| peer.id == to)) {
        let own = feed.own_selection();
        if !own.is_empty() {
            out.push(button(0, &tr("Gift ships"), Act::GiftUnits(to), &trf("Transfer eligible selected ships to Player {0}", &[&(u16::from(to.0) + 1)])));
        }
        if let Some(me) = feed.view.player(feed.player) {
            let race = feed.view.attrs.seats.iter().find(|seat| seat.player == feed.player)
                .and_then(|seat| seat.race.as_deref()).unwrap_or_default();
            let slots = (0..=4u8).filter(|&slot| db.allows_resource_gift(race, slot));
            let stock = db.resources();
            for (cell, (slot, amount)) in cells.filter(|&cell| cell != 0).zip(slots.flat_map(|slot| [(slot, 100), (slot, 500)])) {
                let name = if slot == 4 { "Crew" } else { stock.name(usize::from(slot)) };
                let balance = if slot == 4 { me.crew } else { me.resources.get(usize::from(slot)).copied() };
                let mut item = button(cell, &trf("{0} {1}", &[&amount, &name]), Act::GiftResource { to, slot, amount },
                    &trf("Give {0} {1} to Player {2}", &[&amount, &name, &(u16::from(to.0) + 1)]));
                item.look = if balance.is_some_and(|b| b >= Fixed::from_int(amount)) { Look::Ready } else { Look::Locked };
                out.push(item);
            }
        }
        out.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tooltip_key("Choose an ally")));
    } else {
        for (cell, peer) in cells.filter(|&cell| cell != 4).zip(allies) {
            let label = trf("Player {0}", &[&(u16::from(peer.id.0) + 1)]);
            out.push(button(cell, &label, Act::Communications(Some(peer.id)), &trf("Send gifts to {0}", &[&label])));
        }
        out.push(button(4, &tr("Vessel log"), Act::VesselLog, &tooltip_key("Open the Fleet Operations vessel log")));
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications")));
    }
    out
}

/// Armada I multiplayer choices, through STA64's command grid.
pub(super) fn a1_communications(feed: &HudFeed, recipient: Option<PlayerId>, capacity: usize) -> Vec<Button> {
    use crate::game::net_match::ChatTarget;
    use sta_sim::setup::ArmadaOneDiplomacy;
    let Some(me) = feed.view.player(feed.player).filter(|me| !me.eliminated) else {
        return vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications"))];
    };
    let peers = feed.view.players.iter().filter(|peer| peer.id != feed.player && !peer.eliminated);
    let diplomacy = feed.view.armada_one_victory;
    let fixed_teams = diplomacy.is_some_and(|mode| mode.mode == ArmadaOneDiplomacy::Teams);
    let mut out = Vec::new();
    if let Some(to) = recipient.filter(|&to| peers.clone().any(|peer| peer.id == to)) {
        let current = me.relations.iter().find_map(|&(id, relation)| (id == to).then_some(relation));
        let can_gift = current != Some(Relation::Enemy) && feed.view.player(to).is_some_and(|peer| {
            !peer.relations.contains(&(feed.player, Relation::Enemy))
        });
        for (cell, (label, relation)) in [(tr("Enemy"), Relation::Enemy), (tr("Neutral"), Relation::Neutral), (tr("Ally"), Relation::Ally)].into_iter().enumerate() {
            let mut item = button(cell, &label, Act::SetDiplomacy(to, relation), &trf("Set your stance toward Player {0}", &[&(u16::from(to.0) + 1)]));
            if current == Some(relation) {
                item.look = Look::Locked;
                item.tip = trf("Current stance toward Player {0}", &[&(u16::from(to.0) + 1)]);
            } else if fixed_teams {
                item.look = Look::Locked;
                item.tip = tr("Teams are fixed for this match.");
            }
            out.push(item);
        }
        let resources = resource_model(feed);
        let stock = [
            (0, resources.name(0), me.resources.first().copied()),
            (4, "Crew", me.crew),
        ];
        for (cell, (slot, name, balance, amount)) in (3..capacity).filter(|&cell| cell != BACK_CELL)
            .zip(stock.into_iter().flat_map(|(slot, name, balance)| [100, 500].map(|amount| (slot, name, balance, amount))))
        {
            let mut item = button(cell, &trf("{0} {1}", &[&amount, &name]), Act::GiftResource { to, slot, amount },
                &trf("Give up to {0} {1} to Player {2}", &[&amount, &name, &(u16::from(to.0) + 1)]));
            if !can_gift || balance.is_none_or(|stock| stock <= Fixed::ZERO) {
                item.look = Look::Locked;
            }
            out.push(item);
        }
        out.push(button(7, &tr("Private chat"), Act::ChatTarget(ChatTarget::Private(to)), &tr("Choose this player for chat. Press Enter to type.")));
        let mut give = button(8, &tr("Give units"), Act::GiftUnits(to), &tr("Transfer eligible selected units to this player"));
        if !can_gift || feed.own_selection().is_empty() {
            give.look = Look::Locked;
        }
        out.push(give);
        out.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tr("Choose another player")));
    } else {
        for (cell, peer) in (0..capacity).filter(|&cell| cell != BACK_CELL).zip(peers) {
            let label = trf("Player {0}", &[&(u16::from(peer.id.0) + 1)]);
            out.push(button(cell, &label, Act::Communications(Some(peer.id)), &trf("Communicate with {0}", &[&label])));
        }
        for (cell, (name, target)) in (out.len()..capacity).filter(|&cell| cell != BACK_CELL)
            .zip([(tr("Chat to all"), ChatTarget::All), (tr("Chat to allies"), ChatTarget::Allies), (tr("Chat to enemies"), ChatTarget::Enemies)])
        {
            out.push(button(cell, &name, Act::ChatTarget(target), &tr("Set chat recipients. Press Enter to type.")));
        }
        if let (Some(mode), Some(cell)) = (diplomacy, (0..capacity).find(|&cell| {
            cell != BACK_CELL && !out.iter().any(|button| button.cell == cell)
        })) {
            let on = mode.allows(feed.player);
            let label = if on { tr("Allied Victory On") } else { tr("Allied Victory Off") };
            let mut item = button(cell, &label, Act::SetAlliedVictory(!on), &tr("Allow a shared victory with every surviving ally"));
            if fixed_teams || mode.won(feed.player).is_some() {
                item.look = Look::Locked;
            }
            out.push(item);
        }
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications")));
    }
    out
}

/// The command a button's press puts in the queue, with the units it speaks
/// for (for the voice ack). `None` for the page buttons and for a build that
/// needs a site.
pub fn command(feed: &HudFeed, act: &Act) -> Option<(CommandKind, Vec<EntityId>)> {
    let own = feed.own_selection();
    let caps = commands::shared(feed);
    match act {
        Act::Order(UnitOrder::SearchAndDestroy) if caps.attack && caps.move_order => {
            Some((CommandKind::Order(Order::SearchAndDestroy { units: own.clone() }), own))
        }
        Act::Order(UnitOrder::StandDown) if caps.move_order && feed.content.as_deref().is_some_and(|db| db.features().a1_compat) => {
            Some((CommandKind::Order(Order::StandDown { units: own.clone() }), own))
        }
        Act::Order(UnitOrder::Scout) if caps.move_order => Some((CommandKind::Order(Order::Scout { units: own.clone() }), own)),
        Act::Order(kind @ (UnitOrder::Repair | UnitOrder::PriorityRepair)) if caps.repair => {
            let ships = commands::repairers(feed, &own);
            (!ships.is_empty()).then(|| {
                let units = ships.clone();
                let order = if *kind == UnitOrder::PriorityRepair {
                    Order::PriorityRepair { units, yard: None }
                } else {
                    Order::Repair { units, yard: None }
                };
                (CommandKind::Order(order), ships)
            })
        }
        Act::GiftUnits(to) => (!own.is_empty()).then(|| (CommandKind::Order(Order::GiftUnits { units: own.clone(), to: *to }), own)),
        Act::SetDiplomacy(to, relation) => Some((CommandKind::Order(Order::SetDiplomacy { to: *to, relation: *relation }), Vec::new())),
        Act::SetAlliedVictory(allow) => Some((CommandKind::Order(Order::SetAlliedVictory(*allow)), Vec::new())),
        Act::GiftResource { to, slot, amount } => Some((CommandKind::Order(Order::GiftResource {
            to: *to, slot: *slot, amount: Fixed::from_int(*amount),
        }), Vec::new())),
        Act::VesselLog | Act::LogVessel(_) | Act::Communications(_) | Act::ChatTarget(_) | Act::OpenBuild | Act::ConfigureModules(_) | Act::OpenFormations | Act::OpenNativeMenu(_) | Act::OpenOrders | Act::Order(_) | Act::Back | Act::Target(_) | Act::NativeFormation(_) | Act::NativeOrder(_) => None,
        Act::Alert(level) => {
            let units = commands::alert_units(feed, &own);
            (!units.is_empty()).then(|| (CommandKind::Order(Order::Alert { units: units.clone(), level: *level }), units))
        }
        Act::Recrew => {
            let units = commands::recrew_stations(feed, &own);
            (!units.is_empty()).then(|| (CommandKind::Order(Order::Recrew { units: units.clone(), on: None }), units))
        }
        Act::Stop if caps.stop => {
            Some((CommandKind::Order(Order::Stop { units: own.clone() }), own))
        }
        Act::Formation(kind) if caps.move_order => Some((
            CommandKind::Order(Order::Formation {
                units: own.clone(),
                kind: *kind,
            }),
            own,
        )),
        Act::Special(key) if caps.specials.iter().any(|s| s.0 == *key) => {
            let mut orders = special_press(feed, *key, commands::SpecialPress::Plain);
            (orders.len() == 1).then(|| orders.remove(0))
        }
        Act::Cancel(b) if super::cancel::one_at_a_time(feed) => own.contains(b)
            .then(|| super::cancel::order(&feed.production, *b)).flatten().map(|kind| (kind, vec![*b])),
        Act::Cancel(b) if build_enabled(feed, &caps) && builder(feed).is_some_and(|u| u.id == *b) => Some((
            CommandKind::Order(Order::Stop { units: vec![*b] }),
            vec![*b],
        )),
        Act::Build {
            builder: b,
            what,
            site: false,
            ..
        } if build_enabled(feed, &caps)
            && builder(feed).is_some_and(|u| {
                u.id == *b
                    && feed.def(u).is_some_and(|d| {
                        feed.production.iter().find(|row| row.builder == *b)
                            .and_then(|row| row.research.as_ref())
                            .and_then(|research| research.build_slots.as_ref())
                            .map_or_else(|| d.build.list.iter().any(|i| i.key == *what), |slots| slots.iter().any(|(_, key)| key == what))
                    })
                    && feed.content.as_deref().is_some_and(|db| {
                        if !db.a1_officers() || db.unit(*what).is_none_or(|d| d.a1_officer_upgrade_gain.is_none()) {
                            return true;
                        }
                        db.unit(u.def).and_then(|d| d.a1_base_officers.as_ref())
                            .is_some_and(|policy| policy.upgrade == Some(*what))
                            && feed.production.iter().find(|row| row.builder == *b)
                                .and_then(|row| row.officer_upgrades.as_ref())
                                .is_some_and(|state| state.remaining > 0)
                    })
            }) =>
        {
            Some((
                CommandKind::Order(Order::Build {
                    builder: *b,
                    what: *what,
                    at: None,
                }),
                vec![*b],
            ))
        }
        _ => None,
    }
}

/// The `Order::Special`s a press of the immediate special button `key` gives: one per distinct slot among the
/// units the button orders ([`commands::special_members`]), each unit at its own weapon; none when the button may
/// not be pressed now.
pub(super) fn special_press(feed: &HudFeed, key: u8, press: commands::SpecialPress) -> Vec<(CommandKind, Vec<EntityId>)> {
    use sta_sim::specials::SpecialKind;
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let Some(special) = commands::palette_specials(feed).into_iter().find(|s| s.key == key) else { return Vec::new() };
    let members = &special.members;
    let kind = special.kind;
    let any = |test: &dyn Fn(EntityId, u8) -> bool| members.iter().any(|&(id, slot)| test(id, slot));
    let pressable = (kind != SpecialKind::PointDefence
            || if special_weapon(feed, &special).is_some_and(|weapon| weapon.a1_special.is_some()) {
                any(&|id, slot| sta_sim::specials::a1_special_ready(&feed.view, db, id, slot))
            } else {
                point_defence_state(feed, members).is_some_and(|(_, ready)| ready)
            })
        && (!matches!(kind, SpecialKind::A1(_))
            || any(&|id, slot| sta_sim::specials::a1_special_ready(&feed.view, db, id, slot)
                && sta_sim::specials::a1_special_researched(&feed.view, db, id, slot)))
        // Armada II family: a button with any giver is pressable, ready or not ([`commands::special_givers`]).
        && (!matches!(kind, SpecialKind::A2(_)) || any(&|id, slot| if db.profile().is_armada2() {
            sta_sim::specials::a2_special_takes_order(&feed.view, db, id, slot)
        } else {
            sta_sim::specials::a2_special_ready(&feed.view, db, id, slot)
        }))
        && !matches!(kind, SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis))
        && (!matches!(kind, SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point))
            || any(&|id, slot| sta_sim::specials::a1_special_active(&feed.view, id, slot)))
        && (kind != SpecialKind::Replace || special_targeted(feed, members) == Some(false));
    if !pressable { return Vec::new() }
    special_orders(&commands::special_givers(feed, &special, press), sta_sim::command::Target::None).into_iter().map(|order| {
        let units = match &order { Order::Special { units, .. } => units.clone(), _ => Vec::new() };
        (CommandKind::Order(order), units)
    }).collect()
}

/// One `Order::Special` per distinct slot among `members`, in slot order, each naming the units that have the
/// weapon at that slot.
pub(super) fn special_orders(members: &[(EntityId, u8)], target: sta_sim::command::Target) -> Vec<Order> {
    let mut by_slot: std::collections::BTreeMap<u8, Vec<EntityId>> = std::collections::BTreeMap::new();
    for &(id, slot) in members {
        by_slot.entry(slot).or_default().push(id);
    }
    by_slot.into_iter().map(|(slot, units)| Order::Special { units, slot, target }).collect()
}

/// Every command a button's press puts in the queue: [`command`]'s one, or for
/// [`Act::SelfDestruct`] one `Order::Special` per distinct slot among the own selected units
/// that mount a self-destruct and may toggle it now (the sim toggles each unit on its own).
pub fn press_commands(feed: &HudFeed, act: &Act) -> Vec<(CommandKind, Vec<EntityId>)> {
    if let Act::RailSpecial(position) = act {
        return super::stock::a1::speed::special_orders(feed, *position, None, None)
            .into_iter().flat_map(|(orders, _)| orders).filter_map(|order| {
                let Order::Special { units, .. } = &order else { return None };
                let units = units.clone();
                Some((CommandKind::Order(order), units))
            }).collect();
    }
    if let Act::Special(key) = act {
        return if commands::shared(feed).specials.iter().any(|s| s.0 == *key) { special_press(feed, *key, commands::SpecialPress::Plain) } else { Vec::new() };
    }
    if *act == Act::CancelBuild {
        return super::cancel::orders(feed);
    }
    let Act::SelfDestruct = act else { return command(feed, act).into_iter().collect() };
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let mut by_slot: std::collections::BTreeMap<u8, Vec<EntityId>> = std::collections::BTreeMap::new();
    for (id, slot) in commands::self_destruct_units(feed) {
        if sta_sim::specials::a2_special_ready(&feed.view, db, id, slot) {
            by_slot.entry(slot).or_default().push(id);
        }
    }
    by_slot.into_iter().map(|(slot, units)| (
        CommandKind::Order(Order::Special { units: units.clone(), slot, target: sta_sim::command::Target::None }),
        units,
    )).collect()
}

// ---- the resources strip ----------------------------------------------------

/// One entry of the strip.
#[derive(Debug, Clone, PartialEq)]
pub struct ResEntry {
    /// The game's word for it (`Tritanium`), lower case for a built-in entry.
    pub name: String,
    /// The resource id, for its colour.
    pub id: usize,
    pub text: String,
}

/// The strip: the player's stock in the order dilithium, metal, latinum,
/// biomatter (the order Refit's HUD.md asks for), those the race has, then the
/// crew when initialized, then officers as "in use/capacity", subject to the
/// race's authored hide flags.
pub fn resources(feed: &HudFeed, no: [bool; 4], no_personnel: [bool; 2]) -> Vec<ResEntry> {
    let Some(p) = feed.view.player(feed.player) else { return Vec::new() };
    let names = resource_model(feed);
    let mut out: Vec<ResEntry> = [0usize, 2, 1, 3]
        .into_iter()
        .filter(|&i| !no[i])
        .map(|i| ResEntry { name: names.name(i).to_owned(), id: i, text: (p.resources.get(i).map_or(0.0, |f| f.to_f32()) as i64).to_string() })
        .collect();
    if !no_personnel[0] && let Some(crew) = p.crew {
        out.push(ResEntry { name: "crew".into(), id: 5, text: (crew.to_bits() / Fixed::ONE.to_bits()).to_string() });
    }
    if !no_personnel[1] && (p.officers[1] > Fixed::ZERO || feed.content.as_deref().is_some_and(ContentDb::a1_officers)) {
        out.push(ResEntry { name: "officers".into(), id: 4, text: officer_text(p.officers) });
    }
    out
}

/// The officers readout, "in use/capacity", for every profile. Armada I follows the same form.
/// Evidence: stated by a player (original at mission start); not measured. Interim.
pub(super) fn officer_text([used, cap]: [Fixed; 2]) -> String {
    let whole = |value: Fixed| value.to_bits() / Fixed::ONE.to_bits();
    format!("{}/{}", whole(used), whole(cap))
}

/// Everything the HUD draws, for change detection.
#[derive(Debug, Clone, PartialEq)]
pub struct Models {
    pub info: Info,
    pub grid: Vec<Button>,
    pub resources: Vec<ResEntry>,
}

pub fn models(feed: &HudFeed, page: Page, no: [bool; 4], no_personnel: [bool; 2]) -> Models {
    let mut grid = grid(feed, page);
    scramble_buttons(feed, &mut grid);
    Models { info: info(feed), grid, resources: resources(feed, no, no_personnel) }
}

/// Nanites rearrange controls while their commands remain usable.
pub(super) fn scramble_buttons(feed: &HudFeed, buttons: &mut [Button]) {
    let Some(until) = feed.view.a1_specials.scrambled_until(feed.player) else { return };
    let phase = feed.view.tick / (2 * u64::from(sta_core::TICK_HZ)) + until;
    // Rotate only occupied positions, keeping the Armada I control grid and
    // speed rail in their own groups.
    for rail in [false, true] {
        let is_rail = |button: &Button| (button.cell >= 100) == rail;
        let mut cells: Vec<_> = buttons.iter().filter(|b| is_rail(b)).map(|b| b.cell).collect();
        if cells.len() > 1 {
            let shift = 1 + (phase % (cells.len() as u64 - 1)) as usize;
            cells.rotate_left(shift);
            for (button, cell) in buttons.iter_mut().filter(|b| is_rail(b)).zip(cells) {
                button.cell = cell;
            }
        }
    }
}

/// Counts by def name of a player's finished units, for the tests and the
/// bench log.
pub fn owned_counts(feed: &HudFeed) -> BTreeMap<String, u32> {
    let mut m = BTreeMap::new();
    if let Some(db) = feed.content.as_deref() {
        for u in feed.view.units.iter().filter(|u| u.owner == feed.player && finished(u)) {
            if let Some(n) = db.name(u.def) {
                *m.entry(n.to_owned()).or_insert(0) += 1;
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, TechTree, WeaponDef, WeaponKind};
    use sta_sim::view::{PlayerView, UnitFlags};
    use sta_sim::{TeamId, Vec3};

    const ME: PlayerId = PlayerId(1);

    fn unit(db: &ContentDb, id: u32, odf: &str, owner: u8, hull: f64, progress: Option<f64>) -> UnitView {
        let f = Fixed::from_f64;
        let shield = [[f(50.0), f(100.0)]; 4];
        UnitView {
            id: EntityId(id),
            def: db.key(odf).unwrap(),
            owner: PlayerId(owner),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [f(hull), f(100.0)],
            shields: shield,
            crew: None,
            energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE,
            progress: progress.map(f),
        }
    }

    fn player(id: u8, team: u8, stock: [f64; 4], officers: [f64; 2]) -> PlayerView {
        PlayerView { crew: None,
            id: PlayerId(id),
            team: TeamId(team),
            resources: stock.iter().map(|v| Fixed::from_f64(*v)).collect(),
            officers: officers.map(Fixed::from_f64),
            eliminated: false,
            relations: Vec::new(),
        }
    }

    fn feed(db: ContentDb, units: Vec<UnitView>, selected: &[u32]) -> HudFeed {
        let view = WorldView {
            units,
            players: vec![player(1, 1, [3000.0, 20.0, 700.0, 0.0], [3.0, 10.0]), player(2, 2, [0.0; 4], [0.0; 2])],
            ..Default::default()
        };
        HudFeed { view: Arc::new(view), player: ME, selected: selected.iter().map(|&i| EntityId(i)).collect(), content: Some(Arc::new(db)), ..Default::default() }
    }

    /// `fake::db()` with a tech tree.
    fn db_with(tree: Option<&str>) -> ContentDb {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        if let Some(t) = tree {
            b = b.tech_tree(TechTree::parse("t.tt", t).0);
        }
        b.build().unwrap()
    }

    #[test]
    fn a2_specials_offer_their_authored_buttons_and_page_the_stock_palette() {
        let mut build = ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
        let mut ship = UnitDef::new("special_ship", "craft");
        ship.special_energy_max = Fixed::from_int(10);
        for index in 0..8 {
            let name = format!("special_{index}");
            let target = if index == 1 { A2Target::Entity } else { A2Target::Immediate };
            let mut weapon = WeaponDef::new(&name, "myotron", WeaponKind::Projectile);
            weapon.ordnance_name = Some(format!("{name}_shot"));
            weapon.a2_special = Some(A2SpecialDef {
                target,
                effect: if index == 1 { A2Effect::Polaron } else { A2Effect::RestoreShields(Fixed::ONE) },
                duration: 0,
                flight: 0,
                max_targets: 1,
                hit_condition: 0,
                projectile: false,
            });
            weapon.range = Fixed::from_int(100);
            weapon.base.targets.enemy_craft = Some(true);
            weapon.raw = Arc::new(sta_odf::resolve(&name, &mut |_| Some(format!(
                "buttonSlot = {}\nwpnName = \"Special {index}\"\ntooltip = \"Ability tip\"\nverboseTooltip = \"Ability detail\"\n",
                if index == 7 { -1 } else { index as i64 + 1 },
            ))).unwrap());
            weapon.base.special = Some(true);
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new(&name), node: String::new(), arc: None });
            build = build.weapon(weapon);
        }
        let db = build.unit(ship).build().unwrap();
        let mut f = feed(db.clone(), vec![
            unit(&db, 1, "special_ship", 1, 100.0, None),
            unit(&db, 2, "special_ship", 2, 100.0, None),
        ], &[1]);
        Arc::make_mut(&mut f.view).players[0].relations.push((PlayerId(2), sta_sim::view::Relation::Enemy));
        // Seven list entries; the seventh weapon falls back into the first place, which has no button.
        assert_eq!(commands::shared(&f).specials.len(), 6);

        let stock = grid_with_capacity(&f, Page::Top, usize::MAX);
        assert_eq!(stock.iter().filter(|button| matches!(button.act, Act::Special(_) | Act::Target(TargetMode::Special(_)))).count(), 6);
        assert_eq!(grid(&f, Page::Top).iter().filter(|button| matches!(button.act, Act::Special(_) | Act::Target(TargetMode::Special(_)))).count(), 6);
        // Keys are palette places: the second weapon (slot 1) has `buttonSlot` 2.
        let target = stock.iter().find(|button| button.act == Act::Target(TargetMode::Special(2))).unwrap();
        assert_eq!(target.label, "SPECIAL 1");
        assert_eq!((target.tip.as_str(), target.verbose.as_deref()), ("Ability tip", Some("Ability detail")));
        assert_eq!(target.sprite_names[0], "b_special_1");
        assert_eq!(command(&f, &target.act), None);
        assert!(matches!(command(&f, &Act::Special(1)), Some((CommandKind::Order(Order::Special { slot: 0, target: sta_sim::command::Target::None, .. }), _))));
        let targeted = super::super::target_order(&f, TargetMode::Special(2), Some(EntityId(2)), None);
        assert!(matches!(targeted, Some((orders, _)) if matches!(&orders[0], Order::Special { slot: 1, target: sta_sim::command::Target::Entity(EntityId(2)), .. })));
    }

    /// #1958: `showOnlyIfHasTech` (3.x) hides a special's button while the team lacks its technology; without the
    /// key the button stays. Invented names.
    #[test]
    fn show_only_if_has_tech_hides_a_special_until_its_technology_is_available() {
        let specials = |hide: bool, station: bool| {
            let build = ContentDb::builder().profile(sta_content::Profile::Fo3);
            let mut ship = UnitDef::new("special_ship", "craft");
            ship.special_energy_max = Fixed::from_int(10);
            let mut weapon = WeaponDef::new("gated_special", "myotron", WeaponKind::Projectile);
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.fleet_policy.hide_without_tech = hide;
            weapon.raw = Arc::new(sta_odf::resolve("gated_special", &mut |_| Some("buttonSlot = 1\n".to_owned())).unwrap());
            weapon.base.special = Some(true);
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new("gated_special"), node: String::new(), arc: None });
            let db = build.weapon(weapon).unit(ship).unit(UnitDef::new("gate_station", "starbase"))
                .tech_tree(TechTree::parse("t.tt", "special_ship 0\ngate_station 0\ngated_special 1 gate_station\n").0)
                .build().unwrap();
            let mut units = vec![unit(&db, 1, "special_ship", 1, 100.0, None)];
            if station {
                units.push(unit(&db, 2, "gate_station", 1, 100.0, None));
            }
            let f = feed(db, units, &[1]);
            grid_with_capacity(&f, Page::Top, usize::MAX).iter()
                .filter(|b| matches!(b.act, Act::Special(_) | Act::Target(TargetMode::Special(_)))).count()
        };
        assert_eq!(specials(true, false), 0, "hidden while the technology is missing");
        assert_eq!(specials(true, true), 1, "shown once it is available");
        assert_eq!(specials(false, false), 1, "without the key the button stays (greyed)");
    }

    /// The Armada II family keeps a researched special that is short of energy enabled, on a ship or a station
    /// (Fleet Operations 4 and Roots with its recharge fill); research still greys it out, and Native locks it.
    /// Invented names.
    #[test]
    fn a_recharging_special_stays_enabled_once_researched() {
        let look = |profile: sta_content::Profile, class: &str, researched: bool| {
            let mut holder = UnitDef::new("special_holder", class);
            holder.special_energy_max = Fixed::from_int(10);
            let mut weapon = WeaponDef::new("charged_special", "myotron", WeaponKind::Projectile);
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.base.special = Some(true);
            weapon.energy_cost = Fixed::from_int(8);
            weapon.recharge_need = Fixed::from_int(8);
            weapon.raw = Arc::new(sta_odf::resolve("charged_special", &mut |_| Some("buttonSlot = 1\n".to_owned())).unwrap());
            holder.hardpoints.push(Hardpoint { weapon: DefRef::new("charged_special"), node: String::new(), arc: None });
            let db = ContentDb::builder().profile(profile).weapon(weapon).unit(holder).unit(UnitDef::new("gate_station", "starbase"))
                .tech_tree(TechTree::parse("t.tt", "special_holder 0\ngate_station 0\ncharged_special 1 gate_station\n").0)
                .build().unwrap();
            let mut holder = unit(&db, 1, "special_holder", 1, 100.0, None);
            holder.energy = Some([Fixed::from_int(2), Fixed::from_int(10)]);
            let mut units = vec![holder];
            if researched {
                units.push(unit(&db, 2, "gate_station", 1, 100.0, None));
            }
            let f = feed(db, units, &[1]);
            let fill = super::super::recharge_fill::special_fill(&f, 1);
            let look = grid_with_capacity(&f, Page::Top, usize::MAX).into_iter()
                .find(|b| matches!(b.act, Act::Special(_) | Act::Target(TargetMode::Special(_)))).map(|b| b.look);
            (look, fill)
        };
        use sta_content::Profile::{Fo3, Fo4, Native, Sta2Classic};
        assert_eq!(look(Fo4, "craft", true), (Some(Look::Ready), Some(0.25)), "researched, short of energy: enabled with its fill");
        assert_eq!(look(Fo4, "starbase", true), (Some(Look::Ready), Some(0.25)), "a station takes the fill too");
        assert_eq!(look(Fo4, "craft", false).0, Some(Look::Locked), "not researched: greyed out");
        for profile in [Sta2Classic, Fo3] {
            assert_eq!(look(profile, "craft", true), (Some(Look::Ready), None), "{profile:?}: enabled, no fill");
            assert_eq!(look(profile, "craft", false).0, Some(Look::Locked), "{profile:?}: not researched");
        }
        assert_eq!(look(Native, "craft", true), (Some(Look::Locked), None), "Native: locked");
    }

    #[test]
    fn authored_names_survive_ticks_selection_and_snapshot_restore() {
        use sta_sim::{Sim, WorldSource};
        use sta_sim::setup::{GameSetup, GameOptions, PlayerSetup, Control};

        let odf = sta_odf::resolve("ship", &mut |_| Some(
            "classLabel = \"craft\"\nunitName = \"Construction Ship\"\nmaxHealth = 100\npossibleCraftNames =\n \"USS First\" \"USS Second\"\n \"USS Third\"".to_owned()
        )).unwrap();
        let def = sta_content::unit::unit_def("fx_constructor", &odf, None, &mut Vec::new());
        let db = Arc::new(ContentDb::builder().unit(def).build().unwrap());
        let setup = GameSetup {
            seed: 77,
            map: Arc::new(sta_content::MapDef::empty()),
            content: db.clone(),
            players: vec![PlayerSetup { id: ME, team: TeamId(1), race: "fx".into(), control: Control::Human }],
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup(&setup);
        let id = sim.spawn_def(db.key("fx_constructor").unwrap(), ME, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut f = HudFeed { view: sim.view(), player: ME, selected: vec![id], content: Some(db.clone()), ..Default::default() };
        let Info::Single(before) = info(&f) else { panic!("single selection") };
        assert_eq!(before.class, "Construction Ship");
        assert!(["USS First", "USS Second", "USS Third"].contains(&before.name.as_str()));
        let digest = sim.digest();
        for _ in 0..3 {
            f.selected.clear();
            assert_eq!(info(&f), Info::None);
            f.selected.push(id);
            let Info::Single(card) = info(&f) else { panic!("single selection") };
            assert_eq!(card.name, before.name);
        }
        assert_eq!(sim.digest(), digest, "displaying names must not consume sim RNG");
        sim.step(&[]);
        let saved = sim.snapshot();
        let mut restored = Sim::from_snapshot(&saved, Some(db)).unwrap();
        f.view = restored.view();
        let Info::Single(after) = info(&f) else { panic!("restored selection") };
        assert_eq!((after.name, after.class), (before.name.clone(), before.class));
        // Continuation from a save stays identical, including the gameplay RNG.
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
        f.view = restored.view();
        let Info::Single(after_tick) = info(&f) else { panic!("selection after tick") };
        assert_eq!(after_tick.name, before.name);
    }

    /// The info card's name and class and the mouseover strip's label read the type caption through the
    /// game's string table, as the tooltips do (#1590). Invented strings only.
    #[test]
    fn unit_names_the_hud_shows_are_localized() {
        let odf = sta_odf::resolve("ship", &mut |_| Some("classLabel = \"craft\"\nunitName = \"CAPTION_KEY\"\nmaxHealth = 100".to_owned())).unwrap();
        let def = sta_content::unit::unit_def("fx_keyed", &odf, None, &mut Vec::new());
        let db = ContentDb::builder().unit(def).build().unwrap();
        let unit = unit(&db, 1, "fx_keyed", 1, 80.0, None);
        let mut f = feed(db, vec![unit], &[1]);
        let Info::Single(raw) = info(&f) else { panic!("single selection") };
        assert_eq!((raw.name.as_str(), raw.class.as_str()), ("CAPTION_KEY", "CAPTION_KEY"));
        f.texts = Arc::new(sta_content::strings::StringTable::parse("\"CAPTION_KEY\", \"Beispielschiff\""));
        let Info::Single(card) = info(&f) else { panic!("single selection") };
        assert_eq!((card.name.as_str(), card.class.as_str()), ("Beispielschiff", "Beispielschiff"));
        let shown = f.view.unit(EntityId(1)).unwrap();
        assert_eq!(f.unit_label(shown), "Beispielschiff");
        assert_eq!(f.name(shown), "Beispielschiff");
    }

    /// The Armada II family's mouseover strip names a hero craft by its own name (script, map or
    /// drawn name; empty without one) and every other craft by its type caption, even a named one.
    /// STA64's own profile keeps the given name. Invented names only.
    #[test]
    fn the_mouseover_strip_names_only_heroes_by_their_own_name_in_the_armada_ii_family() {
        use sta_content::Profile;
        let def = |odf: &str, text: &str| {
            let resolved = sta_odf::resolve("ship", &mut |_| Some(text.to_owned())).unwrap();
            sta_content::unit::unit_def(odf, &resolved, None, &mut Vec::new())
        };
        let hero = "classLabel = \"craft\"\nunitName = \"Hero Caption\"\nisHero = 1\npossibleCraftNames = \"Drawn One\"\nmaxHealth = 100";
        let plain = "classLabel = \"craft\"\nunitName = \"Plain Caption\"\npossibleCraftNames = \"Drawn Two\"\nmaxHealth = 100";
        let nameless = "classLabel = \"craft\"\nunitName = \"Lone Caption\"\nisHero = 1\nmaxHealth = 100";
        for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = ContentDb::builder().profile(profile)
                .unit(def("fx_hero", hero)).unit(def("fx_plain", plain)).unit(def("fx_nameless", nameless))
                .build().unwrap();
            let units = vec![unit(&db, 1, "fx_hero", 1, 80.0, None), unit(&db, 2, "fx_plain", 1, 80.0, None),
                unit(&db, 3, "fx_nameless", 1, 80.0, None), unit(&db, 4, "fx_plain", 1, 80.0, None)];
            let mut f = feed(db, units, &[]);
            let drawn = sta_sim::craft_names::CraftName { row: 0, repeat: 0 };
            let view = Arc::make_mut(&mut f.view);
            view.craft_names = vec![(EntityId(1), drawn), (EntityId(2), drawn)];
            view.attrs.names = vec![(EntityId(4), "Script Name".into())];
            let label = |f: &HudFeed, id: u32| f.unit_label(f.view.unit(EntityId(id)).unwrap());
            let shown: Vec<String> = (1..=4).map(|id| label(&f, id)).collect();
            if profile.is_armada2() {
                assert_eq!(shown, ["Drawn One", "Plain Caption", "", "Plain Caption"], "{profile:?}");
                // A script name is a hero's own name too.
                Arc::make_mut(&mut f.view).attrs.names = vec![(EntityId(1), "Renamed Hero".into())];
                assert_eq!(label(&f, 1), "Renamed Hero", "{profile:?}");
            } else {
                assert_eq!(shown, ["Hero Caption", "Plain Caption", "Lone Caption", "Script Name"], "{profile:?}");
            }
        }
    }

    /// A name the map gave a unit shows on the selection card and the hover/tile name; a name a
    /// script set wins over it; both are shown as written (non-ASCII included, no panic) and a
    /// blank one is ignored. Invented names only.
    #[test]
    fn a_map_instance_name_is_preferred_to_the_caption_and_a_script_name_to_both() {
        use super::super::instance_names::InstanceNames;
        let db = sta_content::fake::db();
        let units = vec![unit(&db, 1, "fx_cruiser", 1, 80.0, None), unit(&db, 2, "fx_cruiser", 1, 80.0, None), unit(&db, 3, "fx_cruiser", 1, 80.0, None)];
        let mut f = feed(db, units, &[1]);
        let map = sta_bzn::Map {
            objects: ["Aurelia Test-7", "Ångström Ω-2 \u{1F680}", "   "]
                .iter()
                .enumerate()
                .map(|(i, n)| sta_bzn::MapObject { odf: "fx_cruiser".into(), label: format!("obj_{i}"), instance_name: (*n).into(), ..Default::default() })
                .collect(),
            ..Default::default()
        };
        f.names = InstanceNames::of(&map, [(EntityId(1), "obj_0"), (EntityId(2), "obj_1"), (EntityId(3), "obj_2")]);
        let one = |f: &HudFeed| match info(f) {
            Info::Single(c) => c.name,
            other => panic!("{other:?}"),
        };
        let u = |f: &HudFeed, id: u32| f.view.unit(EntityId(id)).unwrap().clone();
        assert_eq!(one(&f), "Aurelia Test-7");
        f.names.set_overrides(EntityId(1), None, Some("Captain Ada"), Some("NX-1"));
        let Info::Single(with_companions) = info(&f) else { panic!("selection with companions") };
        assert_eq!(with_companions.captain.as_deref(), Some("Captain Ada"));
        assert_eq!(with_companions.registry.as_deref(), Some("NX-1"));
        f.names.set_overrides(EntityId(1), None, Some(""), Some(""));
        let Info::Single(blank_companions) = info(&f) else { panic!("selection with blank companions") };
        assert_eq!(blank_companions.captain, None);
        assert_eq!(blank_companions.registry, None);
        assert_eq!(f.unit_label(&u(&f, 1)), "Aurelia Test-7");
        assert_eq!(f.name(&u(&f, 2)), "Ångström Ω-2 \u{1F680}");
        // A blank map name leaves the ODF caption.
        assert_eq!(f.name(&u(&f, 3)), f.def(&u(&f, 3)).map(|d| craft_names::identity(d, f.view.craft_name(EntityId(3))).name).unwrap());
        // A script-set name replaces the map's; an empty one does not hide it.
        Arc::make_mut(&mut f.view).attrs.names = vec![(EntityId(1), "Script Name".into()), (EntityId(2), "".into())];
        assert_eq!(one(&f), "Script Name");
        assert_eq!(f.unit_label(&u(&f, 1)), "Script Name");
        assert_eq!(f.name(&u(&f, 2)), "Ångström Ω-2 \u{1F680}");
        // The group tile uses the same name.
        f.selected = vec![EntityId(1), EntityId(2)];
        let Info::Group(tiles) = info(&f) else { panic!("group") };
        assert_eq!(tiles[0].name, "Script Name");
    }

    #[test]
    fn the_info_panel_picks_its_height() {
        let db = sta_content::fake::db();
        let units = vec![
            unit(&db, 1, "fx_cruiser", 1, 80.0, None),
            unit(&db, 2, "fx_yard", 1, 100.0, None),
            unit(&db, 3, "fx_station", 1, 10.0, Some(0.4)),
            unit(&db, 4, "fx_cruiser", 2, 100.0, None),
        ];
        let f = |sel: &[u32]| info(&feed(sta_content::fake::db(), units.clone(), sel));
        assert_eq!(f(&[]), Info::None);
        assert_eq!(f(&[]).height(), None);
        let one = f(&[1]);
        assert_eq!(one.height(), Some(InfoHeight::Low));
        let Info::Single(s) = one else { panic!() };
        assert_eq!((s.name.as_str(), s.class.as_str(), s.own, s.hull_now, s.hull_max), ("fx_cruiser", "craft", true, 80, 100));
        assert_eq!((s.hull, s.shield), (0.8, Some(0.5)));
        // A yard has a build list: the middle height.
        assert_eq!(f(&[2]).height(), Some(InfoHeight::Middle));
        // A station still welding is no builder yet, and shows its progress.
        let Info::Single(s) = f(&[3]) else { panic!() };
        assert_eq!((s.builder, s.progress), (false, Some(0.4)));
        // An inspected enemy gets a card, not marked as ours.
        let Info::Single(s) = f(&[4]) else { panic!() };
        assert!(!s.own);
        // Several: a group, in selection order; the dead are left out.
        let Info::Group(t) = f(&[2, 1, 99]) else { panic!() };
        assert_eq!(t.iter().map(|t| t.id.0).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(f(&[1, 2]).height(), Some(InfoHeight::High));
    }

    #[test]
    fn stock_builder_card_tracks_in_place_production() {
        use sta_sim::command::BuildQueueId;
        use sta_sim::production::view::ProductionJobView;

        let product = UnitDef::new("ship", "craft");
        let mut rig = UnitDef::new("rig", "constructionrig");
        rig.build.list = vec![sta_content::DefRef::new("yard")];
        let mut yard = UnitDef::new("yard", "shipyard");
        yard.build.list = vec![sta_content::DefRef::new("ship")];
        let empty_yard = UnitDef::new("empty_yard", "shipyard");
        let db = ContentDb::builder().unit(product).unit(rig).unit(yard).unit(empty_yard).build().unwrap();
        let units = vec![
            unit(&db, 1, "rig", 1, 100.0, None),
            unit(&db, 2, "yard", 1, 100.0, None),
            unit(&db, 3, "empty_yard", 1, 100.0, None),
            unit(&db, 4, "yard", 1, 50.0, Some(0.5)),
        ];
        let ship = db.key("ship").unwrap();
        let mut feed = feed(db, units, &[1]);
        let queued = |feed: &mut HudFeed, id| {
            feed.selected = vec![EntityId(id)];
            let Info::Single(card) = info(feed) else { panic!("single selection") };
            card.has_build_queue
        };
        assert!(!queued(&mut feed, 1), "a construction menu places a site");
        assert!(queued(&mut feed, 2), "an idle producer has a build queue");
        assert!(!queued(&mut feed, 3), "a yard class alone does not offer a queue");
        assert!(!queued(&mut feed, 4), "an unfinished producer cannot queue");

        feed.production.push(ProductionView {
            builder: EntityId(1),
            jobs: vec![ProductionJobView {
                queue_id: None,
                def: ship,
                progress: Fixed::ZERO,
                paid: true,
                started: true,
            }],
            site: None,
            portal: None,
            research: None,
            officer_upgrades: None,
        });
        assert!(!queued(&mut feed, 1), "a construction preview is not a queue entry");
        feed.production[0].builder = EntityId(3);
        feed.production[0].jobs[0].queue_id = Some(BuildQueueId(1));
        assert!(queued(&mut feed, 3), "a real job can come from outside the build menu");
    }

    #[test]
    fn the_top_page_offers_the_ui02_orders() {
        let db = sta_content::fake::db();
        let units = vec![
            unit(&db, 1, "fx_cruiser", 1, 100.0, None),
            unit(&db, 2, "fx_yard", 1, 100.0, None),
            unit(&db, 4, "fx_cruiser", 2, 100.0, None),
        ];
        let f = feed(db, units, &[1]);
        let g = grid(&f, Page::Top);
        assert_eq!(
            g.iter().map(|b| b.cell).collect::<Vec<_>>(),
            [1, 2, 3, 6, 7, 13],
            "mobile armed craft (1: Repair, SIM-40; 13: Decommission, SIM-45)"
        );
        let stop = g.iter().find(|b| b.act == Act::Stop).unwrap();
        assert_eq!(
            command(&f, &stop.act),
            Some((
                CommandKind::Order(Order::Stop {
                    units: vec![EntityId(1)]
                }),
                vec![EntityId(1)]
            ))
        );
        assert!(g.iter().any(|b| b.act == Act::OpenFormations));
        assert!(!g.iter().any(|b| matches!(b.act, Act::Formation(_))));
        let formations = grid(&f, Page::Formations);
        let wedge = formations
            .iter()
            .find(|b| b.act == Act::Formation(FORM_WEDGE))
            .unwrap();
        assert!(wedge.sprite_names.is_empty());
        assert!(!wedge.keep_label);
        assert!(matches!(
            command(&f, &wedge.act),
            Some((
                CommandKind::Order(Order::Formation {
                    kind: FORM_WEDGE,
                    ..
                }),
                _
            ))
        ));
        // A builder adds the opener in the top left.
        let g = grid(
            &feed(
                sta_content::fake::db(),
                vec![unit(&sta_content::fake::db(), 2, "fx_yard", 1, 100.0, None)],
                &[2],
            ),
            Page::Top,
        );
        assert_eq!((g[0].cell, &g[0].act), (0, &Act::OpenBuild));
        assert!(g.iter().any(|b| b.act == Act::Target(TargetMode::Rally)));
        assert!(g.iter().any(|b| b.cell == 6 && b.act == Act::Stop));
        assert!(!g
            .iter()
            .any(|b| matches!(&b.act, Act::Formation(_) | Act::Target(TargetMode::Move))));
        // An enemy or nothing: no orders.
        let db = sta_content::fake::db();
        assert!(
            grid(
                &feed(
                    sta_content::fake::db(),
                    vec![unit(&db, 4, "fx_cruiser", 2, 100.0, None)],
                    &[4]
                ),
                Page::Top
            )
            .is_empty()
        );
        assert!(grid(&feed(sta_content::fake::db(), Vec::new(), &[]), Page::Top).is_empty());
    }

    #[test]
    fn authored_research_menu_uses_research_sprite_and_keeps_build_routing() {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_station" {
                unit.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some("research = 1".into())).unwrap());
            }
            db = db.unit(unit);
        }
        let mut planet = UnitDef::new("fx_planet", "planet");
        planet.build.list = vec![DefRef::new("fx_cruiser")];
        planet.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some("research = 1".into())).unwrap());
        db = db.unit(planet);
        let db = db.build().unwrap();
        for (odf, expected_label, expected_sprite) in [
            ("fx_station", "RESEARCH", "b_research"),
            ("fx_planet", "RESEARCH", "b_research"),
            ("fx_yard", "BUILD", "b_build"),
        ] {
            let f = feed(db.clone(), vec![unit(&db, 2, odf, 1, 100.0, None)], &[2]);
            let opener = grid(&f, Page::Top).into_iter().find(|b| b.act == Act::OpenBuild).unwrap();
            assert_eq!(opener.label, expected_label, "{odf}");
            assert_eq!(opener.tip, if expected_label == "RESEARCH" { "Research menu" } else { "Build" }, "{odf}");
            assert_eq!(opener.sprite_names, [expected_sprite], "{odf}");
            if expected_label == "RESEARCH" {
                let strings = crate::ui::i18n::Strings::from_game("english", r#""GUI_CP_RESEARCH_TOOLTIP", "Native short", "GUI_CP_RESEARCH_VTOOLTIP", "Native verbose","#);
                assert_eq!(strings.tooltip_text(&opener.tip), "Native short");
                assert_eq!(strings.tooltip_text(opener.verbose.as_deref().unwrap()), "Native verbose");
            }
            assert!(grid(&f, Page::Build).iter().any(|b| matches!(b.act, Act::Build { .. })), "{odf}");
        }
    }

    #[test]
    fn capability_grid_filters_static_mixed_disabled_and_stale_selection() {
        let db = sta_content::fake::db();
        let units = vec![
            unit(&db, 1, "fx_station", 1, 100.0, None),
            unit(&db, 2, "fx_yard", 1, 100.0, None),
            unit(&db, 3, "fx_miner", 1, 100.0, None),
            unit(&db, 4, "fx_cruiser", 1, 100.0, None),
        ];
        let f = feed(db, units, &[1]);
        let station = grid(&f, Page::Top);
        assert!(station.iter().any(|b| b.act == Act::OpenBuild));
        assert!(
            station
                .iter()
                .any(|b| b.act == Act::Target(TargetMode::Rally))
        );
        assert!(
            station
                .iter()
                .any(|b| b.act == Act::Target(TargetMode::Attack))
        );
        assert!(station.iter().any(|b| b.cell == 6 && b.act == Act::Stop));
        assert!(matches!(
            command(&f, &Act::Stop),
            Some((CommandKind::Order(Order::Stop { .. }), _))
        ));
        assert!(!station.iter().any(|b| matches!(
            &b.act,
            Act::Formation(_) | Act::Target(TargetMode::Move)
        )));
        let mut f = f;
        f.selected = vec![EntityId(3)];
        assert!(
            grid(&f, Page::Top)
                .iter()
                .any(|b| b.act == Act::Target(TargetMode::Mine))
        );
        assert_eq!(grid(&f, Page::Top).iter().find(|b| b.act == Act::Target(TargetMode::Mine)).unwrap().sprite_names, ["b_harvest"]);
        f.selected = vec![EntityId(3), EntityId(4)];
        // Mine shows when any selected unit can mine; the order goes to the miners only.
        assert!(
            grid(&f, Page::Top)
                .iter()
                .any(|b| b.act == Act::Target(TargetMode::Mine))
        );
        assert!(
            grid(&f, Page::Top)
                .iter()
                .any(|b| b.act == Act::Target(TargetMode::Move))
        );
        f.selected = vec![EntityId(1), EntityId(2)];
        // Build is on only for exactly one selected unit (read from the executable, static): two builders give none.
        assert!(!grid(&f, Page::Top).iter().any(|b| b.act == Act::OpenBuild));
        assert!(grid(&f, Page::Top).iter().any(|b| b.act == Act::Stop));
        f.selected = vec![EntityId(2), EntityId(4)];
        assert!(!grid(&f, Page::Top).iter().any(|b| b.act == Act::OpenBuild));
        assert_eq!(command(&f, &Act::OpenBuild), None);
        f.selected = vec![EntityId(4)];
        Arc::make_mut(&mut f.view).units[3].flags =
            UnitFlags::SELECTABLE.with(UnitFlags::ENGINES_OFF, true);
        assert!(grid(&f, Page::Top).iter().any(|b| b.cell == 6 && b.act == Act::Stop));
        assert!(matches!(
            command(&f, &Act::Stop),
            Some((CommandKind::Order(Order::Stop { .. }), _))
        ));
        assert!(!grid(&f, Page::Top).iter().any(|b| matches!(
            &b.act,
            Act::Formation(_) | Act::Target(TargetMode::Move)
        )));
        f.selected = vec![EntityId(999)];
        assert!(grid(&f, Page::Top).is_empty());
        assert_eq!(command(&f, &Act::Stop), None);
    }

    #[test]
    fn stop_uses_live_craft_and_station_kind_independent_of_movement() {
        let db = sta_content::fake::db();
        let mut craft = unit(&db, 1, "fx_cruiser", 1, 100.0, None);
        craft.flags = craft.flags.with(UnitFlags::ENGINES_OFF, true);
        let station = unit(&db, 2, "fx_station", 1, 100.0, Some(0.5));
        let resource = unit(&db, 3, "fx_moon", 1, 100.0, None);
        let mut missing_def = unit(&db, 4, "fx_cruiser", 1, 100.0, None);
        missing_def.def = ContentKey::NONE;
        let mut dying = unit(&db, 5, "fx_cruiser", 1, 100.0, None);
        dying.flags = dying.flags.with(UnitFlags::DYING, true);
        let foreign = unit(&db, 6, "fx_cruiser", 2, 100.0, None);
        let mut f = feed(
            db,
            vec![craft, station, resource, missing_def, dying, foreign],
            &[1, 2],
        );
        let caps = commands::shared(&f);
        assert!(caps.stop);
        assert!(!caps.move_order);
        assert!(grid(&f, Page::Top)
            .iter()
            .any(|b| b.cell == 6 && b.act == Act::Stop));
        assert_eq!(
            command(&f, &Act::Stop),
            Some((
                CommandKind::Order(Order::Stop {
                    units: vec![EntityId(1), EntityId(2)]
                }),
                vec![EntityId(1), EntityId(2)]
            ))
        );

        for id in [3, 4, 5, 6, 999] {
            f.selected = vec![EntityId(id)];
            assert!(!commands::shared(&f).stop, "{id} must not gain Stop");
            assert!(!grid(&f, Page::Top).iter().any(|b| b.act == Act::Stop));
            assert_eq!(command(&f, &Act::Stop), None);
        }
        f.selected = vec![EntityId(1), EntityId(3)];
        assert!(
            !commands::shared(&f).stop,
            "the shared command needs every owned unit"
        );
        assert_eq!(command(&f, &Act::Stop), None);
    }

    #[test]
    fn a_hotkey_label_names_a_function_key_letter_or_digit() {
        use bevy::input::keyboard::KeyCode::*;
        assert_eq!(hotkey_of_label("HOTKEY_F1"), Some(F1));
        assert_eq!(hotkey_of_label("HOTKEY_F12"), Some(F12));
        assert_eq!(hotkey_of_label("HOTKEY_U"), Some(KeyU));
        assert_eq!(hotkey_of_label("HOTKEY_7"), Some(Digit7));
        assert_eq!(hotkey_of_label("HOTKEY_F13"), None);
        assert_eq!(hotkey_of_label("HOTKEY_F0"), None);
        assert_eq!(hotkey_of_label("HOTKEY_~"), None);
        assert_eq!(hotkey_of_label("F1"), None);
    }

    #[test]
    fn a_build_hotkey_picks_the_ready_item_it_is_labelled_for() {
        use bevy::input::keyboard::KeyCode::*;
        let items = [(Look::Ready, Some("HOTKEY_F1")), (Look::Locked, Some("HOTKEY_F2")), (Look::Ready, None), (Look::Poor, Some("HOTKEY_F3"))];
        assert_eq!(build_item_for_key(items, |k| k == F1), Some(0));
        assert_eq!(build_item_for_key(items, |k| k == F2), None, "a locked item takes no key");
        assert_eq!(build_item_for_key(items, |k| k == F3), Some(3));
        assert_eq!(build_item_for_key(items, |k| k == F4), None);
    }

    #[test]
    fn multi_yard_build_routes_a_single_normal_order_and_leaves_other_selections_alone() {
        use super::super::yard_routing::route;
        use sta_sim::command::BuildQueueId;
        use sta_sim::production::view::ProductionJobView;

        let db = sta_content::fake::db();
        let units = vec![
            unit(&db, 1, "fx_yard", 1, 100.0, None),
            unit(&db, 2, "fx_yard", 1, 100.0, None),
            unit(&db, 3, "fx_yard", 1, 100.0, None),
            unit(&db, 4, "fx_yard", 2, 100.0, None),
            unit(&db, 5, "fx_yard", 1, 50.0, Some(0.5)),
            unit(&db, 6, "fx_cruiser", 1, 100.0, None),
        ];
        let what = db.key("fx_cruiser").unwrap();
        let original = db.hash();
        let rules = db.rules().clone().with_a2fo_yard_routing(true);
        let mut f = feed(db.clone().with_rules(rules), units, &[2, 3, 1]);
        assert_eq!(f.content.as_ref().unwrap().hash(), original);
        assert!(super::super::commands::shared(&f).build);
        let build = &grid(&f, Page::Build)[0].act;
        let cancel = Act::Cancel(EntityId(2));
        let mut pending = Vec::new();
        let mut last = None;
        for expected in [2, 3, 1, 2, 3] {
            let mut order = command(&f, build).unwrap();
            route(&f, build, &pending, &mut last, &mut order);
            let id = EntityId(expected);
            assert_eq!(order, (CommandKind::Order(Order::Build { builder: id, what, at: None }), vec![id]));
            pending.push(order.0);
        }
        let mut stop = command(&f, &cancel).unwrap();
        route(&f, &cancel, &pending, &mut last, &mut stop);
        assert_eq!(stop.1, vec![EntityId(2)], "first longest wins a tie");
        assert_eq!(last, Some(EntityId(3)));
        f.production.push(ProductionView {
            builder: EntityId(1),
            jobs: vec![ProductionJobView {
                queue_id: Some(BuildQueueId(7)), def: what, progress: Fixed::ZERO, paid: false, started: false,
            }],
            site: None, portal: None, research: None, officer_upgrades: None,
        });
        route(&f, &cancel, &[], &mut last, &mut stop);
        assert_eq!(stop, (CommandKind::Order(Order::Stop { units: vec![EntityId(1)] }), vec![EntityId(1)]));
        let mut order = command(&f, build).unwrap();
        route(&f, build, &[], &mut last, &mut order);
        assert_eq!(order.1, vec![EntityId(2)], "skip the longer live queue");
        let single = command(&f, build).unwrap();
        for ids in [vec![2], vec![2, 2], vec![2, 4], vec![2, 5], vec![2, 6], vec![2, 9]] {
            f.selected = ids.into_iter().map(EntityId).collect();
            let mut order = single.clone();
            route(&f, build, &[], &mut last, &mut order);
            assert_eq!(order, single);
        }
        f.selected = vec![EntityId(2), EntityId(3)];
        f.content = Some(Arc::new(db));
        let mut order = single.clone();
        route(&f, build, &[], &mut last, &mut order);
        assert_eq!(order, single, "module off");
    }

    #[test]
    fn the_build_page_is_the_builders_list_without_a_tree() {
        let db = sta_content::fake::db();
        let f = feed(sta_content::fake::db(), vec![unit(&db, 2, "fx_yard", 1, 100.0, None)], &[2]);
        let g = grid(&f, Page::Build);
        // Two items, cancel on T, back on G.
        assert_eq!(g.iter().map(|b| (b.cell, b.label.as_str())).collect::<Vec<_>>(), [(0, "FX_CRUISER"), (1, "FX_FRIGATE"), (4, "CANCEL"), (9, "BACK")]);
        let cruiser = &g[0];
        assert_eq!(cruiser.look, Look::Ready);
        let what = f.content.as_ref().unwrap().key("fx_cruiser").unwrap();
        assert_eq!(
            command(&f, &cruiser.act),
            Some((CommandKind::Order(Order::Build { builder: EntityId(2), what, at: None }), vec![EntityId(2)]))
        );
        // Cancel stops the yard (SIM-08 drops its queue).
        assert_eq!(command(&f, &g[2].act).unwrap().0, CommandKind::Order(Order::Stop { units: vec![EntityId(2)] }));
        assert_eq!(command(&f, &Act::Back), None);
        // A yard builds in place: no site.
        assert!(matches!(cruiser.act, Act::Build { site: false, .. }));
    }

    /// The fake content with the yard and station given a positive speed (authored data),
    /// plus an authored construction rig.
    fn moving_stations_db() -> ContentDb {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if matches!(unit.odf.as_str(), "fx_yard" | "fx_station") {
                unit.movement.max_speed = Fixed::from_int(20);
            }
            db = db.unit(unit);
        }
        let mut rig = UnitDef::new("fx_rig", "constructionrig");
        rig.movement.max_speed = Fixed::from_int(20);
        rig.build.list = vec![sta_content::DefRef::new("fx_station")];
        db.unit(rig).build().unwrap()
    }

    #[test]
    fn a_producer_station_with_a_physics_speed_queues_its_ships_in_place() {
        let db = moving_stations_db();
        for odf in ["fx_yard", "fx_station"] {
            let item = if odf == "fx_yard" { "fx_cruiser" } else { "fx_miner" };
            let f = feed(moving_stations_db(), vec![unit(&db, 2, odf, 1, 100.0, None)], &[2]);
            let what = f.content.as_ref().unwrap().key(item).unwrap();
            let button = grid(&f, Page::Build).into_iter().find(|b| matches!(b.act, Act::Build { .. })).unwrap();
            assert!(matches!(button.act, Act::Build { site: false, .. }), "{odf} must not arm a placement");
            assert_eq!(
                command(&f, &button.act),
                Some((CommandKind::Order(Order::Build { builder: EntityId(2), what, at: None }), vec![EntityId(2)]))
            );
            // The rally point stays offered on the top page.
            assert!(commands::shared(&f).rally, "{odf}");
            assert!(grid(&f, Page::Top).iter().any(|b| matches!(b.act, Act::Target(TargetMode::Rally))));
        }
    }

    #[test]
    fn a_construction_rig_still_arms_a_placement_for_its_stations() {
        let db = moving_stations_db();
        let f = feed(moving_stations_db(), vec![unit(&db, 3, "fx_rig", 1, 100.0, None)], &[3]);
        let button = grid(&f, Page::Build).into_iter().find(|b| matches!(b.act, Act::Build { .. })).unwrap();
        assert!(matches!(button.act, Act::Build { site: true, .. }));
        // A site press sends no order until the map is clicked.
        assert_eq!(command(&f, &button.act), None);
        assert!(!commands::shared(&f).rally);
    }

    /// Install-gated (`STA64_TEST_INSTALL`, optional `STA64_TEST_MOD`; skipped when unset), read
    /// from data: whatever the install, a builder whose list holds only craft queues in place and a
    /// builder whose list holds only stations places them on the map, judged by the listed items'
    /// kinds, not by class labels or speed.
    #[test]
    fn installed_builders_split_by_what_they_build() {
        let Some(found) = crate::testsupport::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let active = found.active_mod.clone();
        let Ok(vfs) = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), active.as_deref()) else { return };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let Ok((db, _)) = ContentDb::load(&vfs, &index) else { return };
        let (mut queues, mut places) = (0, 0);
        for u in db.units().filter(|u| !u.build.list.is_empty() && !u.is_evolver()) {
            let kinds: Vec<EntityKind> = u.build.list.iter().filter_map(|r| db.unit(r.key)).map(EntityKind::of_def).collect();
            let crafts = kinds.contains(&EntityKind::Craft);
            let stations = kinds.contains(&EntityKind::Station);
            if crafts && !stations {
                assert!(u.build.list.iter().filter_map(|item| db.unit(item.key)).all(|product| !EntityKind::build_requires_site(u, product)), "{}: builds only craft, must queue in place", u.odf);
                queues += 1;
            } else if stations && !crafts && EntityKind::of_def(u) == EntityKind::Craft {
                assert!(u.build.list.iter().filter_map(|item| db.unit(item.key)).all(|product| EntityKind::build_requires_site(u, product)), "{}: a craft that builds only stations places them", u.odf);
                places += 1;
            }
        }
        assert!(queues > 0 && places > 0, "the install has queueing builders ({queues}) and placing builders ({places})");
    }

    #[test]
    fn installed_roots_build_tooltips_show_the_queue_duration() {
        use crate::ui::hud::stock::tooltip_text::{build_short, build_verbose};

        let Some(found) = crate::testsupport::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
        let vfs = sta_vfs::Vfs::mount_install(&found.root, found.active_mod.as_deref()).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        if !db.rules().a2fo_build_tooltips() {
            return;
        }
        let (builder, product) = db.units().find_map(|builder| {
            let product = builder.build.list.iter().filter_map(|item| db.unit(item.key))
                .find(|unit| unit.build.ticks > 0 && unit.build.cost.iter().any(|&cost| cost > Fixed::ZERO))?;
            Some((builder, product))
        }).expect("mounted build item with cost and time");
        let row = unit(&db, 2, &builder.odf, ME.0, 100.0, None);
        let product_key = product.key;
        let seconds = (product.build.ticks as f64 / f64::from(sta_core::TICK_HZ)).round() as u32;
        let feed = feed(db, vec![row], &[2]);
        let parts = build_tip_parts(&feed, product_key, &[]).unwrap();
        let lookup = |key: &str| key.to_owned();
        assert_eq!(parts.build_seconds, Some(seconds));
        assert!(build_short(&parts, &lookup).contains(&format!("/{seconds} \u{160}")));
        let unit = if seconds == 1 { "second" } else { "seconds" };
        assert!(build_verbose(&parts, &lookup).contains(&format!("/{seconds} {unit}")));
    }

    /// Invented build items for the Roots build-tooltip modes, loaded for `profile` under `header`.
    fn tooltip_feed(profile: sta_content::Profile, header: &str, factor: Option<f32>) -> HudFeed {
        let files = [
            ("cruiser", "classLabel = \"wingman\"\nship = 1\nbuildTime = 20.9\nofficerCost = 25\ndilithiumCost = 100\n"),
            ("outpost", "classLabel = \"starbase\"\nbuildTime = 20.9\nofficerCost = 3\n"),
            ("quick", "classLabel = \"wingman\"\nship = 1\nbuildTime = 0.1\n"),
            ("instant", "classLabel = \"wingman\"\nship = 1\nbuildTime = 0\n"),
            ("rebate", "classLabel = \"wingman\"\nship = 1\ndilithiumCost = 10\n"),
        ];
        let stems: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &stems, &mut |file, layer| {
            let name = file.trim_end_matches(".odf");
            files.iter().find(|(stem, _)| layer == 0 && *stem == name).map(|(_, text)| (*text).to_owned())
        }).unwrap();
        let db = db.with_rules(sta_content::Rules::from_header(header).0);
        let mut feed = HudFeed { content: Some(Arc::new(db)), ..Default::default() };
        Arc::make_mut(&mut feed.view).attrs.build_time_factor = factor;
        feed
    }

    fn tip(feed: &HudFeed, name: &str) -> crate::ui::hud::stock::tooltip_text::BuildTipParts {
        build_tip_parts(feed, feed.content.as_deref().unwrap().key(name).unwrap(), &[]).unwrap()
    }

    /// Roots mode 2: the officer entry is the officer cost times the setup modifier, truncated, for any
    /// class; still listed only when the officer cost is above zero.
    #[test]
    fn roots_officer_entry_scales_with_build_time_slider() {
        use crate::ui::hud::stock::tooltip_text::{build_short, build_verbose};
        let feed = tooltip_feed(sta_content::Profile::Fo4, "int cfgBUILDTIME_TOOLTIP = 2;\n", Some(0.5));
        let look = |key: &str| key.to_owned();
        let cruiser = tip(&feed, "cruiser");
        assert_eq!(cruiser.cost.last().unwrap().amount, 12.0, "25 x 0.5 = 12.5, truncated");
        assert!(build_short(&cruiser, &look).contains("12 o"), "{}", build_short(&cruiser, &look));
        assert!(build_verbose(&cruiser, &look).contains("12 officers"));
        assert_eq!(tip(&feed, "outpost").cost.last().unwrap().amount, 1.0, "a station too: 3 x 0.5, truncated");
        assert!(!build_verbose(&tip(&feed, "quick"), &look).contains("officers"), "no officer cost: no entry");
        let default = tooltip_feed(sta_content::Profile::Fo4, "int cfgBUILDTIME_TOOLTIP = 2;\n", None);
        assert_eq!(tip(&default, "cruiser").cost.last().unwrap().amount, 25.0, "the default modifier is one");
    }

    /// Roots mode 1: a build-time entry with the user's scaled build time, truncated; short form when the
    /// time is not zero, verbose form when it is not below the threshold.
    #[test]
    fn roots_build_time_entry_shows_scaled_seconds() {
        use crate::ui::hud::stock::tooltip_text::{build_short, build_verbose};
        let feed = tooltip_feed(sta_content::Profile::Fo4, "int cfgBUILDTIME_TOOLTIP = 1;\n", Some(0.5));
        let look = |key: &str| key.to_owned();
        let entry = |name: &str| tip(&feed, name).cost.into_iter().find(|c| c.key == ROOTS_BUILD_TIME_KEY);
        assert_eq!(entry("cruiser").unwrap().amount, 10.0, "a ship scales: 20.9 x 0.5, truncated");
        assert_eq!(entry("outpost").unwrap().amount, 20.0, "a station does not scale");
        assert_eq!(tip(&feed, "cruiser").cost.iter().find(|c| c.fallback == "officers").unwrap().amount, 25.0, "officers unscaled in mode 1");
        let cruiser = tip(&feed, "cruiser");
        assert!(build_verbose(&cruiser, &look).contains("10 build time"), "{}", build_verbose(&cruiser, &look));
        assert!(build_short(&cruiser, &look).contains("10 b"));
        let quick = tip(&feed, "quick");
        assert!(build_short(&quick, &look).contains("0 b"), "short form: any time but zero");
        assert!(!build_verbose(&quick, &look).contains("build time"), "verbose form: not below the threshold only");
        let instant = tip(&feed, "instant");
        assert!(!build_short(&instant, &look).contains("build time") && !build_short(&instant, &look).contains(" b "), "zero: no entry");
    }

    #[test]
    fn roots_mode_zero_adds_nothing() {
        for header in ["", "int cfgBUILDTIME_TOOLTIP = 0;\n", "int cfgFREIGHTERS_PER_NEBULA = 2;\n"] {
            let feed = tooltip_feed(sta_content::Profile::Fo4, header, Some(0.5));
            let cruiser = tip(&feed, "cruiser");
            assert!(cruiser.cost.iter().all(|c| c.key != ROOTS_BUILD_TIME_KEY), "{header:?}");
            assert_eq!(cruiser.cost.last().unwrap().amount, 25.0, "{header:?}");
        }
    }

    /// Roots lists the five costs before the officers when they are not zero; every other engine above zero only.
    /// (STA64's loader reads costs at zero or above, so a negative cost reaches the tooltip only from parts built
    /// in code.)
    #[test]
    fn roots_negative_cost_is_listed() {
        use crate::ui::hud::stock::tooltip_text::{build_verbose, Shown};
        let look = |key: &str| key.to_owned();
        let gates = |profile| tip(&tooltip_feed(profile, "", None), "rebate").cost.iter().map(|c| c.shown).collect::<Vec<_>>();
        let roots = gates(sta_content::Profile::Fo4);
        assert_eq!(roots[..5], [Shown::NonZero; 5]);
        assert!(matches!(roots[5], Shown::Forms { short: false, verbose: false }), "no officer cost: not listed");
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4] {
            assert_eq!(gates(profile)[..5], [Shown::AboveZero; 5], "{profile:?}");
        }
        let mut parts = tip(&tooltip_feed(sta_content::Profile::Fo4, "", None), "rebate");
        parts.cost[0].amount = -50.0;
        assert!(build_verbose(&parts, &look).contains("-50 "), "{}", build_verbose(&parts, &look));
        parts.cost[0].shown = Shown::AboveZero;
        assert!(!build_verbose(&parts, &look).contains("-50"));
    }

    /// The mode entry has no reader outside Roots: the other profiles' tooltips stay as they were.
    #[test]
    fn other_profiles_ignore_the_build_tooltip_mode() {
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4] {
            for header in ["int cfgBUILDTIME_TOOLTIP = 1;\n", "int cfgBUILDTIME_TOOLTIP = 2;\n"] {
                let cruiser = tip(&tooltip_feed(profile, header, Some(0.5)), "cruiser");
                assert!(cruiser.cost.iter().all(|c| c.key != ROOTS_BUILD_TIME_KEY), "{profile:?}");
                assert_eq!(cruiser.cost.last().unwrap().amount, 25.0, "{profile:?}");
            }
        }
    }

    #[test]
    fn the_build_tooltips_officer_word_is_the_players_race_key_not_the_builders() {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4).features(fake.features().clone());
        for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.build.officers = Fixed::from_int(2); }
            b = b.unit(unit);
        }
        let db = b.build().unwrap().with_race_officer_text(vec![
            ("playerrace".into(), sta_content::RaceOfficerText { res: Some("K_PLAYER".into()), ..Default::default() }),
            ("fx".into(), sta_content::RaceOfficerText { res: Some("K_BUILDER".into()), ..Default::default() }),
        ]);
        let key = db.key("fx_cruiser").unwrap();
        let mut f = HudFeed { content: Some(Arc::new(db)), player: PlayerId(1), ..Default::default() };
        let officers_key = |f: &HudFeed| build_tip_parts(f, key, &[]).unwrap().cost.last().unwrap().key.to_string();
        assert_eq!(officers_key(&f), "GUI_CP_OFFICERS_RES", "no seat race: the default key");
        Arc::make_mut(&mut f.view).attrs.seats.push(sta_sim::attrs::SeatView { player: PlayerId(1), race: Some("PlayerRace".into()), ..Default::default() });
        assert_eq!(officers_key(&f), "K_PLAYER");
        // Roots: the same race decides which name the biomatter cost goes by.
        let names_biomatter = |f: &HudFeed, word: &str| build_tip_parts(f, key, &[]).unwrap().cost.iter().any(|part| part.key == word);
        assert!(names_biomatter(&f, "GUI_CP_BIOMATTER_RES") && !names_biomatter(&f, "GUI_CP_BIOMA_ALT_RES"));
        f.content = Some(Arc::new(f.content.as_deref().unwrap().clone().with_alternative_biomatter(vec!["playerrace".into()])));
        assert!(names_biomatter(&f, "GUI_CP_BIOMA_ALT_RES") && !names_biomatter(&f, "GUI_CP_BIOMATTER_RES"));
    }

    #[test]
    fn compatibility_mods_keep_their_host_presentation_keys() {
        use sta_content::{Overrides, Profile};
        let files = [
            ("sample", "classLabel=craft\nunitName=Sample\nhotkeyLabel=HOTKEY_K\n"),
            ("emitter", "classLabel=cannon\nwpnName=Emitter\nordName=pulse\nanimateOwner=1\n"),
            ("pulse", "classLabel=phaser\nflareRadiusMultiplier=2.75\n"),
        ];
        let stems = files.map(|(name, _)| name.to_owned());
        let mut overrides = Overrides::default();
        overrides.insert("a1_compat", true);
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let (db, _) = sta_content::odf::load_with(profile, &overrides, &stems, &mut |name, version| {
                files.iter().find(|(stem, _)| *stem == name.trim_end_matches(".odf") && version == 0)
                    .map(|(_, data)| (*data).to_owned())
            }).unwrap();
            assert!(db.features().a1_compat);
            let craft = db.unit(db.key("sample").unwrap()).unwrap();
            let emitter = db.weapon(db.key("emitter").unwrap()).unwrap();
            assert_eq!(hotkey_label(&db, craft), Some("HOTKEY_K"), "{profile:?}");
            assert!(crate::render::anim::owner_animates(emitter, db.profile()), "{profile:?}");
            assert_eq!(emitter.look.flare.as_ref().unwrap().radius_multiplier, 2.75, "{profile:?}");
        }
    }

    #[test]
    fn armada_one_reads_no_build_item_hotkey_label() {
        let fake = sta_content::fake::db();
        let hotkey = |profile| {
            let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
            for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
            for unit in fake.units() {
                let mut unit = unit.clone();
                if unit.odf == "fx_cruiser" {
                    unit.raw = Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some("hotkeyLabel = \"HOTKEY_Q\"\n".to_owned())).unwrap());
                }
                b = b.unit(unit);
            }
            let db = b.build().unwrap();
            let key = db.key("fx_cruiser").unwrap();
            let def = db.unit(key).unwrap().clone();
            let label = hotkey_label(&db, &def).map(str::to_owned);
            let f = HudFeed { content: Some(Arc::new(db)), player: PlayerId(1), ..Default::default() };
            (build_tip_parts(&f, key, &[]).unwrap().hotkey, label)
        };
        let some = Some("HOTKEY_Q".to_owned());
        assert_eq!(hotkey(sta_content::Profile::Sta2Classic), (some.clone(), some));
        // Armada I has no such key: no tooltip hotkey and no build hotkey.
        assert_eq!(hotkey(sta_content::Profile::Sta1Classic), (None, None));
    }

    #[test]
    fn a_build_items_verbose_text_is_its_verbose_tooltip_key_only() {
        let fake = sta_content::fake::db();
        let with = |odf: &'static str| {
            let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
            for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
            for unit in fake.units() {
                let mut unit = unit.clone();
                if unit.odf == "fx_cruiser" {
                    unit.raw = Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some(odf.to_owned())).unwrap());
                }
                b = b.unit(unit);
            }
            let db = b.build().unwrap();
            let key = db.key("fx_cruiser").unwrap();
            let f = HudFeed { content: Some(Arc::new(db)), player: PlayerId(1), ..Default::default() };
            build_tip_parts(&f, key, &[]).unwrap().verbose
        };
        // `verbose` is a command definition's key: a unit class never reads it.
        assert_eq!(with("tooltip = \"Hull\"\nverbose = \"Command text\"\n"), None);
        assert_eq!(with("verboseTooltip = \"Unit text\"\nverbose = \"Command text\"\n").as_deref(), Some("Unit text"));
    }

    #[test]
    fn grid_sprite_metadata_preserves_actions_and_build_order() {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.model = "fed_excelsior".into(); }
            db = db.unit(unit);
        }
        let db = db.build().unwrap();
        let f = feed(db, vec![unit(&fake, 2, "fx_yard", 1, 100.0, None)], &[2]);
        let top = grid(&f, Page::Top);
        assert_eq!(top.iter().map(|b| b.cell).collect::<Vec<_>>(), [0, 1, 6, 13]);
        assert_eq!(top[0].sprite_names, ["b_build"]);
        assert_eq!(top[1].sprite_names, ["b_rally"]);
        assert_eq!(top[2].sprite_names, ["b_stop"]);
        assert_eq!(top[3].sprite_names, ["b_decom"]);
        let build = grid(&f, Page::Build);
        assert_eq!(build.iter().map(|b| b.cell).collect::<Vec<_>>(), [0, 1, 4, 9]);
        assert_eq!(build[0].sprite_names, ["b_fed_excelsior", "b_fx_cruiser"]);
        assert_eq!(build[0].label, "FX_CRUISER");
        assert!(matches!(build[0].act, Act::Build { .. }));
        assert_eq!(build[2].sprite_names, ["b_cancel"]);
        assert_eq!(build[3].sprite_names, ["b_back"]);
        assert_eq!(command(&f, &build[2].act).unwrap().0, CommandKind::Order(Order::Stop { units: vec![EntityId(2)] }));
        assert_eq!(build_sprite_names("fed_excelsior", "fed_excelsiorA"), ["b_fed_excelsior", "b_fed_excelsiorA"]);
        assert_eq!(build_sprite_names("FX_Cruiser.SOD", "fx_cruiser.odf"), ["b_FX_Cruiser"]);
        assert_eq!(build_sprite_names("models/fed_excelsior.GlB", "fed_excelsiorA"), ["b_fed_excelsior", "b_fed_excelsiorA"]);
    }

    #[test]
    fn build_buttons_preserve_authored_tooltip_keys_with_generated_fallback() {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some(
                    "tooltip = \"GUI_BUILD_CRUISER\"\nverboseTooltip = \"GUI_BUILD_CRUISER_DETAILS\"".to_owned()
                )).unwrap());
            }
            db = db.unit(unit);
        }
        let f = feed(db.build().unwrap(), vec![unit(&fake, 2, "fx_yard", 1, 100.0, None)], &[2]);
        let buttons = grid(&f, Page::Build);
        assert_eq!(buttons[0].tip, "GUI_BUILD_CRUISER");
        assert_eq!(buttons[0].verbose.as_deref(), Some("GUI_BUILD_CRUISER_DETAILS"));
        assert_eq!(buttons[1].tip, "Build fx_frigate");
        assert!(buttons[1].verbose.as_deref().unwrap().starts_with("Cost:"));
    }

    const TREE: &str = "fx_cruiser 0\nfx_frigate 1 fx_station\nfx_yard 0\nfx_station 0\n";

    #[test]
    fn the_tech_tree_locks_a_button_until_its_prerequisite_is_finished() {
        let db = db_with(Some(TREE));
        let look = |f: &HudFeed, odf: &str| build_items(f, builder(f).unwrap()).into_iter().find(|i| i.odf == odf).map(|i| (i.look, i.why));
        let mut units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None)];
        let f = feed(db_with(Some(TREE)), units.clone(), &[2]);
        // The cruiser has no prerequisite; the frigate wants a station.
        assert_eq!(look(&f, "fx_cruiser"), Some((Look::Ready, None)));
        assert_eq!(look(&f, "fx_frigate"), Some((Look::Locked, Some("needs fx_station".into()))));
        let g = grid(&f, Page::Build);
        assert_eq!(g[1].look, Look::Locked);
        assert!(g[1].verbose.as_deref().unwrap().starts_with("needs fx_station. Cost:"));
        assert!(matches!(&g[1].requirements[..], [Unmet::Missing(_)]));
        // The stock palette draws the same item dark in its slot and keeps its tooltip (measured, frame, modded bench);
        // a dark item is a disabled widget, which a click does not start (what the original does on a click: not
        // captured, so no action: INTERIM).
        let stock = stock_grid(&f, Page::Build);
        assert!(stock.iter().any(|b| b.look == Look::Locked && b.verbose.as_deref().is_some_and(|v| v.starts_with("needs fx_station"))));
        // A station of ours still being welded does not count, nor does the rival's.
        units.push(unit(&db, 3, "fx_station", 1, 100.0, Some(0.5)));
        units.push(unit(&db, 5, "fx_station", 2, 100.0, None));
        let f = feed(db_with(Some(TREE)), units.clone(), &[2]);
        assert_eq!(look(&f, "fx_frigate").unwrap().0, Look::Locked);
        // Finished, it opens: what the sim's SIM-09 would accept.
        units[1].progress = None;
        let f = feed(db_with(Some(TREE)), units, &[2]);
        assert_eq!(look(&f, "fx_frigate"), Some((Look::Ready, None)));
        assert!(grid(&f, Page::Build)[1].requirements.is_empty());
        assert_eq!(owned_counts(&f).get("fx_station"), Some(&1));
    }

    #[test]
    fn research_refusals_lock_visible_build_items_without_moving_their_cells() {
        use sta_sim::production::view::ResearchView;

        let db = db_with(None);
        let mut f = feed(db.clone(), vec![unit(&db, 2, "fx_yard", 1, 100.0, None)], &[2]);
        let cruiser = db.units().find(|u| u.odf == "fx_cruiser").unwrap().key;
        for (block, reason) in [
            (ResearchBlock::AlreadyResearched, "already researched"),
            (ResearchBlock::Queued, "research already queued"),
            (ResearchBlock::NoSlot, "no research slot available"),
        ] {
            f.production = vec![ProductionView {
                builder: EntityId(2),
                jobs: Vec::new(),
                site: None,
                portal: None,
                research: Some(ResearchView { unavailable: vec![(cruiser, block)], pods: Vec::new(), active_axes: None, build_slots: None, replacing: None }),
                officer_upgrades: None,
            }];
            let buttons = grid(&f, Page::Build);
            assert_eq!(buttons[0].cell, 0);
            assert_eq!(buttons[0].look, Look::Locked);
            assert!(buttons[0].verbose.as_deref().unwrap().contains(reason));
            assert_eq!(buttons[1].cell, 1);
            assert_eq!(buttons[1].look, Look::Ready);
        }
    }

    #[test]
    fn research_upgrade_slots_keep_the_authored_cell_and_build_presentation() {
        use sta_sim::production::view::ResearchView;

        let db = wide_db_of(WIDE_ALL, &["fx_cruiser", "fx_frigate"]);
        let mut f = feed_of(db.clone());
        let cruiser = db.key("fx_cruiser").unwrap();
        let miner = db.key("fx_miner").unwrap();
        f.production = vec![ProductionView {
            builder: EntityId(2),
            jobs: Vec::new(),
            site: None,
            portal: None,
            research: Some(ResearchView {
                unavailable: vec![(miner, ResearchBlock::Prerequisite)],
                pods: Vec::new(),
                active_axes: None,
                build_slots: Some(vec![(0, cruiser), (2, miner)]),
                replacing: None,
            }),
            officer_upgrades: None,
        }];
        let items = build_items(&f, builder(&f).unwrap());
        assert_eq!(items.iter().map(|item| (item.key, item.slot)).collect::<Vec<_>>(), [(cruiser, 0), (miner, 2)]);
        assert_eq!(build_holes(&f, builder(&f).unwrap()), [1]);
        let buttons = grid(&f, Page::Build);
        let upgrade = buttons.iter().find(|button| matches!(button.act, Act::Build { what, .. } if what == miner)).unwrap();
        assert_eq!(upgrade.cell, 2);
        assert_eq!(upgrade.label, "FX_MINER");
        assert_eq!(upgrade.look, Look::Locked);
        assert!(upgrade.verbose.as_deref().unwrap().contains("research prerequisite unavailable"));
        assert_eq!(upgrade.sprite_names, build_sprite_names(&db.unit(miner).unwrap().model, "fx_miner"));

        f.production[0].research.as_mut().unwrap().unavailable = vec![(miner, ResearchBlock::AlreadyResearched)];
        let completed = grid(&f, Page::Build);
        let upgrade = completed.iter().find(|button| matches!(button.act, Act::Build { what, .. } if what == miner)).unwrap();
        assert_eq!((upgrade.cell, upgrade.look), (2, Look::Locked));
        assert!(upgrade.verbose.as_deref().unwrap().contains("already researched"));

        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" {
                unit.build.list.clear();
                unit.research_build = vec![sta_content::ResearchBuildSlot { index: 0, primary: fake.key("fx_miner"), successors: Vec::new() }];
            }
            db = db.unit(unit);
        }
        let db = db.build().unwrap();
        let mut f = feed_of(db);
        f.production = vec![ProductionView {
            builder: EntityId(2), jobs: Vec::new(), site: None, portal: None,
            research: Some(ResearchView {
                unavailable: Vec::new(), pods: Vec::new(), active_axes: None,
                build_slots: Some(vec![(0, f.content.as_ref().unwrap().key("fx_miner").unwrap())]),
                replacing: None,
            }),
            officer_upgrades: None,
        }];
        assert!(!commands::shared(&f).build);
        assert!(grid(&f, Page::Top).iter().any(|button| button.act == Act::OpenBuild));
        let action = grid(&f, Page::Build).into_iter().find(|button| matches!(button.act, Act::Build { .. })).unwrap().act;
        assert!(command(&f, &action).is_some());
    }

    /// A text tree that leaves an item out empties that item's cell; the other cells keep their
    /// positions (see `BuildItem::slot`).
    #[test]
    fn a_text_tree_leaves_the_cell_of_an_unbuildable_item_empty() {
        let db = db_with(Some(TREE));
        let units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None)];
        let omitting = "fx_yard 0\nfx_frigate 0\n";
        let f = feed(db_with(Some(omitting)), units.clone(), &[2]);
        let g = grid(&f, Page::Build);
        assert!(!g.iter().any(|b| b.cell == 0 && matches!(b.act, Act::Build { .. })), "the omitted cruiser's cell is empty");
        assert!(g.iter().any(|b| b.cell == 1 && matches!(b.act, Act::Build { .. })), "the frigate keeps its cell");
        let withheld = "fx_yard 0\nfx_frigate 0\nfx_cruiser -1\n";
        let f = feed(db_with(Some(withheld)), units.clone(), &[2]);
        let g = grid(&f, Page::Build);
        assert!(!g.iter().any(|b| b.cell == 0 && matches!(b.act, Act::Build { .. })));
        // The unrestricted tree is unchanged: both cells are there.
        let f = feed(db_with(Some(TREE)), units, &[2]);
        let g = grid(&f, Page::Build);
        assert!(g.iter().any(|b| b.cell == 0 && matches!(b.act, Act::Build { .. })));
        assert!(g.iter().any(|b| b.cell == 1 && matches!(b.act, Act::Build { .. })));
    }

    /// `db_with` with a yard that builds three things (cruiser, frigate, miner).
    fn wide_db(tree: &str) -> ContentDb {
        wide_db_of(tree, &["fx_cruiser", "fx_frigate", "fx_miner"])
    }

    /// `db_with` with a yard that builds the given things.
    fn wide_db_of(tree: &str, list: &[&str]) -> ContentDb {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_yard" {
                u.build.list = list.iter().map(|d| DefRef::new(*d)).collect();
            }
            b = b.unit(u);
        }
        b.tech_tree(TechTree::parse("t.tt", tree).0).build().unwrap()
    }

    const WIDE_ALL: &str = "fx_yard 0\nfx_cruiser 0\nfx_frigate 0\nfx_miner 0\n";
    /// The frigate, the middle item, is left out.
    const WIDE_HOLE: &str = "fx_yard 0\nfx_cruiser 0\nfx_miner 0\n";

    fn wide_feed(tree: &str) -> HudFeed {
        feed_of(wide_db(tree))
    }

    fn feed_of(db: ContentDb) -> HudFeed {
        let units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None)];
        feed(db, units, &[2])
    }

    /// Dominion War content whose yard builds the cruiser, the frigate and the miner from slots 0, 2
    /// and 3 (slot 1 empty); the frigate's slot carries `flags` with parent `parent` (#1787).
    fn availability_db(flags: i64, parent: usize, tree: &str, edit: impl Fn(&mut UnitDef)) -> ContentDb {
        use sta_content::build_availability::{AvailabilitySlot, SLOTS};
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(sta_content::Profile::Fo3).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_yard" {
                u.build.list = ["fx_cruiser", "fx_frigate", "fx_miner"].map(DefRef::new).to_vec();
                let items = [Some("fx_cruiser"), None, Some("fx_frigate"), Some("fx_miner")];
                u.build.availability = (0..SLOTS).map(|i| AvailabilitySlot {
                    item: items.get(i).copied().flatten().map(DefRef::new),
                    flags: if i == 2 { flags } else { 0 },
                    parent: if i == 2 { parent as i64 } else { i as i64 },
                }).collect();
            }
            edit(&mut u);
            b = b.unit(u);
        }
        b.tech_tree(TechTree::parse("t.tt", tree).0).build().unwrap()
    }

    const AVAILABILITY_TREE: &str = "fx_yard 0\nfx_cruiser 0\nfx_frigate 0\nfx_miner 0\nfx_station 0\n";

    fn seat(f: &mut HudFeed, player: u8, race: &str) {
        Arc::make_mut(&mut f.view).attrs.seats.push(sta_sim::attrs::SeatView { player: PlayerId(player), race: Some(race.into()), ..Default::default() });
    }

    fn item_cells(f: &HudFeed) -> Vec<(String, usize)> {
        build_items(f, builder(f).unwrap()).into_iter().map(|item| (item.odf, item.slot)).collect()
    }

    /// A hidden item leaves its cell empty and the others keep theirs; the race test asks about the
    /// owning seat, not the producer's class (a captured yard).
    #[test]
    fn availability_flags_hide_a_button_by_the_owning_seats_race() {
        use sta_content::build_availability::flag;
        let db = availability_db(flag::OWN_RACE, 2, AVAILABILITY_TREE, |_| {});
        let all = vec![("fx_cruiser".to_owned(), 0), ("fx_frigate".to_owned(), 1), ("fx_miner".to_owned(), 2)];
        let mut f = feed_of(db.clone());
        assert_eq!(item_cells(&f), all, "no seat race: the yard's own race");
        seat(&mut f, 1, "Starfarers");
        assert_eq!(item_cells(&f), vec![("fx_cruiser".to_owned(), 0), ("fx_miner".to_owned(), 2)]);
        assert_eq!(build_holes(&f, builder(&f).unwrap()), [1]);
        let g = grid(&f, Page::Build);
        assert!(!g.iter().any(|b| b.cell == 1 && matches!(b.act, Act::Build { .. })), "hidden, not greyed");
        let mut f = feed_of(db);
        seat(&mut f, 1, "FX");
        assert_eq!(item_cells(&f), all);
        let db = availability_db(flag::OTHER_RACE, 2, AVAILABILITY_TREE, |_| {});
        let mut f = feed_of(db);
        seat(&mut f, 1, "Starfarers");
        assert_eq!(item_cells(&f), all, "a captured yard offers the foreign item");
    }

    #[test]
    fn a_captured_yards_product_locks_and_unlocks_its_button_and_hotkey() {
        let db = availability_db(0, 2, AVAILABILITY_TREE, |u| {
            if u.odf == "fx_frigate" {
                u.race = "visitors".into();
                u.buildable_by_owner_race_only = true;
                u.required_allied_race = Some("fx".into());
                u.raw = Arc::new(sta_odf::resolve("fx_frigate", &mut |_| Some("hotkeyLabel = \"HOTKEY_Q\"\n".into())).unwrap());
            }
        });
        let mut f = feed_of(db);
        seat(&mut f, 1, "visitors");
        seat(&mut f, 2, "fx");
        let check = |f: &HudFeed, enabled| {
            let yard = builder(f).unwrap();
            let item = build_items(f, yard).into_iter().find(|it| it.odf == "fx_frigate").unwrap();
            assert_eq!(item.look != Look::Locked, enabled);
            let press = build_item_hotkey(f, yard, |key| key == bevy::input::keyboard::KeyCode::KeyQ);
            assert_eq!(press.is_some(), enabled);
        };
        check(&f, false);
        let view = Arc::make_mut(&mut f.view);
        view.players[0].relations = vec![(PlayerId(2), Relation::Ally)];
        view.players[1].relations = vec![(PlayerId(1), Relation::Ally)];
        check(&f, true);
        Arc::make_mut(&mut f.view).attrs.seats[0].race = Some("fx".into());
        check(&f, false);
    }

    /// The palette hotkey of a hidden item does nothing.
    #[test]
    fn the_hotkey_of_a_hidden_item_does_nothing() {
        use sta_content::build_availability::flag;
        let label = |u: &mut UnitDef| if u.odf == "fx_frigate" {
            u.raw = Arc::new(sta_odf::resolve("fx_frigate", &mut |_| Some("hotkeyLabel = \"HOTKEY_Q\"\n".to_owned())).unwrap());
        };
        let press = |f: &HudFeed| build_item_hotkey(f, builder(f).unwrap(), |key| key == bevy::input::keyboard::KeyCode::KeyQ);
        let mut f = feed_of(availability_db(flag::OWN_RACE, 2, AVAILABILITY_TREE, label));
        seat(&mut f, 1, "Starfarers");
        assert_eq!(press(&f), None);
        let mut f = feed_of(availability_db(flag::OWN_RACE, 2, AVAILABILITY_TREE, label));
        seat(&mut f, 1, "fx");
        assert!(matches!(press(&f), Some(Act::Build { odf, .. }) if odf == "fx_frigate"));
    }

    /// The tech and fleet-cap tests: the button appears only once buildable instead of greyed, and a
    /// parent slot's item is the one tested.
    #[test]
    fn availability_flags_test_the_tree_and_the_fleet_cap_of_the_parent_item() {
        use sta_content::build_availability::flag;
        let locked = "fx_yard 0\nfx_cruiser 0\nfx_frigate 1 fx_station\nfx_miner 0\nfx_station 0\n";
        let f = feed_of(availability_db(0, 2, locked, |_| {}));
        let frigate = build_items(&f, builder(&f).unwrap()).into_iter().find(|i| i.odf == "fx_frigate").unwrap();
        assert_eq!(frigate.look, Look::Locked, "without flags: greyed as before");
        let f = feed_of(availability_db(flag::TECH_AVAILABLE, 2, locked, |_| {}));
        assert!(!item_cells(&f).iter().any(|(odf, _)| odf == "fx_frigate"));
        let db = availability_db(flag::TECH_AVAILABLE, 2, locked, |_| {});
        let units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None), unit(&db, 3, "fx_station", 1, 100.0, None)];
        let f = feed(db, units, &[2]);
        assert!(item_cells(&f).contains(&("fx_frigate".to_owned(), 1)));
        // The frigate's slot tests the cruiser's slot (0), whose tree entry is open.
        let f = feed_of(availability_db(flag::TECH_LOCKED, 0, locked, |_| {}));
        assert!(!item_cells(&f).iter().any(|(odf, _)| odf == "fx_frigate"), "the parent item is available");

        let capped = |u: &mut UnitDef| if u.odf == "fx_frigate" {
            u.fleet_cap = Some(Arc::new(sta_content::CapacityList { name: "smallcap".into(), max: 1, simple_mode: true, ..Default::default() }));
        };
        let db = availability_db(flag::CAP_ROOM, 2, AVAILABILITY_TREE, capped);
        assert!(item_cells(&feed_of(db.clone())).contains(&("fx_frigate".to_owned(), 1)));
        let units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None), unit(&db, 3, "fx_frigate", 1, 100.0, None)];
        let f = feed(db, units, &[2]);
        assert!(!item_cells(&f).iter().any(|(odf, _)| odf == "fx_frigate"), "the cap is full");
    }

    /// `requiredAlliedRace`: an ally of that race with the alliance confirmed both ways, the own seat
    /// included, alive.
    #[test]
    fn availability_flags_test_the_required_allied_race() {
        use sta_content::build_availability::flag;
        let needs = |u: &mut UnitDef| if u.odf == "fx_frigate" {
            u.required_allied_race = Some("starfarers".into());
        };
        let shown = |f: &HudFeed| item_cells(f).iter().any(|(odf, _)| odf == "fx_frigate");
        let mut f = feed_of(availability_db(flag::REQUIRED_ALLY, 2, AVAILABILITY_TREE, needs));
        seat(&mut f, 1, "fx");
        seat(&mut f, 2, "Starfarers");
        assert!(!shown(&f), "the other seat is no ally");
        let view = Arc::make_mut(&mut f.view);
        view.players[0].relations = vec![(PlayerId(2), Relation::Ally)];
        assert!(!shown(&f), "not confirmed by the other side");
        Arc::make_mut(&mut f.view).players[1].relations = vec![(PlayerId(1), Relation::Ally)];
        assert!(shown(&f));
        Arc::make_mut(&mut f.view).players[1].eliminated = true;
        assert!(!shown(&f), "an eliminated ally does not count");
        let mut f = feed_of(availability_db(flag::REQUIRED_ALLY, 2, AVAILABILITY_TREE, needs));
        seat(&mut f, 1, "starfarers");
        assert!(shown(&f), "the own seat counts");
        let f = feed_of(availability_db(flag::NO_REQUIRED_ALLY, 2, AVAILABILITY_TREE, |_| {}));
        assert!(!shown(&f), "no requiredAlliedRace: the test passes");
    }

    fn cells_of(buttons: &[Button]) -> Vec<(String, usize)> {
        buttons.iter().map(|b| (b.label.clone(), b.cell)).collect()
    }

    /// The build page with an unlimited capacity (what the stock palettes ask for) answers at once
    /// and keeps the hole rule: no allocation sized by the capacity.
    #[test]
    fn the_build_page_with_unlimited_capacity_keeps_the_hole() {
        let g = grid_with_capacity(&wide_feed(WIDE_HOLE), Page::Build, usize::MAX);
        let items: Vec<usize> = g.iter().filter(|b| matches!(b.act, Act::Build { .. })).map(|b| b.cell).collect();
        assert_eq!(items, vec![0, 2], "the frigate's cell 1 stays empty");
        let g = grid_with_capacity(&wide_feed(WIDE_ALL), Page::Build, usize::MAX);
        let items: Vec<usize> = g.iter().filter(|b| matches!(b.act, Act::Build { .. })).map(|b| b.cell).collect();
        assert_eq!(items, vec![0, 1, 2]);
    }

    /// Armada I's stock HUD places build buttons by their build cell: the omitted item's slot stays
    /// empty, the others keep theirs; an unrestricted tree fills the slots in order as before.
    #[test]
    fn the_armada_one_hud_leaves_the_omitted_items_slot_empty() {
        use crate::ui::hud::stock::a1::control;
        let slots = sta_content::ButtonSlots::from_header("int BUTTON_LOCATION_CANCEL = 4;\nint BUTTON_LOCATION_BACK = 5;\n").0;
        let build = |tree: &str| -> Vec<(String, usize)> {
            let b = control::buttons(&wide_feed(tree), Page::Build, &slots, None);
            cells_of(&b.iter().filter(|b| matches!(b.act, Act::Build { .. })).cloned().collect::<Vec<_>>())
        };
        // Free slots are 1, 2, 3, 6, ... (cancel 4, back 5): cells 0, 1, 2, 5.
        assert_eq!(build(WIDE_ALL).iter().map(|c| c.1).collect::<Vec<_>>(), vec![0, 1, 2]);
        let held = build(WIDE_HOLE);
        assert_eq!(held.iter().map(|c| c.1).collect::<Vec<_>>(), vec![0, 2], "slot of the frigate empty, miner keeps its slot");
        let all = build(WIDE_ALL);
        assert_eq!(held[0], all[0]);
        assert_eq!(held[1].1, all[2].1);
        // Cancel and back stay where the slot map puts them.
        let b = control::buttons(&wide_feed(WIDE_HOLE), Page::Build, &slots, None);
        assert!(b.iter().any(|b| b.cell == 3 && matches!(b.act, Act::Cancel(_))));
        assert!(b.iter().any(|b| b.cell == 4 && b.act == Act::Back));
    }

    /// The palette HUD (Armada II and Fleet Operations looks) packs its buttons in list order but
    /// leaves the omitted item's cell empty; unrestricted it packs exactly as before.
    #[test]
    fn the_palette_hud_leaves_the_omitted_items_cell_empty() {
        use crate::ui::hud::stock::{buttons, place_buttons};
        let native = crate::ui::hud::stock::commands::NativeCommands::default();
        let place = |tree: &str| -> Vec<(usize, String)> {
            let f = wide_feed(tree);
            let next = buttons(&f, Page::Build, &native);
            let holes = build_holes_of(&f);
            let p = place_buttons(&next, 20, 0, &holes);
            assert!(!p.paged);
            p.shown.iter().map(|(i, b)| (*i, b.label.clone())).collect()
        };
        let all = place(WIDE_ALL);
        // Unchanged from the packed order: three items, then cancel, then back.
        assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
        let held = place(WIDE_HOLE);
        assert_eq!(held.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 2, 3, 4], "cell 1 is empty, the miner stays third");
        assert_eq!(held[0].1, all[0].1);
        assert_eq!(held[1].1, all[2].1);
    }

    /// The palette placement of the build page with the given command metadata: the list in
    /// order with the cell index each button takes, checked for the invariants that hold for every
    /// sort order (indices strictly increase along the list, so no two buttons share a cell).
    fn palette_placement(f: &HudFeed, native: &crate::ui::hud::stock::commands::NativeCommands, capacity: usize, page: usize) -> (Vec<(usize, Act)>, usize) {
        use crate::ui::hud::stock::{buttons, place_buttons};
        let next = buttons(f, Page::Build, native);
        let p = place_buttons(&next, capacity, page, &build_holes_of(f));
        let mut seen = std::collections::BTreeSet::new();
        for (i, _) in &p.shown {
            assert!(seen.insert(*i), "two buttons share cell {i}");
        }
        let pos: Vec<usize> = p.shown.iter().filter(|(_, b)| !p.paged || !matches!(b.act, Act::Back | Act::Cancel(_))).map(|(i, _)| *i).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "indices strictly increase along the list: {pos:?}");
        (p.shown.iter().map(|(i, b)| (*i, b.act.clone())).collect(), p.pages)
    }

    fn cell_of(placed: &[(usize, Act)], pick: impl Fn(&Act) -> bool) -> usize {
        placed.iter().find(|(_, a)| pick(a)).map(|(i, _)| *i).expect("button placed")
    }

    fn is_item(odf: &'static str) -> impl Fn(&Act) -> bool {
        move |a| matches!(a, Act::Build { odf: o, .. } if o == odf)
    }

    /// Command metadata that gives Cancel a high priority and a position, as an install's does:
    /// Cancel then sorts before the build buttons.
    fn native_with_cancel() -> crate::ui::hud::stock::commands::NativeCommands {
        use crate::ui::hud::stock::commands::{NativeCommand, NativeCommands};
        let mut native = NativeCommands::default();
        native.commands.insert("cancelbuild".into(), NativeCommand {
            odf: "cancelbuild.odf".into(), command: "NONE".into(), button: "b_cancel".into(),
            preferred: Some([0, 3]), menu: None, source: Vec::new(), param: None, tooltip: None, verbose: None,
            ..Default::default()
        });
        native
    }

    /// Cancel carries command metadata and sorts before the build buttons: with a hole, Cancel and
    /// a build item never share a cell, the hole is where the omitted item was, and the
    /// unrestricted list places as the plain list order.
    #[test]
    fn the_palette_with_cancel_metadata_keeps_cells_apart_and_the_hole_in_place() {
        let native = native_with_cancel();
        let (all, _) = palette_placement(&wide_feed(WIDE_ALL), &native, 20, 0);
        assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
        assert!(matches!(all[0].1, Act::Cancel(_)), "Cancel sorts first with this metadata");
        let (held, _) = palette_placement(&wide_feed(WIDE_HOLE), &native, 20, 0);
        let (cancel, cruiser, miner) = (cell_of(&held, |a| matches!(a, Act::Cancel(_))), cell_of(&held, is_item("fx_cruiser")), cell_of(&held, is_item("fx_miner")));
        assert_eq!((cancel, cruiser, miner), (0, 1, 3), "the frigate's cell 2 is empty");
        assert_eq!(cell_of(&held, |a| *a == Act::Back), 4);
        assert!(!held.iter().any(|(i, _)| *i == 2));
    }

    /// A hole and paging together: the pages are counted over the cells with the hole, the hole
    /// stays on its page and the pinned Back and Cancel are on every page.
    #[test]
    fn a_hole_and_paging_work_together() {
        let list = ["fx_cruiser", "fx_frigate", "fx_miner", "fx_station", "fx_yard", "fx_moon"];
        // The frigate is left out: items on cells 0, 2, 3, 4, 5; capacity 7 leaves 3 cells a page.
        let f = feed_of(wide_db_of("fx_yard 0\nfx_cruiser 0\nfx_miner 0\nfx_station 0\nfx_moon 0\n", &list));
        let native = crate::ui::hud::stock::commands::NativeCommands::default();
        let (p0, pages) = palette_placement(&f, &native, 7, 0);
        assert_eq!(pages, 2);
        let items = |p: &[(usize, Act)]| p.iter().filter(|(_, a)| matches!(a, Act::Build { .. })).map(|(i, _)| *i).collect::<Vec<_>>();
        let pinned = |p: &[(usize, Act)]| p.iter().filter(|(_, a)| matches!(a, Act::Back | Act::Cancel(_))).map(|(i, _)| *i).collect::<Vec<_>>();
        assert_eq!(items(&p0), vec![0, 2], "page one: the cruiser, the empty cell 1, the miner");
        assert_eq!(pinned(&p0), vec![3, 4]);
        let (p1, _) = palette_placement(&f, &native, 7, 1);
        assert_eq!(items(&p1), vec![0, 1, 2], "page two: the next three items");
        assert_eq!(pinned(&p1), vec![3, 4]);
    }

    /// An omitted item after the last offered one pushes nothing: Cancel and Back follow the last
    /// offered item as if the list ended there (interim: not compared with the original).
    #[test]
    fn a_trailing_omitted_item_does_not_push_cancel_or_back() {
        let native = crate::ui::hud::stock::commands::NativeCommands::default();
        let (trailing, _) = palette_placement(&wide_feed("fx_yard 0\nfx_cruiser 0\nfx_frigate 0\n"), &native, 20, 0);
        assert_eq!(trailing.iter().map(|c| c.0).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        let a1 = sta_content::ButtonSlots::from_header("int BUTTON_LOCATION_CANCEL = 4;\nint BUTTON_LOCATION_BACK = 5;\n").0;
        let b = crate::ui::hud::stock::a1::control::buttons(&wide_feed("fx_yard 0\nfx_cruiser 0\nfx_frigate 0\n"), Page::Build, &a1, None);
        assert!(b.iter().any(|b| b.cell == 3 && matches!(b.act, Act::Cancel(_))) && b.iter().any(|b| b.cell == 4 && b.act == Act::Back));
    }

    /// Install-gated: the palette HUD's build page with the real command metadata of each install
    /// named by `STA64_TEST_A1_INSTALL`, `STA64_TEST_A2_STOCK_INSTALL`, `STA64_TEST_ROOTS_INSTALL`
    /// or `STA64_TEST_INSTALL` (read at run time, nothing committed). Only invariants are
    /// asserted: no two buttons share a cell, the unrestricted list places as the plain list
    /// order, and with a restricted tree the omitted item's cell is empty.
    #[test]
    fn installed_command_metadata_keeps_the_palette_cells_apart() {
        let vars = ["STA64_TEST_A1_INSTALL", "STA64_TEST_A2_STOCK_INSTALL", "STA64_TEST_ROOTS_INSTALL"];
        let mut ran = 0;
        for var in vars {
            let Some(root) = std::env::var_os(var) else { continue };
            let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
            let native = crate::ui::hud::stock::commands::NativeCommands::load(&vfs);
            ran += 1;
            let (all, _) = palette_placement(&wide_feed(WIDE_ALL), &native, 40, 0);
            assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), (0..all.len()).collect::<Vec<_>>(), "{var}: unrestricted is the plain list order");
            let (held, _) = palette_placement(&wide_feed(WIDE_HOLE), &native, 40, 0);
            let (cruiser, miner) = (cell_of(&held, is_item("fx_cruiser")), cell_of(&held, is_item("fx_miner")));
            let between = held.iter().filter(|(i, _)| *i > cruiser && *i < miner).count();
            // The omitted frigate's cell lies between them and holds nothing.
            assert_eq!(miner - cruiser - 1, between + 1, "{var}: exactly one empty cell between the cruiser and the miner");
            assert_eq!(held.len(), all.len() - 1, "{var}: the omitted item is gone, nothing else");
        }
        if ran == 0 {
            eprintln!("SKIP: set STA64_TEST_A1_INSTALL, STA64_TEST_A2_STOCK_INSTALL, or STA64_TEST_ROOTS_INSTALL");
        }
    }

    /// The button, its tooltip and the placement test follow the price the sim charges: the unit cost
    /// option, and a resource the player's race does not use.
    #[test]
    fn build_buttons_tooltips_and_placement_follow_the_price_the_player_pays() {
        use crate::ui::hud::{Armed, ghost};
        let fake = sta_content::fake::db();
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
            for w in fake.weapons() { b = b.weapon(w.clone()); }
            for u in fake.units() {
                let mut u = u.clone();
                if u.odf == "fx_frigate" { u.build.cost = vec![Fixed::from_int(250)]; }
                b = b.unit(u);
            }
            let db = b.build().unwrap();
            let yard = unit(&db, 2, "fx_yard", 1, 100.0, None);
            let mut f = feed(db, vec![yard], &[2]);
            let what = f.content.as_ref().unwrap().key("fx_frigate").unwrap();
            let armed = Armed { turns: 0, builder: EntityId(2), what, odf: "fx_frigate".into() };
            // (unit cost factor, dilithium not used, stock, the price, whether the player can pay)
            for (factor, unused, stock, price, pays) in [
                (None, false, 249, 250.0, false),
                (Some(0.5f32), false, 125, 125.0, true),
                (Some(0.5), false, 124, 125.0, false),
                (Some(1.5), false, 374, 375.0, false),
                (Some(1.5), false, 375, 375.0, true),
                (None, true, 0, 0.0, true),
            ] {
                let view = Arc::make_mut(&mut f.view);
                view.players[0].resources = vec![Fixed::from_int(stock); 4];
                view.cost_rules = vec![sta_sim::view::CostRule {
                    player: ME,
                    latinum_scale: Fixed::ONE,
                    unused: vec![unused, false, false, false],
                    factor: None,
                    unit_cost: factor.map(f32::to_bits),
                }];
                let label = format!("{profile:?}: {factor:?}, unused {unused}, stock {stock}");
                let items = build_items(&f, builder(&f).unwrap());
                let item = items.iter().find(|i| i.key == what).unwrap();
                assert_eq!(item.look, if pays { Look::Ready } else { Look::Poor }, "{label}");
                assert_eq!(item.cost, [price], "{label}");
                assert_eq!(build_tip_parts(&f, what, &[]).unwrap().cost[0].amount, price, "{label}");
                assert_eq!(ghost::affordable(&f, &armed), pays, "{label}");
            }
        }
    }

    #[test]
    fn poor_buttons_and_costs() {
        let mut db = ContentDb::builder();
        let fake = sta_content::fake::db();
        for w in fake.weapons() {
            db = db.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_cruiser" {
                u.build.cost = vec![Fixed::from_int(600), Fixed::from_int(50)];
            }
            if u.odf == "fx_yard" {
                u.build.list.push(DefRef::new("fx_miner"));
            }
            db = db.unit(u);
        }
        let db = db.profile(fake.profile()).features(fake.features().clone()).build().unwrap();
        let f = feed(db, Vec::new(), &[]);
        let db = f.content.clone().unwrap();
        let f = HudFeed { view: Arc::new(WorldView { units: vec![unit(&db, 2, "fx_yard", 1, 100.0, None)], players: f.view.players.clone(), ..Default::default() }), selected: vec![EntityId(2)], ..f };
        let items = build_items(&f, builder(&f).unwrap());
        let by = |odf: &str| items.iter().find(|i| i.odf == odf).unwrap();
        // Stock is 20 latinum: the cruiser's 50 is out of reach, the frigate's 250 dilithium is not.
        assert_eq!(by("fx_cruiser").look, Look::Poor);
        assert_eq!(by("fx_frigate").look, Look::Ready);
        assert_eq!(cost_text(&by("fx_cruiser").cost, &ResourceModel::default()), "600 Dilithium, 50 Latinum");
        assert_eq!(cost_text(&by("fx_frigate").cost, &ResourceModel::default()), "250 Dilithium");
        assert_eq!(cost_text(&[0.0, 0.0], &ResourceModel::default()), "free");
        assert_eq!(build_cost_text(&[0.0, 0.0], &ResourceModel::default(), 37.0, 4.0), "37 crew, 4 officers");
        assert_eq!(build_cost_text(&[0.0, 0.0], &ResourceModel::default(), 0.0, 0.0), "free");
    }

    #[test]
    fn the_strip_orders_the_stock_and_skips_what_the_race_lacks() {
        let f = feed(sta_content::fake::db(), Vec::new(), &[]);
        let r = resources(&f, [false; 4], [false; 2]);
        assert_eq!(r.iter().map(|e| (e.name.as_str(), e.text.as_str())).collect::<Vec<_>>(), [("Dilithium", "3000"), ("Metal", "700"), ("Latinum", "20"), ("Biomatter", "0"), ("officers", "3/10")]);
        let r = resources(&f, [false, true, false, true], [false; 2]);
        assert_eq!(r.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Dilithium", "Metal", "officers"]);
        // Unknown player: nothing.
        let mut f = f;
        f.player = PlayerId(9);
        assert!(resources(&f, [false; 4], [false; 2]).is_empty());
    }

    #[test]
    fn the_strip_shows_live_personnel_and_honours_authored_hide_flags() {
        let f = feed(sta_content::fake::db(), Vec::new(), &[]);
        let mut view = (*f.view).clone();
        view.players[0].crew = Some(Fixed::from_int(16_777_217));
        view.players[0].officers = [Fixed::from_int(3), Fixed::from_int(10)];
        let f = HudFeed { view: Arc::new(view), ..f };
        let personnel = |hide| resources(&f, [false; 4], hide).into_iter()
            .filter(|e| e.id >= 4).map(|e| (e.id, e.name, e.text)).collect::<Vec<_>>();
        assert_eq!(personnel([false; 2]), [(5, "crew".into(), "16777217".into()), (4, "officers".into(), "3/10".into())]);
        assert_eq!(personnel([true, false]), [(4, "officers".into(), "3/10".into())]);
        assert_eq!(personnel([false, true]), [(5, "crew".into(), "16777217".into())]);
        assert!(personnel([true; 2]).is_empty());
        let mut view = (*f.view).clone();
        view.players[0].crew = None;
        let f = HudFeed { view: Arc::new(view), ..f };
        assert!(resources(&f, [false; 4], [false; 2]).iter().all(|e| e.id != 5));
    }

    #[test]
    fn a1_officer_strip_shows_used_against_cap_without_changing_player_view() {
        let db = ContentDb::builder().profile(sta_content::Profile::Sta1Classic).build().unwrap();
        let f = feed(db, Vec::new(), &[]);
        assert_eq!(f.view.players[0].officers, [Fixed::from_int(3), Fixed::from_int(10)]);
        assert_eq!(resources(&f, [false; 4], [false; 2]).last().unwrap().text, "3/10");
        assert_eq!(officer_text(f.view.players[0].officers), "3/10");
        let mut view = (*f.view).clone();
        view.players[0].officers = [Fixed::from_int(12), Fixed::from_int(10)];
        let f = HudFeed { view: Arc::new(view), ..f };
        assert_eq!(resources(&f, [false; 4], [false; 2]).last().unwrap().text, "12/10");
        let mut view = (*f.view).clone();
        view.players[0].officers = [Fixed::ZERO, Fixed::ZERO];
        let f = HudFeed { view: Arc::new(view), ..f };
        assert_eq!(resources(&f, [false; 4], [false; 2]).last().unwrap().text, "0/0");
    }

    #[test]
    fn non_armada1_profiles_officer_readout_is_unchanged_in_use_against_cap() {
        use sta_content::Profile;
        for profile in [Profile::Native, Profile::Fo4, Profile::Fo3, Profile::Sta2Classic] {
            let db = ContentDb::builder().profile(profile).build().unwrap();
            assert!(!db.a1_officers(), "{profile:?} is not Armada I");
            let f = feed(db, Vec::new(), &[]);
            assert_eq!(resources(&f, [false; 4], [false; 2]).last().unwrap().text, "3/10", "{profile:?}");
        }
        assert_eq!(officer_text([Fixed::from_int(4), Fixed::from_int(9)]), "4/9");
    }

    #[test]
    fn the_strip_and_costs_use_the_games_words() {
        // Fleet Operations: the latinum slot is the Tritanium, the biomatter slot the Supply,
        // and the metal slot (Collective Connections) is the Borg's, hidden for the rest.
        let db = sta_content::fake::db().with_resources(ResourceModel::for_profile(sta_content::Profile::Fo4));
        let f = feed(db, Vec::new(), &[]);
        let r = resources(&f, [false, false, true, false], [false; 2]);
        assert_eq!(r.iter().map(|e| (e.name.as_str(), e.id, e.text.as_str())).collect::<Vec<_>>(), [("Dilithium", 0, "3000"), ("Tritanium", 1, "20"), ("Supply", 3, "0"), ("officers", 4, "3/10")]);
        let names = resource_model(&f);
        assert_eq!(cost_text(&[261.0, 181.0, 0.0, 10.0], &names), "261 Dilithium, 181 Tritanium, 10 Supply");
    }

    /// A def with an item list and the given raw keys (authored data).
    fn menu_def(odf: &str, class: &str, keys: &str) -> UnitDef {
        let mut def = UnitDef::new(odf, class);
        def.build.list = vec![DefRef::new("fx_cruiser")];
        def.raw = Arc::new(sta_odf::resolve(odf, &mut |_| Some(keys.to_owned())).unwrap());
        def
    }

    fn menu_feed(units: Vec<UnitDef>, mobile_miner: bool) -> HudFeed {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for unit in fake.units() {
            if !(mobile_miner && unit.odf == "fx_miner") { db = db.unit(unit.clone()); }
        }
        let first = units[0].odf.clone();
        for u in units { db = db.unit(u); }
        let db = db.build().unwrap();
        feed(db.clone(), vec![unit(&db, 2, &first, 1, 100.0, None)], &[2])
    }

    fn openers(f: &HudFeed) -> Vec<(usize, Vec<String>)> {
        grid(f, Page::Top).into_iter().filter(|b| b.act == Act::OpenBuild).map(|b| (b.cell, b.sprite_names)).collect()
    }

    #[test]
    fn the_evolve_key_gives_an_evolve_menu_button() {
        // Evolve-only: the Evolve button takes the opener's cell, same action as Build.
        let f = menu_feed(vec![menu_def("m_evolve", "station", "evolve = 1\n")], false);
        assert_eq!(openers(&f), [(0, vec!["b_evolve".to_string()])]);
        let b = grid(&f, Page::Top).into_iter().find(|b| b.act == Act::OpenBuild).unwrap();
        assert_eq!((b.label.as_str(), b.tip.as_str(), b.verbose.as_deref()), ("EVOLVE", "Evolve menu", Some("Open the evolve menu.")));
        let strings = crate::ui::i18n::Strings::from_game("english", r#""GUI_CP_EVOLVE_TOOLTIP", "s", "GUI_CP_EVOLVE_VTOOLTIP", "v","#);
        assert_eq!((strings.tooltip_text(&b.tip), strings.tooltip_text(b.verbose.as_deref().unwrap())), ("s", "v"));
        assert!(grid(&f, Page::Build).iter().any(|b| matches!(b.act, Act::Build { .. })), "the same item page");
        // Research keeps winning (one button).
        let f = menu_feed(vec![menu_def("m_evolve", "station", "evolve = 1\nresearch = 1\n")], false);
        assert_eq!(openers(&f), [(0, vec!["b_research".to_string()])]);
    }

    /// INTERIM placement: a builder with the evolve key keeps Build in the opener's cell and gets
    /// Evolve in the first free cell, never one a command already holds (a mobile builder that mines).
    #[test]
    fn a_builder_with_the_evolve_key_shows_both_buttons_in_distinct_cells() {
        let mut miner = sta_content::fake::db().units().find(|u| u.odf == "fx_miner").unwrap().clone();
        miner.build.list = vec![DefRef::new("fx_cruiser")];
        miner.raw = Arc::new(sta_odf::resolve("fx_miner", &mut |_| Some("builder_facility = 1\nevolve = 1\n".into())).unwrap());
        let f = menu_feed(vec![miner], true);
        let g = grid(&f, Page::Top);
        let mine = g.iter().find(|b| b.act == Act::Target(TargetMode::Mine)).expect("it mines").cell;
        let o = openers(&f);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], (0, vec!["b_build".to_string()]));
        assert_eq!(o[1].1, ["b_evolve"]);
        assert_ne!(o[1].0, mine);
        let mut cells: Vec<usize> = g.iter().map(|b| b.cell).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), g.len(), "no two buttons share a cell");
        let others: Vec<usize> = g.iter().filter(|b| b.sprite_names != ["b_evolve"]).map(|b| b.cell).collect();
        assert_eq!(Some(o[1].0), (0..).find(|c| !others.contains(c)), "the first free cell");
    }

    /// A feed with one own unit of each class in `picks` (by definition name), all selected.
    fn menu_multi(defs: Vec<UnitDef>, picks: &[&str]) -> HudFeed {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for u in fake.units() { db = db.unit(u.clone()); }
        for u in defs { db = db.unit(u); }
        let db = db.build().unwrap();
        let units: Vec<_> = picks.iter().enumerate().map(|(i, odf)| unit(&db, 2 + i as u32, odf, 1, 100.0, None)).collect();
        let ids: Vec<u32> = (0..picks.len() as u32).map(|i| 2 + i).collect();
        feed(db, units, &ids)
    }

    /// The state of each top-level menu button is its own (read from the executable, static; single flags measured):
    /// Build needs exactly one selected unit, Evolve needs one class among the selection, Research only its flag.
    #[test]
    fn each_menu_buttons_state_follows_its_own_rule() {
        let defs = || vec![
            menu_def("m_build", "station", "builder_facility = 1\n"),
            menu_def("m_build_two", "station", "builder_facility = 1\n"),
            menu_def("m_evolve", "station", "evolve = 1\n"),
            menu_def("m_evolve_two", "station", "evolve = 1\n"),
            menu_def("m_research", "station", "research = 1\n"),
        ];
        let sprites = |picks: &[&str]| -> Vec<String> { openers(&menu_multi(defs(), picks)).into_iter().flat_map(|(_, s)| s).collect() };
        // Build: one unit gives it, two (even of one class) do not.
        assert_eq!(sprites(&["m_build"]), ["b_build"]);
        assert!(sprites(&["m_build", "m_build"]).is_empty());
        assert!(sprites(&["m_build", "m_build_two"]).is_empty());
        // Evolve: one class gives it whatever the count; two classes do not.
        assert_eq!(sprites(&["m_evolve"]), ["b_evolve"]);
        assert_eq!(sprites(&["m_evolve", "m_evolve"]), ["b_evolve"]);
        assert!(sprites(&["m_evolve", "m_evolve_two"]).is_empty());
        // Research: its flag alone, whatever the count or the classes.
        assert_eq!(sprites(&["m_research"]), ["b_research"]);
        assert_eq!(sprites(&["m_research", "m_research"]), ["b_research"]);
    }

    /// A class with a builder key and the evolve key, selected twice: Build is off (two selected) and Evolve is on
    /// (one class), so Evolve takes the opener's place; the slot rule itself is unchanged and INTERIM (ambiguous).
    #[test]
    fn independent_states_show_evolve_alone_where_build_is_off() {
        let defs = vec![menu_def("m_both", "station", "builder_facility = 1\nevolve = 1\n")];
        assert_eq!(openers(&menu_multi(defs.clone(), &["m_both"])).iter().map(|o| o.1.clone()).collect::<Vec<_>>(), [vec!["b_build".to_string()], vec!["b_evolve".to_string()]]);
        assert_eq!(openers(&menu_multi(defs, &["m_both", "m_both"])), [(0, vec!["b_evolve".to_string()])]);
    }

    /// The stock palette's menu buttons (measured, frame, modded bench; authored classes): a class with two menu flags
    /// shows one button in the Build slot, Evolve before Research before Build; the other HUDs keep their own rules.
    #[test]
    fn the_stock_palette_shows_one_menu_button_by_the_measured_precedence() {
        let defs = || vec![
            menu_def("m_br", "station", "builder_facility = 1\nresearch = 1\n"),
            menu_def("m_be", "station", "builder_facility = 1\nevolve = 1\n"),
            menu_def("m_re", "station", "research = 1\nevolve = 1\n"),
        ];
        let opener = |pick: &str, stock: bool| -> Vec<(usize, Vec<String>)> {
            let f = menu_multi(defs(), &[pick]);
            let g = if stock { stock_grid(&f, Page::Top) } else { grid(&f, Page::Top) };
            g.into_iter().filter(|b| b.act == Act::OpenBuild).map(|b| (b.cell, b.sprite_names)).collect()
        };
        assert_eq!(opener("m_br", true), [(0, vec!["b_research".to_string()])], "research over build");
        assert_eq!(opener("m_be", true), [(0, vec!["b_evolve".to_string()])], "evolve over build");
        assert_eq!(opener("m_re", true), [(0, vec!["b_evolve".to_string()])], "evolve over research");
        // The other HUDs keep what they had: builder + evolve shows both buttons.
        assert_eq!(opener("m_be", false).len(), 2);
    }

    /// Several builders selected: the stock palette draws the Build button greyed, the other HUDs do not draw it.
    #[test]
    fn the_stock_palette_greys_the_build_button_with_several_builders_instead_of_hiding_it() {
        let defs = || vec![menu_def("m_build", "station", "builder_facility = 1\n")];
        let look = |picks: &[&str], stock: bool| -> Vec<Look> {
            let f = menu_multi(defs(), picks);
            let g = if stock { stock_grid(&f, Page::Top) } else { grid(&f, Page::Top) };
            g.into_iter().filter(|b| b.act == Act::OpenBuild).map(|b| b.look).collect()
        };
        assert_eq!(look(&["m_build"], true), [Look::Ready]);
        assert_eq!(look(&["m_build", "m_build"], true), [Look::Locked], "greyed, not hidden");
        assert!(look(&["m_build", "m_build"], false).is_empty(), "the other HUDs keep hiding it");
    }

    /// An enemy planet or station selected: no palette buttons at all (measured, frame, modded bench).
    #[test]
    fn the_stock_palette_has_no_buttons_for_an_enemy_selection() {
        let fake = sta_content::fake::db();
        let mut db = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
        for u in fake.units() { db = db.unit(u.clone()); }
        let db = db.unit(menu_def("m_build", "station", "builder_facility = 1\n")).build().unwrap();
        let f = feed(db.clone(), vec![unit(&db, 2, "m_build", 2, 100.0, None)], &[2]);
        assert!(stock_grid(&f, Page::Top).is_empty());
    }

    /// Install-gated (`STA64_TEST_A2_STOCK_INSTALL`, read at run time, structure only): every class
    /// with an item list shows the menu button(s) its keys give, found by sprite name; research and
    /// planet classes, builder-ship and builder-facility classes and evolve classes exist, and the
    /// three sprite names resolve in a mounted GUI sprite table.
    #[test]
    fn installed_classes_show_the_menu_button_their_keys_give() {
        let Some(root) = std::env::var_os("STA64_TEST_A2_STOCK_INSTALL") else {
            eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL");
            return;
        };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        let (mut research, mut planet, mut ship, mut facility, mut evolve) = (0, 0, 0, 0, 0);
        for def in db.units().filter(|d| !d.build.list.is_empty()) {
            let key = |k: &str| def.raw.bool(k) == Some(true);
            let builds = key("builder_ship") || key("builder_facility");
            let embryo = def.is_evolver();
            // The other HUDs: an evolver (an embryo) shows Evolve alone; a class with the evolve key and a builder key
            // keeps Build and gets Evolve beside it (INTERIM); research wins over the rest.
            let expected: Vec<&str> = if key("research") && !embryo {
                vec!["b_research"]
            } else if embryo || (key("evolve") && !builds) {
                vec!["b_evolve"]
            } else if key("evolve") {
                vec!["b_build", "b_evolve"]
            } else {
                vec!["b_build"]
            };
            let f = feed(db.clone(), vec![unit(&db, 2, &def.odf, 1, 100.0, None)], &[2]);
            let got: Vec<String> = openers(&f).into_iter().flat_map(|(_, s)| s).collect();
            assert_eq!(got, expected, "{}", def.odf);
            // The stock palette: ONE menu button by the measured precedence, Evolve before Research before Build.
            let stock: Vec<String> = stock_grid(&f, Page::Top).into_iter().filter(|b| b.act == Act::OpenBuild).flat_map(|b| b.sprite_names).collect();
            let stock_expected = if embryo || key("evolve") { "b_evolve" } else if key("research") { "b_research" } else { "b_build" };
            assert_eq!(stock, [stock_expected], "{} (stock palette)", def.odf);
            research += usize::from(key("research") && def.planet_role.is_none());
            planet += usize::from(key("research") && def.planet_role.is_some());
            ship += usize::from(key("builder_ship") && !key("research"));
            facility += usize::from(key("builder_facility") && !key("research"));
            evolve += usize::from(key("evolve") && !key("research"));
        }
        assert!(research > 0 && planet > 0 && ship > 0 && facility > 0 && evolve > 0, "{research} {planet} {ship} {facility} {evolve}");
        let tables: Vec<_> = vfs
            .list("sprites")
            .into_iter()
            .filter(|p| p.rsplit('/').next().is_some_and(|f| f.starts_with("gui_") && f.ends_with(".spr")))
            .map(|p| crate::ui::gui_sprites::read_table(&vfs, &p))
            .collect();
        for name in ["b_build", "b_research", "b_evolve"] {
            assert!(tables.iter().any(|t| t.sprite(name).is_some() || t.sprite(&format!("{name}.0")).is_some()), "{name} resolves");
        }
    }

    #[test]
    fn formations_page_lists_content_formations_by_name_and_hides_on_armada_one() {
        use sta_core::TeamId;
        use sta_sim::command::Command;
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, WorldSource};

        let db = sta_content::fake::db_with_formations();
        let expected: Vec<_> = db
            .formations()
            .iter()
            .filter_map(|f| Some((f.name.to_uppercase(), sta_sim::group::content_formation_kind(f.id?)?)))
            .collect();
        assert!(!expected.is_empty());

        let f = feed(db.clone(), vec![unit(&db, 1, "fx_cruiser", 1, 100.0, None), unit(&db, 2, "fx_cruiser", 1, 100.0, None)], &[1, 2]);
        let shown = grid(&f, Page::Formations);
        let items: Vec<_> = shown
            .iter()
            .filter_map(|b| match b.act {
                Act::Formation(kind) => Some((b.label.clone(), kind)),
                _ => None,
            })
            .collect();
        assert_eq!(items, expected);
        assert!(shown.iter().any(|b| b.act == Act::Back));

        // Clicking a listed formation emits `Order::Formation` and updates the sim's group.
        let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
        let db = std::sync::Arc::new(db);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 1,
            map: std::sync::Arc::new(sta_content::fake::two_bases()),
            content: db.clone(),
            players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
            options: GameOptions::default(),
        });
        let a = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), sta_core::Vec3::from_f32([5000.0, 0.0, 5000.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let b = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), sta_core::Vec3::from_f32([5080.0, 0.0, 5000.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (target_name, target_kind) = items.last().unwrap();
        let f_sim = feed((*db).clone(), vec![unit(&db, a.0, "fx_cruiser", 1, 100.0, None), unit(&db, b.0, "fx_cruiser", 1, 100.0, None)], &[a.0, b.0]);
        let btn = grid(&f_sim, Page::Formations).into_iter().find(|btn| btn.label == *target_name).unwrap();
        let (cmd, _) = command(&f_sim, &btn.act).unwrap();
        assert_eq!(cmd, CommandKind::Order(Order::Formation { units: vec![a, b], kind: *target_kind }));
        WorldSource::step(&mut sim, &[
            Command { player: PlayerId(0), seq: 0, kind: cmd },
            Command {
                player: PlayerId(0),
                seq: 1,
                kind: CommandKind::Order(Order::Move {
                    units: vec![a, b],
                    to: sta_core::Vec3::from_f32([5000.0, 0.0, 6000.0]),
                    queue: false,
                    mode: None,
                }),
            },
        ]);
        let group = sim.group_of(a).expect("move formed a group");
        assert_eq!(group.formation, sta_sim::group::GroupFormation::Content(sta_sim::group::decode_content_formation_kind(*target_kind).unwrap()));

        // Armada I shows no formations and hides the Formations opener.
        let a1 = ContentDb::builder().profile(sta_content::Profile::Sta1Classic).unit(sta_content::UnitDef::new("a1_ship", "craft")).build().unwrap();
        let f_a1 = feed(a1.clone(), vec![unit(&a1, 1, "a1_ship", 1, 100.0, None)], &[1]);
        assert!(!grid(&f_a1, Page::Top).iter().any(|b| b.act == Act::OpenFormations));
        assert!(!grid(&f_a1, Page::Formations).iter().any(|b| matches!(b.act, Act::Formation(_))));
    }

    #[test]
    fn install_formations_page_lists_installed_formations_and_none_for_armada_one() {
        use crate::testsupport::{Kind, find};
        for kind in [Kind::StockSecond, Kind::Fo327, Kind::ModFamily, Kind::FirstGame] {
            let Some(found) = find(kind) else {
                sta_testkit::skip(&format!("set {} (needs {})", kind.variable(), kind.needs()));
                continue;
            };
            let Some(vfs) = found.mount() else { continue };
            let (index, _) = sta_content::OdfIndex::build(&vfs);
            let (db, _) = ContentDb::load(&vfs, &index).unwrap();
            let Some(f) = db.units().find_map(|d| {
                let f = feed(db.clone(), vec![unit(&db, 1, &d.odf, 1, 100.0, None)], &[1]);
                commands::shared(&f).move_order.then_some(f)
            }) else {
                continue;
            };
            let shown = grid(&f, Page::Formations);
            let count = shown.iter().filter(|b| matches!(b.act, Act::Formation(_))).count();
            if kind == Kind::FirstGame {
                assert_eq!(count, 0, "Armada I lists no formations");
            } else {
                let expected = db.formations().iter().filter(|fm| fm.id.and_then(sta_sim::group::content_formation_kind).is_some()).count();
                assert_eq!(count, expected, "{kind:?}: {expected} formations");
                assert!(count > 0, "{kind:?} should have at least one formation");
            }
        }
    }

    /// The communications menu (gifts, vessel log) opens under every FO hook build, not elsewhere.
    #[test]
    fn communications_open_under_every_fleet_operations_hook() {
        for profile in sta_content::Profile::ALL {
            let db = ContentDb::builder().profile(profile).features(profile.features()).build().unwrap();
            let shown = grid(&feed(db, Vec::new(), &[]), Page::Communications(None));
            assert_eq!(shown.iter().any(|b| matches!(b.act, Act::VesselLog)), profile.has_fo_hook(), "{profile:?}");
        }
    }
}
