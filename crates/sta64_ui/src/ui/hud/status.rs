//! Selection-scoped production and cargo presentation for the HUD.
//! The simulation owns these values; this module neither predicts work nor
//! issues commands. Keep this feed separate from `HudFeed` so external frame
//! runs can continue to supply their existing world-only feed.

use bevy::prelude::{DetectChanges, Resource};
use sta_sim::command::BuildQueueId;
use sta_sim::economy::view::CargoView;
use sta_sim::production::view::ProductionView;
use sta_sim::{ContentKey, Fixed};

use super::ExternalFeed;
use super::model::HudFeed;
use crate::sim_link::SimLink;

/// Optional records from the same tick as `HudFeed::view`. Empty data means
/// unavailable, never zero. The runtime copies `SimLink`'s immutable views.
#[derive(Resource, Default, Clone)]
pub(crate) struct StatusFeed {
    pub production: Vec<ProductionView>,
    pub cargo: Vec<CargoView>,
    /// Resource-node amounts (UI-48's dilithium and planet-metal bars).
    pub nodes: Vec<sta_sim::economy::view::NodeView>,
    /// UI-48: units with damaged or switched-off systems; the rest are whole and on.
    pub systems: Vec<sta_sim::combat::damage::SystemView>,
}

/// The stock slot a selected resource node yields. A harvestable latinum
/// field names its slot through its class, as in the simulation.
pub(super) fn node_slot(def: &sta_content::UnitDef) -> Option<usize> {
    if !sta_sim::world::EntityKind::mineable_def(def) {
        return None;
    }
    let slot = if def.class.0 == "latinum" { 1 } else { def.resource.unwrap_or(0) };
    (usize::from(slot) < sta_content::resources::SLOTS).then_some(usize::from(slot))
}

pub(super) fn node_status(feed: Option<&StatusFeed>, id: sta_sim::EntityId) -> Option<&sta_sim::economy::view::NodeView> {
    feed?.nodes.iter().find(|node| node.entity == id)
}

pub(super) fn node_fraction(feed: Option<&StatusFeed>, id: sta_sim::EntityId) -> f32 {
    match node_status(feed, id) {
        Some(n) if !n.infinite && n.start > Fixed::ZERO => {
            (n.amount.to_f32() / n.start.to_f32()).clamp(0.0, 1.0)
        }
        Some(n) if !n.infinite => 0.0,
        _ => 1.0,
    }
}

pub(super) fn population_text(feed: &HudFeed, id: sta_sim::EntityId) -> Option<String> {
    if !crate::shared::selection::target_seen(&feed.view, Some(feed.player), id) {
        return None;
    }
    let db = feed.content.as_deref()?;
    let def = db.unit(feed.view.unit(id)?.def)?;
    if def.planet_role != Some(sta_content::PlanetRole::Producer) {
        return None;
    }
    // An uncolonized planet need not have a colony row. Its cap is still data.
    let (current, cap) = match feed.view.colonies.binary_search_by_key(&id, |row| row.id) {
        Ok(i) => {
            let row = &feed.view.colonies[i];
            (row.population, row.max_population)
        }
        Err(_) => (Fixed::ZERO, db.rules().population()?.cap(def.planet_max_population)),
    };
    let whole = |n: Fixed| n.to_bits() / Fixed::ONE.to_bits();
    Some(crate::shared::i18n::trf("Population {0}/{1}", &[&whole(current), &whole(cap)]))
}

/// Keep optional status at the same simulation tick as the regular HUD feed.
/// External frame feeds and ended games must not inherit the last game's rows.
///
/// `link.production()`/`.cargo()`/`.nodes()`/`.systems()` are refreshed once a sim tick (their own
/// doc comments), so between ticks they hold the exact bytes they held last frame; the render
/// frame rate is well above the sim's, so most calls would otherwise re-clone the same rows
/// (`ProductionView` owns a `Vec` of its own per producer) for nothing. Keyed on the tick `curr`
/// is at, so a tick that runs the sim backwards (a restart) still re-syncs, and on a new link (a
/// new match may start at the tick the last one was at).
pub(super) fn sync(
    link: Option<bevy::prelude::Res<SimLink>>,
    external: Option<bevy::prelude::Res<ExternalFeed>>,
    mut feed: bevy::prelude::ResMut<StatusFeed>,
    mut synced: bevy::prelude::Local<Option<u64>>,
) {
    if external.is_some() || link.is_none() {
        *synced = None;
        feed.production.clear();
        feed.cargo.clear();
        feed.nodes.clear();
        feed.systems.clear();
    } else if let Some(link) = link {
        let tick = link.curr().tick;
        if link.is_added() || *synced != Some(tick) {
            *synced = Some(tick);
            feed.nodes.clear();
            feed.nodes.extend_from_slice(link.nodes());
            feed.systems.clear();
            feed.systems.extend_from_slice(link.systems());
            feed.production.clear();
            feed.production.extend_from_slice(link.production());
            feed.cargo.clear();
            feed.cargo.extend_from_slice(link.cargo());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobState {
    /// The paid, started head is the active build.
    Building,
    /// The head has not yet been paid and cannot progress.
    AwaitingResources,
    /// A later job, or a paid head waiting for deployment.
    Queued,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QueueItem {
    pub queue_id: Option<BuildQueueId>,
    pub def: ContentKey,
    pub odf: Option<String>,
    pub model: Option<String>,
    pub name: String,
    pub state: JobState,
    /// Progress is meaningful only for the started, paid head.
    pub progress: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CargoStatus {
    pub amount: Fixed,
    pub capacity: Fixed,
    pub resource: Option<u8>,
    /// The resource last carried, also with an empty hold.
    pub carried: Option<u8>,
    /// Traded crew, which has no resource slot.
    pub crew: bool,
    pub fraction: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SelectedStatus {
    /// The stock construction rig exposes its site progress on the medium card.
    pub construction_rig: bool,
    /// The selected object's own construction progress, including welded
    /// stations. `UnitView` is authoritative even after its builder dies.
    pub construction: Option<f32>,
    /// Only the local player's selected producer exposes its queue.
    pub queue: Vec<QueueItem>,
    /// The hold of the selected mining craft or cargo ship. Whose holds show is the game's rule
    /// ([`super::cargo_label::shows_every_owner`]).
    pub cargo: Option<CargoStatus>,
}

fn fraction(value: Fixed) -> f32 {
    value.to_f32().clamp(0.0, 1.0)
}

/// Return details only for one live selected object. A group selection has no
/// single queue or hold to display, and stale/missing ids carry no status.
pub(crate) fn selected(feed: &HudFeed, source: &StatusFeed) -> SelectedStatus {
    let units = feed.selected_units();
    let [unit] = units.as_slice() else {
        return SelectedStatus::default();
    };
    if !feed
        .view
        .visible_to(feed.player)
        .iter()
        .any(|seen| seen.id == unit.id)
    {
        return SelectedStatus::default();
    }
    let mut out = SelectedStatus {
        construction_rig: feed.def(unit).is_some_and(|def| def.class.0 == "constructionrig"),
        construction: unit.progress.filter(|p| *p < Fixed::ONE).map(fraction),
        ..Default::default()
    };
    let own = unit.owner == feed.player;
    if own || feed.content.as_deref().is_some_and(|db| super::cargo_label::shows_every_owner(db.profile())) {
        out.cargo = source.cargo.iter().find(|c| c.entity == unit.id).map(|c| {
            let capacity = c.capacity.to_f32();
            CargoStatus {
                amount: c.amount,
                capacity: c.capacity,
                resource: c.resource,
                carried: c.carried,
                crew: c.crew,
                fraction: if capacity > 0.0 {
                    (c.amount.to_f32() / capacity).clamp(0.0, 1.0)
                } else {
                    0.0
                },
            }
        });
    }
    if !own {
        return out;
    }
    if let Some(producer) = source.production.iter().find(|p| p.builder == unit.id) {
        out.queue = producer
            .jobs
            .iter()
            .enumerate()
            .map(|(index, job)| {
                let def = feed.content.as_deref().and_then(|db| db.unit(job.def));
                let active = index == 0 && job.paid && job.started;
                QueueItem {
                    queue_id: job.queue_id,
                    def: job.def,
                    odf: def.map(|d| d.odf.clone()),
                    model: def.map(|d| d.model.clone()),
                    name: def.map_or_else(
                        || format!("#{}", job.def.0),
                        |d| {
                            crate::shared::craft_names::localized(d, &feed.texts, &d.odf).to_owned()
                        },
                    ),
                    state: if active {
                        JobState::Building
                    } else if index == 0 && !job.paid {
                        JobState::AwaitingResources
                    } else {
                        JobState::Queued
                    },
                    progress: active.then(|| fraction(job.progress)),
                }
            })
            .collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::ContentDb;
    use sta_sim::production::view::ProductionJobView;
    use sta_sim::view::UnitFlags;
    use sta_sim::{EntityId, PlayerId, UnitView, Vec3, WorldView};

    use super::*;

    fn unit(id: u32, owner: u8, progress: Option<Fixed>) -> UnitView {
        UnitView {
            id: EntityId(id),
            def: ContentKey::NONE,
            owner: PlayerId(owner),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE, Fixed::ONE],
            shields: [[Fixed::ZERO; 2]; 4],
            flags: UnitFlags::SELECTABLE,
            progress,
            crew: None,
            energy: None,
            autonomy: None,
        }
    }

    fn feed(units: Vec<UnitView>, selected: Vec<EntityId>) -> HudFeed {
        HudFeed {
            view: Arc::new(WorldView {
                units,
                ..Default::default()
            }),
            player: PlayerId(1),
            selected,
            content: Some(Arc::new(ContentDb::builder().build().unwrap())),
            weapon_waits: Default::default(),
            production: Vec::new(),
            names: Default::default(),
            texts: Default::default(),
        }
    }

    #[test]
    fn queue_keeps_order_and_distinguishes_active_from_waiting() {
        let feed = feed(vec![unit(1, 1, None)], vec![EntityId(1)]);
        let source = StatusFeed {
            production: vec![ProductionView {
                portal: None,
                research: None,
                officer_upgrades: None,
                builder: EntityId(1),
                jobs: vec![
                    ProductionJobView {
                        queue_id: Some(BuildQueueId(1)),
                        def: ContentKey(11),
                        progress: Fixed::from_f64(0.4),
                        paid: true,
                        started: true,
                    },
                    ProductionJobView {
                        queue_id: Some(BuildQueueId(2)),
                        def: ContentKey(12),
                        progress: Fixed::ZERO,
                        paid: false,
                        started: false,
                    },
                ],
                site: None,
            }],
            ..Default::default()
        };
        let rows = selected(&feed, &source).queue;
        assert_eq!(
            rows.iter().map(|r| r.def).collect::<Vec<_>>(),
            [ContentKey(11), ContentKey(12)]
        );
        assert_eq!(rows[0].state, JobState::Building);
        assert!((rows[0].progress.unwrap() - 0.4).abs() < 0.001);
        assert_eq!(rows[1].state, JobState::Queued);
        assert_eq!(rows[1].progress, None);
    }

    #[test]
    fn idle_cargo_and_unfinished_station_use_live_values() {
        let source = StatusFeed {
            cargo: vec![CargoView {
                entity: EntityId(2),
                amount: Fixed::ZERO,
                capacity: Fixed::from_int(500),
                resource: None,
                carried: None,
                crew: false,
            }],
            ..Default::default()
        };
        let miner = feed(vec![unit(2, 1, None)], vec![EntityId(2)]);
        let cargo = selected(&miner, &source).cargo.unwrap();
        assert_eq!(
            (cargo.amount, cargo.capacity, cargo.resource, cargo.fraction),
            (Fixed::ZERO, Fixed::from_int(500), None, 0.0)
        );

        let station = feed(
            vec![unit(3, 1, Some(Fixed::from_f64(0.3)))],
            vec![EntityId(3)],
        );
        assert!((selected(&station, &source).construction.unwrap() - 0.3).abs() < 0.001);
    }

    #[test]
    fn enemy_and_group_selection_hide_private_status() {
        let source = StatusFeed {
            production: vec![ProductionView {
                portal: None,
                research: None,
                officer_upgrades: None,
                builder: EntityId(1),
                jobs: vec![ProductionJobView {
                    queue_id: Some(BuildQueueId(1)),
                    def: ContentKey(11),
                    progress: Fixed::ZERO,
                    paid: false,
                    started: false,
                }],
                site: None,
            }],
            cargo: vec![CargoView {
                entity: EntityId(1),
                amount: Fixed::from_int(5),
                capacity: Fixed::from_int(10),
                resource: Some(0),
                carried: Some(0),
                crew: false,
            }],
                nodes: Vec::new(),
                systems: Vec::new(),
        };
        let enemy = feed(
            vec![unit(1, 2, Some(Fixed::from_f64(0.2)))],
            vec![EntityId(1)],
        );
        let shown = selected(&enemy, &source);
        assert!(shown.queue.is_empty());
        assert!(shown.cargo.is_none());
        assert!(shown.construction.is_some());
        let group = feed(
            vec![unit(1, 1, None), unit(2, 1, None)],
            vec![EntityId(1), EntityId(2)],
        );
        assert_eq!(selected(&group, &source), SelectedStatus::default());
    }

    #[test]
    fn another_players_hold_shows_in_the_armada_two_family_only_and_its_queue_never() {
        use sta_content::Profile;
        let source = StatusFeed {
            production: vec![ProductionView {
                portal: None,
                research: None,
                officer_upgrades: None,
                builder: EntityId(1),
                jobs: vec![ProductionJobView {
                    queue_id: Some(BuildQueueId(1)),
                    def: ContentKey(11),
                    progress: Fixed::ZERO,
                    paid: false,
                    started: false,
                }],
                site: None,
            }],
            cargo: vec![CargoView {
                entity: EntityId(1),
                amount: Fixed::from_int(5),
                capacity: Fixed::from_int(10),
                resource: Some(0),
                carried: Some(0),
                crew: false,
            }],
            ..Default::default()
        };
        for (profile, shows) in [
            (Profile::Sta1Classic, false), (Profile::Sta2Classic, true), (Profile::Fo3, true),
            (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, false),
        ] {
            let mut enemy = feed(vec![unit(1, 2, None)], vec![EntityId(1)]);
            enemy.content = Some(Arc::new(ContentDb::builder().profile(profile).features(profile.features()).build().unwrap()));
            let shown = selected(&enemy, &source);
            assert_eq!(shown.cargo.map(|cargo| cargo.amount), shows.then(|| Fixed::from_int(5)), "{profile:?}");
            assert!(shown.queue.is_empty(), "{profile:?}");
        }
    }

    #[test]
    fn selected_enemy_lost_to_fog_has_no_live_construction_status() {
        let source = StatusFeed::default();
        let mut enemy = feed(
            vec![unit(1, 2, Some(Fixed::from_f64(0.2)))],
            vec![EntityId(1)],
        );
        assert!(selected(&enemy, &source).construction.is_some());
        let mut hidden = (*enemy.view).clone();
        hidden.visibility = vec![(PlayerId(1), Vec::new())];
        enemy.view = Arc::new(hidden);
        assert_eq!(selected(&enemy, &source), SelectedStatus::default());
    }
}
