//! What the HUD shows, as plain data computed from the world (no Bevy UI):
//! the info panel, the command grid with its build page, and the resources
//! strip. The systems in `panels.rs` draw these and rebuild a panel only when
//! its model changes.

mod build_page;
mod grid;
mod messages;
mod press;
#[path = "module_yard.rs"]
pub(super) mod module_yard;

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::prelude::Resource;
use sta_content::{ContentDb, Owned, ResourceModel, TechState, UnitDef, Unmet};
use sta_sim::production::view::ProductionView;
use sta_sim::view::Relation;
use sta_sim::world::EntityKind;
use sta_sim::{ContentKey, EntityId, Fixed, PlayerId, UnitView, WorldView};

pub use build_page::{build_items, builder};
pub use grid::grid;
pub use module_yard::ModulePage;
pub use press::press_commands;
pub(super) use build_page::{ItemMenu, build_buttons_by_slot, build_holes_of, build_item_buttons, build_item_hotkey, build_sprite_names, build_tip_parts, holes_before, lists_item, menu_of, needs_site, produces, ready_item, special_tip};
pub(super) use grid::{selected_special_weapon, special_targeted, stock_grid};
pub(super) use messages::a1_communications;
pub(super) use module_yard::{module_page_current, open_build_page};
pub(super) use press::{aimed_special_orders, special_orders, special_press};

use super::layout::InfoHeight;
use crate::shared::craft_names;

#[cfg(test)]
use build_page::{ROOTS_BUILD_TIME_KEY, build_cost_text, build_holes, build_item_for_key, cost_text, hotkey_label, hotkey_of_label};
#[cfg(test)]
use grid::grid_with_capacity;
#[cfg(test)]
pub(super) use press::command;
#[cfg(test)]
use sta_sim::command::{CommandKind, Order};
#[cfg(test)]
use sta_sim::movement::FORM_WEDGE;
#[cfg(test)]
use sta_sim::production::view::ResearchBlock;
#[cfg(test)]
use super::commands;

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
    /// The waiting weapons of the one selected unit, from the same tick as `view`.
    pub weapon_waits: Vec<sta_sim::combat::weapons::WeaponWait>,
    /// The names the map gave its objects (host-only, see [`super::instance_names`]).
    pub names: crate::shared::instance_names::InstanceNames,
    /// The game's string table in the installed language, for the unit names the HUD shows (empty: names
    /// show as the definition writes them).
    pub texts: Arc<sta_content::strings::StringTable>,
}

impl Default for HudFeed {
    fn default() -> Self {
        HudFeed { view: Arc::default(), player: PlayerId(0), selected: Vec::new(), content: None, production: Vec::new(), weapon_waits: Vec::new(), names: Default::default(), texts: Arc::default() }
    }
}

impl HudFeed {
    /// The selected units still in the world, in selection order.
    pub fn selected_units(&self) -> Vec<&UnitView> {
        self.selected.iter().filter_map(|&id| self.view.unit(id))
            .filter(|u| crate::shared::selection::selectable(u)).collect()
    }

    pub(super) fn player_race(&self) -> &str {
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
        self.content.as_deref().is_some_and(|db| sta_sim::context::may_trade(db, &self.view, unit.id))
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
        craft_names::given(&self.view, u.id).or_else(|| self.names.get(u.id))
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
        if self.profile().is_some_and(sta_content::Profile::is_armada2) {
            if d.stats.is_hero != Some(true) {
                return caption();
            }
            return self.given_name(u).map(str::to_owned)
                .or_else(|| craft_names::pool_name(d, self.view.craft_name(u.id)))
                .unwrap_or_default();
        }
        self.given_name(u).map_or_else(caption, str::to_owned)
    }

    /// The game whose content the feed shows.
    pub(crate) fn profile(&self) -> Option<sta_content::Profile> {
        self.content.as_deref().map(sta_content::ContentDb::profile)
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
    /// A shipyard or a starbase: the classes of the Armada II family's builder card (`StockLayout::info_uses_builder`).
    pub yard: bool,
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
    if !feed.view.squads.is_empty() && sel.iter().any(|u| feed.view.squad_of(u.id).is_some()) {
        let mut seen = std::collections::BTreeSet::new();
        let mut tiles = Vec::new();
        for unit in &sel {
            if let Some(squad) = feed.view.squad_of(unit.id) {
                if !seen.insert(squad.id) { continue; }
                let members: Vec<_> = squad.slots.iter().flatten().filter_map(|&id| feed.view.unit(id)).collect();
                let Some(first) = members.first() else { continue };
                let (mut hull, mut hull_max, mut shield, mut shield_max) = (0.0, 0.0, 0.0, 0.0);
                for u in &members {
                    hull += u.hull[0].to_f32();
                    hull_max += u.hull[1].to_f32();
                    for face in &u.shields { shield += face[0].to_f32(); shield_max += face[1].to_f32(); }
                }
                let name = feed.content.as_ref().and_then(|db| db.unit(squad.descriptor)).map_or("Squadron", |d| feed.texts.get_or_key(d.raw.str("unitName").unwrap_or(&d.odf)));
                tiles.push(Tile { id: first.id, name: format!("{name} {}/{}", members.len(), squad.slots.len()),
                    hull: if hull_max > 0.0 { (hull / hull_max).clamp(0.0, 1.0) } else { 0.0 },
                    shield: (shield_max > 0.0).then(|| (shield / shield_max).clamp(0.0, 1.0)) });
            } else {
                tiles.push(Tile { id: unit.id, name: feed.name(unit), hull: frac(unit.hull), shield: shield_frac(unit) });
            }
        }
        return Info::Group(tiles);
    }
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
                yard: def.is_some_and(|d| matches!(d.class.0.as_str(), "shipyard" | "starbase")),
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
    ChatTarget(crate::shared::text_entry::ChatTarget),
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
/// Roots: the player's race may call biomatter by its other name, whose tooltip key is fixed (read from the
/// executable, static).
pub fn resource_model(feed: &HudFeed) -> ResourceModel {
    let names = feed.content.as_deref().map(|db| db.resources().clone()).unwrap_or_default();
    if feed.alternative_biomatter() {
        names.renamed(sta_content::resources::BIOMATTER, feed.texts.get("GUI_RD_BIOMA_ALT_VTOOLTIP"))
    } else {
        names
    }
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

/// The player's [`tech_state`] for what a producer of `def` builds: the tree asks for the player's race, also in a
/// captured station.
pub(super) fn producer_tech_state<'a>(feed: &'a HudFeed, db: &'a ContentDb, def: &UnitDef) -> HudTechState<'a> {
    tech_state(feed, db, sta_sim::tech::producer_race_in_view(&feed.view, feed.player, def), feed.player)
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

    #[test]
    fn squadrons_group_tile_sums_physical_health_and_keeps_ordinary_ships_separate() {
        let db = sta_content::fake::db();
        let descriptor = db.key("fx_cruiser").unwrap();
        let mut units = (1..=3).map(|id| unit(&db, id, "fx_cruiser", 1, 100.0, None)).collect::<Vec<_>>();
        units[0].hull = [Fixed::from_int(10), Fixed::from_int(50)];
        units[1].hull = [Fixed::from_int(90), Fixed::from_int(150)];
        units[0].shields = [[Fixed::ZERO, Fixed::from_int(25)]; 4];
        units[1].shields = [[Fixed::from_int(75), Fixed::from_int(75)]; 4];
        let mut hud = feed(db, units, &[1, 2, 3]);
        Arc::make_mut(&mut hud.view).squads.push(sta_sim::production::squadrons::SquadView {
            id: 7, descriptor, owner: ME, slots: vec![None, Some(EntityId(1)), Some(EntityId(2))],
        });
        let Info::Group(tiles) = info(&hud) else { panic!("expected a group") };
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].id, EntityId(1));
        assert!(tiles[0].name.ends_with("2/3"));
        assert_eq!((tiles[0].hull, tiles[0].shield), (0.5, Some(0.75)));
        assert_eq!(tiles[1].id, EntityId(3));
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
        f.names = super::super::instance_names::names_of(&map, [(EntityId(1), "obj_0"), (EntityId(2), "obj_1"), (EntityId(3), "obj_2")]);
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
                let strings = crate::shared::i18n::Strings::from_game("english", r#""GUI_CP_RESEARCH_TOOLTIP", "Native short", "GUI_CP_RESEARCH_VTOOLTIP", "Native verbose","#);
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

    /// Install-gated (docs/GATED_TESTS.md; skipped when no variable is set), read
    /// from data: whatever the install, a builder whose list holds only craft queues in place and a
    /// builder whose list holds only stations places them on the map, judged by the listed items'
    /// kinds, not by class labels or speed.
    #[test]
    fn installed_builders_split_by_what_they_build() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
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

        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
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
            ("sample", "classLabel=craft\nunitName=\"Sample\"\nhotkeyLabel=\"HOTKEY_K\"\n"),
            ("emitter", "classLabel=cannon\nwpnName=\"Emitter\"\nordName=pulse\nanimateOwner=1\n"),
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

    /// A text whose closing quote is missing is no text in the engines: the interface does without the key. Native
    /// content reads it as written.
    #[test]
    fn an_interface_text_without_its_closing_quote_is_not_shown() {
        use sta_content::{Overrides, Profile};
        let stems = ["sample".to_owned()];
        for (profile, read) in [(Profile::Sta2Classic, false), (Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, false), (Profile::Native, true)] {
            let (db, _) = sta_content::odf::load_with(profile, &Overrides::default(), &stems, &mut |name, version| {
                (version == 0 && name.trim_end_matches(".odf") == "sample").then(|| {
                    "classLabel = \"craft\"\nunitName = \"Sample\ntooltip = \"K_TIP\nverboseTooltip = \"K_VERBOSE\nhotkeyLabel = \"HOTKEY_K\n".to_owned()
                })
            }).unwrap();
            let key = db.key("sample").unwrap();
            assert_eq!(crate::shared::craft_names::unit_name(db.unit(key).unwrap()).is_some(), read, "{profile:?}");
            let feed = HudFeed { content: Some(Arc::new(db)), player: PlayerId(1), ..Default::default() };
            let tip = build_tip_parts(&feed, key, &[]).unwrap();
            assert_eq!((tip.tooltip != "Build sample", tip.verbose.is_some(), tip.hotkey.is_some()), (read, read, read), "{profile:?}: {tip:?}");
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

    /// A yard built from modules shows every item: its page never asks the availability keys.
    #[test]
    fn a_module_yards_page_ignores_the_availability_flags() {
        use sta_content::build_availability::flag;
        for (class, cells) in [("shipyard", 2), ("buildyard", 3)] {
            let db = availability_db(flag::OWN_RACE, 2, AVAILABILITY_TREE, |u| if u.odf == "fx_yard" { u.class.0 = class.into(); });
            let mut f = feed_of(db);
            seat(&mut f, 1, "Starfarers");
            assert_eq!(item_cells(&f).len(), cells, "{class}");
        }
    }

    /// The tree's race requirement asks for the player's race, also in a captured yard of another race.
    #[test]
    fn a_captured_yards_buttons_lock_by_the_owning_seats_race() {
        let tree = r#"<techtree><object ODF="fx_yard"/><object ODF="fx_miner"/>
            <object ODF="fx_cruiser"><requirement race="fx"/></object>
            <object ODF="fx_frigate"><requirement race="starfarers"/></object></techtree>"#;
        let db = {
            let mut b = ContentDb::builder().profile(sta_content::Profile::FleetOps4);
            let fake = availability_db(0, 2, AVAILABILITY_TREE, |_| {});
            for w in fake.weapons() { b = b.weapon(w.clone()); }
            for u in fake.units() {
                let mut u = u.clone();
                u.build.availability.clear();
                b = b.unit(u);
            }
            b.features(fake.features().clone()).tech_tree(TechTree::parse("t.xml", tree).0).build().unwrap()
        };
        for (race, locked) in [("fx", "fx_frigate"), ("Starfarers", "fx_cruiser")] {
            let mut f = feed_of(db.clone());
            seat(&mut f, 1, race);
            let items = build_items(&f, builder(&f).unwrap());
            let found: Vec<_> = items.iter().filter(|item| item.look == Look::Locked).map(|item| item.odf.as_str()).collect();
            assert_eq!(found, [locked], "{race}");
        }
    }

    #[test]
    fn a_flagged_requirement_hides_its_build_button_whatever_the_other_groups_say() {
        // The frigate needs the station (flagged) or the yard; only the yard stands.
        let tree = r#"<techtree><object ODF="fx_yard"/><object ODF="fx_station"/><object ODF="fx_cruiser"/><object ODF="fx_miner"/>
            <object ODF="fx_frigate"><requirement logicGroups="1" buttonHideUnavailable="true"><obj>fx_station</obj></requirement>
            <requirement logicGroups="2"><obj>fx_yard</obj></requirement></object></techtree>"#;
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        for (profile, hidden) in [(Fo3, false), (FleetOps4, true), (Fo4, true)] {
            let fake = sta_content::fake::db();
            let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
            for w in fake.weapons() {
                b = b.weapon(w.clone());
            }
            for u in fake.units() {
                let mut u = u.clone();
                if u.odf == "fx_yard" {
                    u.build.list = ["fx_cruiser", "fx_frigate", "fx_miner"].map(DefRef::new).to_vec();
                }
                b = b.unit(u);
            }
            let db = b.tech_tree(TechTree::parse("t.xml", tree).0).build().unwrap();
            let mut f = feed_of(db.clone());
            let cells = item_cells(&f);
            assert_eq!(cells.iter().any(|(odf, _)| odf == "fx_frigate"), !hidden, "{profile:?}");
            // The others move up, as for any other hidden item.
            assert_eq!(cells.last(), Some(&("fx_miner".to_owned(), 2 - usize::from(hidden))), "{profile:?}");
            let view = Arc::make_mut(&mut f.view);
            view.units.push(unit(&db, 3, "fx_station", 1, 100.0, None));
            assert_eq!(item_cells(&f).len(), 3, "{profile:?}: the station stands");
        }
    }

    /// What the tree withholds or does not list has no button in any tree form; one that waits for a requirement is
    /// greyed until it stands.
    #[test]
    fn an_item_the_tree_does_not_offer_has_no_button() {
        let xml = |frigate: &str| format!(r#"<techtree><object ODF="fx_yard"/><object ODF="fx_station"/><object ODF="fx_cruiser"/>{frigate}
            <object ODF="fx_miner"><requirement><obj>fx_station</obj></requirement></object></techtree>"#);
        let text = |frigate: &str| format!("fx_yard 0\nfx_station 0\nfx_cruiser 0\n{frigate}fx_miner 1 fx_station\n");
        // The miner's cell: an XML tree packs the page.
        let trees = [
            ("t.xml", xml(""), 1),
            ("t.xml", xml(r#"<object ODF="fx_frigate" buildPossible="0"/>"#), 1),
            ("t.tt", text(""), 2),
            ("t.tt", text("fx_frigate -1\n"), 2),
        ];
        for profile in sta_content::Profile::ALL {
            for (name, tree, cell) in &trees {
                let tree = TechTree::parse(name, tree).0;
                let fake = availability_db(0, 2, AVAILABILITY_TREE, |u| u.build.availability.clear());
                let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
                for w in fake.weapons() { b = b.weapon(w.clone()); }
                for u in fake.units() { b = b.unit(u.clone()); }
                let db = b.tech_tree(tree).build().unwrap();
                let mut f = feed_of(db.clone());
                let look = |f: &HudFeed| build_items(f, builder(f).unwrap()).into_iter()
                    .map(|i| (i.odf, i.slot, i.look == Look::Locked)).collect::<Vec<_>>();
                let item = |odf: &str, slot, locked| (odf.to_owned(), slot, locked);
                assert_eq!(look(&f), [item("fx_cruiser", 0, false), item("fx_miner", *cell, true)], "{profile:?} {name}");
                Arc::make_mut(&mut f.view).units.push(unit(&db, 3, "fx_station", 1, 100.0, None));
                assert_eq!(look(&f), [item("fx_cruiser", 0, false), item("fx_miner", *cell, false)], "{profile:?} {name}: the station stands");
            }
        }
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

    /// The build tooltip carries the fleet limit's own text and numbers, locked or not, in place of a "full" line; a
    /// limit without a text keeps that line.
    #[test]
    fn the_build_tooltip_shows_the_fleet_limit() {
        use sta_content::techtree::Unmet;
        let parts = |text: &str, owned: usize| {
            let capped = |u: &mut UnitDef| if u.odf == "fx_frigate" {
                u.fleet_cap = Some(Arc::new(sta_content::CapacityList {
                    name: "smallcap".into(), max: 1, simple_mode: true, tooltip: text.into(), tooltip_reached: text.into(), ..Default::default()
                }));
            };
            let db = availability_db(0, 2, AVAILABILITY_TREE, capped);
            let mut units = vec![unit(&db, 2, "fx_yard", 1, 100.0, None)];
            units.extend((0..owned).map(|n| unit(&db, 3 + n as u32, "fx_frigate", 1, 100.0, None)));
            let f = feed(db, units, &[2]);
            let item = build_items(&f, builder(&f).unwrap()).into_iter().find(|i| i.odf == "fx_frigate").unwrap();
            let requirements: Vec<_> = item.requirements.iter().cloned().chain([Unmet::CapacityFull("otherlist".into())]).collect();
            build_tip_parts(&f, item.key, &requirements).unwrap()
        };
        let other = || Unmet::CapacityFull("otherlist".into());
        for owned in [0, 1] {
            let tip = parts("K_CAP", owned);
            let line = tip.fleet_cap.expect("the limit's line");
            assert_eq!((line.text.as_str(), line.sums.used, line.sums.max, line.sums.own), ("K_CAP", owned as i64, 1, 1));
            assert_eq!(tip.requirements, [other()], "another list's line stays");
        }
        let bare = parts("", 1);
        assert_eq!((bare.fleet_cap, bare.requirements), (None, vec![Unmet::CapacityFull("smallcap".into()), other()]));
    }

    /// A craft still being built fills the fleet cap in the menu as it does in the sim, with a text tree too.
    #[test]
    fn the_button_locks_while_the_last_craft_of_the_cap_is_being_built() {
        use sta_content::fake;
        use sta_sim::command::{Command, Edit};
        use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
        use sta_sim::{Sim, WorldSource};
        let look = |count_constructions: bool, flags: i64| {
            let db = Arc::new(availability_db(flags, 2, AVAILABILITY_TREE, |u| if u.odf == "fx_frigate" {
                u.fleet_cap = Some(Arc::new(sta_content::CapacityList {
                    name: "smallcap".into(), max: 1, simple_mode: true, count_constructions, ..Default::default()
                }));
            }));
            let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 1, map: Arc::new(fake::two_bases()), content: db.clone(),
                players: vec![seat(1, Control::Human), seat(2, Control::Idle)], options: GameOptions::default(),
            });
            let at = Vec3::from_f32([5000.0, 0.0, 5000.0]);
            let yard = sim.spawn_def(db.key("fx_yard").unwrap(), ME, at, (Fixed::ZERO, Fixed::ONE)).unwrap();
            let look = |sim: &Sim| {
                let f = HudFeed { view: sim.view(), player: ME, selected: vec![yard], content: Some(db.clone()), ..Default::default() };
                build_items(&f, builder(&f).unwrap()).into_iter().find(|i| i.odf == "fx_frigate").map(|i| i.look)
            };
            assert!(look(&sim).is_some_and(|look| look != Look::Locked), "the cap has room");
            let frigate = db.key("fx_frigate").unwrap();
            let mut kinds: Vec<CommandKind> = (0..4).map(|slot| CommandKind::Edit(Edit::Cargo(ME, slot, Fixed::from_int(5000)))).collect();
            kinds.push(CommandKind::Order(Order::Build { builder: yard, what: frigate, at: None }));
            let commands: Vec<Command> = kinds.into_iter().enumerate().map(|(i, kind)| Command {
                player: if matches!(kind, CommandKind::Edit(_)) { PlayerId::BENCH } else { ME }, seq: i as u32, kind,
            }).collect();
            WorldSource::step(&mut sim, &commands);
            WorldSource::step(&mut sim, &[]);
            assert!(sim.view().units.iter().all(|u| u.def != frigate || u.owner != ME), "still being built");
            look(&sim)
        };
        assert_eq!(look(true, 0), Some(Look::Locked));
        assert!(look(false, 0).is_some_and(|look| look != Look::Locked), "`countConstructions = 0` leaves it out");
        let room = sta_content::build_availability::flag::CAP_ROOM;
        assert_eq!(look(true, room), None, "a slot that asks for room is hidden");
        assert!(look(false, room).is_some());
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
    /// named by `STA64_TEST_A1_INSTALL`, `STA64_TEST_A2_STOCK_INSTALL` or
    /// `STA64_TEST_ROOTS_INSTALL` (read at run time, nothing committed). Only invariants are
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
                    crew_free: false,
                }];
                let label = format!("{profile:?}: {factor:?}, unused {unused}, stock {stock}");
                let items = build_items(&f, builder(&f).unwrap());
                let item = items.iter().find(|i| i.key == what).unwrap();
                assert_eq!(item.look, if pays { Look::Ready } else { Look::Poor }, "{label}");
                assert_eq!(item.cost, [price], "{label}");
                assert_eq!(build_tip_parts(&f, what, &[]).unwrap().cost[0].amount, price, "{label}");
                assert_eq!(ghost::affordable(&f, &armed), pays, "{label}");
            }
            // A race that pays no crew (`usesCrew = 0`) reads no crew cost.
            let class = f.content.as_ref().unwrap().unit(what).unwrap().crew.to_f32();
            assert!(class > 0.0);
            for (crew_free, crew) in [(false, class), (true, 0.0)] {
                Arc::make_mut(&mut f.view).cost_rules[0].crew_free = crew_free;
                let tip = build_tip_parts(&f, what, &[]).unwrap();
                let part = tip.cost.iter().find(|part| part.key == "GUI_CP_CREW_RES").unwrap();
                assert_eq!(part.amount, crew, "{profile:?}: crew free {crew_free}");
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

    /// STA64's own HUD names biomatter as the player's race does, in the strip and in costs.
    #[test]
    fn a_race_with_the_other_word_for_biomatter_reads_it_everywhere() {
        let db = ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap();
        let mut f = feed(db, Vec::new(), &[]);
        Arc::make_mut(&mut f.view).attrs.seats = vec![sta_sim::attrs::SeatView { player: f.player, race: Some("alphan".into()), ..Default::default() }];
        f.texts = Arc::new(sta_content::strings::StringTable::parse("\"GUI_RD_BIOMA_ALT_VTOOLTIP\", \"Zed moss: grows on zeds\""));
        assert_eq!(resource_model(&f).name(3), "Supply", "the ordinary word");
        f.content = Some(Arc::new(f.content.as_deref().unwrap().clone().with_alternative_biomatter(vec!["alphan".into()])));
        assert_eq!(resources(&f, [false; 4], [false; 2])[3].name, "Zed moss");
        assert_eq!(cost_text(&[0.0, 0.0, 0.0, 10.0], &resource_model(&f)), "10 Zed moss");
        f.texts = Arc::default();
        assert_eq!(resource_model(&f).name(3), "Supply", "no text for the other word");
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
        let strings = crate::shared::i18n::Strings::from_game("english", r#""GUI_CP_EVOLVE_TOOLTIP", "s", "GUI_CP_EVOLVE_VTOOLTIP", "v","#);
        assert_eq!((strings.tooltip_text(&b.tip), strings.tooltip_text(b.verbose.as_deref().unwrap())), ("s", "v"));
        assert!(grid(&f, Page::Build).iter().any(|b| matches!(b.act, Act::Build { .. })), "the same item page");
        // Evolve over Research (one button).
        let f = menu_feed(vec![menu_def("m_evolve", "station", "evolve = 1\nresearch = 1\n")], false);
        assert_eq!(openers(&f), [(0, vec!["b_evolve".to_string()])]);
        // Two classes are selected: Evolve is off, Research is not.
        let defs = vec![menu_def("m_one", "station", "evolve = 1\nresearch = 1\n"), menu_def("m_two", "station", "evolve = 1\nresearch = 1\n")];
        assert_eq!(openers(&menu_multi(defs, &["m_one", "m_two"])), [(0, vec!["b_research".to_string()])]);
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

    /// Several builders selected: the stock palette draws the Build button greyed, the other HUDs do not draw it; the
    /// same for Evolve over several classes.
    #[test]
    fn the_stock_palette_greys_the_build_button_with_several_builders_instead_of_hiding_it() {
        let defs = || vec![
            menu_def("m_build", "station", "builder_facility = 1\n"),
            menu_def("m_evolve", "station", "evolve = 1\n"), menu_def("m_evolve_two", "station", "evolve = 1\n"),
        ];
        let look = |picks: &[&str], stock: bool| -> Vec<Look> {
            let f = menu_multi(defs(), picks);
            let g = if stock { stock_grid(&f, Page::Top) } else { grid(&f, Page::Top) };
            g.into_iter().filter(|b| b.act == Act::OpenBuild).map(|b| b.look).collect()
        };
        assert_eq!(look(&["m_build"], true), [Look::Ready]);
        assert_eq!(look(&["m_build", "m_build"], true), [Look::Locked], "greyed, not hidden");
        assert!(look(&["m_build", "m_build"], false).is_empty(), "the other HUDs keep hiding it");
        // Evolve asks for one class, not for one unit.
        assert_eq!(look(&["m_evolve", "m_evolve"], true), [Look::Ready]);
        assert_eq!(look(&["m_evolve", "m_evolve_two"], true), [Look::Locked], "greyed, not hidden");
        assert!(look(&["m_evolve", "m_evolve_two"], false).is_empty(), "the other HUDs keep hiding it");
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
            // keeps Build and gets Evolve beside it (INTERIM); research wins over Build, and Evolve over research.
            let expected: Vec<&str> = if embryo || (key("evolve") && (!builds || key("research"))) {
                vec!["b_evolve"]
            } else if key("research") {
                vec!["b_research"]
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
            .map(|p| crate::render::gui_sprites::read_table(&vfs, &p))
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
        use sta_testkit::{Kind, find};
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
