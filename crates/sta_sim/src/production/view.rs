//! Immutable production presentation, derived from persisted queue/site records.
//! This optional `WorldSource` view leaves serialized `WorldView` unchanged.

use super::{Production, job_ticks, launch, orbit, research};
use crate::{command::BuildQueueId, world::Entities};
use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, Vec3};
use std::collections::BTreeMap;

/// A producer's ordered queue and current site, ascending builder id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionView {
    pub builder: EntityId,
    pub jobs: Vec<ProductionJobView>,
    pub site: Option<ConstructionSiteView>,
    /// A yard's aperture during the interval between build and release.
    pub portal: Option<LaunchPortalView>,
    pub research: Option<ResearchView>,
    pub officer_upgrades: Option<OfficerUpgradeView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfficerUpgradeView {
    pub completed: u32,
    /// How many more upgrades may enter the queue now.
    pub remaining: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchBlock {
    AlreadyResearched,
    Queued,
    NoSlot,
    Prerequisite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResearchPodView {
    pub entity: EntityId,
    pub slot: usize,
    pub axes: [Vec3; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchView {
    pub build_slots: Option<Vec<(usize, ContentKey)>>,
    pub unavailable: Vec<(ContentKey, ResearchBlock)>,
    pub pods: Vec<ResearchPodView>,
    pub active_axes: Option<[Vec3; 3]>,
    pub replacing: Option<EntityId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchPortalView {
    pub def: ContentKey,
    pub pos: Vec3,
    pub heading: (Fixed, Fixed),
    pub open: Fixed,
}

/// Only a paid, started head is an actual in-yard hull.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionJobView {
    /// Real queue entries have an id; construction site previews do not.
    pub queue_id: Option<BuildQueueId>,
    pub def: ContentKey,
    pub progress: Fixed,
    pub paid: bool,
    pub started: bool,
}

/// Precise pose from the same launch/deployment geometry production uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructionSiteView {
    pub def: ContentKey,
    pub pos: Vec3,
    pub heading: (Fixed, Fixed),
    /// A welded station has a real id; a pending deploy or in-yard hull does
    /// not. Renderers must not invent simulation ids for these previews.
    pub entity: Option<EntityId>,
}

fn progress(done: u64, ticks: u64) -> Fixed {
    let ticks = ticks.max(1);
    Fixed::from_bits(((u128::from(done.min(ticks)) << 32) / u128::from(ticks)) as i64)
}

impl Production {
    pub(crate) fn view(&self, db: &ContentDb, units: &Entities) -> Vec<ProductionView> {
        let mut rows = BTreeMap::new();
        for (builder, queue) in self.queues.iter() {
            let Some(unit) = units.get(builder) else {
                continue;
            };
            let jobs: Vec<_> = queue
                .iter()
                .map(|job| ProductionJobView {
                    queue_id: Some(job.id),
                    def: job.def,
                    progress: progress(job.done, job_ticks(db, job, self.build_time_factor())),
                    paid: job.paid,
                    started: job.started,
                })
                .collect();
            if jobs.is_empty() {
                continue;
            }
            let launch = db.unit(unit.def).and_then(|builder| db.launch_wormhole(builder).map(|gate| (builder, gate)));
            let portal = launch.and_then(|(builder, gate)| {
                let head = queue.first().filter(|job| job.started)?;
                let elapsed = head.done.checked_sub(job_ticks(db, head, self.build_time_factor()))?;
                let out = launch::through_wormhole(builder, unit.pos, unit.heading);
                Some(LaunchPortalView { def: gate.key, pos: out.pos, heading: out.heading, open: progress(elapsed, gate.wormhole_open_ticks()) })
            });
            let mut research = db.unit(unit.def).filter(|d| !d.research_slots.is_empty() || !d.research_build.is_empty())
                .map(|def| self.research_view(db, units, unit, def));
            let site = jobs
                .first()
                .filter(|job| job.started && job.paid && launch.is_none()
                    && db.unit(job.def).is_none_or(|d| d.a1_officer_upgrade_gain.is_none()))
                .and_then(|job| {
                    let (pos, heading) =
                        db.unit(unit.def).map_or((unit.pos, unit.heading), |def| {
                            if def.is_evolver() {
                                return (unit.pos, unit.heading);
                            }
                            let out = launch::from_yard(db, def, db.unit(job.def).map_or(Fixed::ZERO, |d| d.radius), unit.pos, unit.heading);
                            (out.pos, out.heading)
                        });
                    let (pos, heading) = if let Some(builder_def) = db.unit(unit.def)
                        && let Some(product) = db.unit(job.def).filter(|d| research::external_pod(db, builder_def, d))
                    {
                        let slot = self.completed_slot(db, units, builder, builder_def, product)?;
                        let (pos, heading, axes) = research::pose(unit, builder_def, slot.slot)?;
                        let research = research.as_mut().expect("research station");
                        research.active_axes = Some(axes);
                        research.replacing = slot.replacing;
                        (pos, heading)
                    } else {
                        (pos, heading)
                    };
                    Some(ConstructionSiteView { def: job.def, pos, heading, entity: None })
                });
            rows.insert(
                builder,
                ProductionView {
                    builder,
                    jobs,
                    site,
                    portal,
                    research,
                    officer_upgrades: db.unit(unit.def).and_then(|d| self.officer_upgrade_view(unit, d)),
                },
            );
        }
        for (builder, deploy) in self.deploys.iter() {
            if units.get(builder).is_none() {
                continue;
            }
            let heading = if db.unit(deploy.def).is_some_and(orbit::is_orbital) {
                let (planets, _) = orbit::from_entities(db, units);
                orbit::owner(&planets, deploy.at).map_or((Fixed::ZERO, Fixed::ONE), |p| {
                    orbit::slot(&p, deploy.at).heading
                })
            } else {
                super::site::cardinal_heading(deploy.turns)
            };
            rows.insert(
                builder,
                ProductionView {
                    builder,
                    jobs: vec![ProductionJobView {
                        queue_id: None,
                        def: deploy.def,
                        progress: Fixed::ZERO,
                        paid: deploy.paid,
                        started: false,
                    }],
                    site: Some(ConstructionSiteView {
                        def: deploy.def,
                        pos: deploy.at,
                        heading,
                        entity: None,
                    }),
                    portal: None,
                    research: None,
                    officer_upgrades: None,
                },
            );
        }
        for (id, weld) in self.welds.iter() {
            let Some(unit) = units.get(id) else { continue };
            // A live station keeps welding after its constructor dies. Keep
            // that site; consumers use the child's owner/visibility then.
            rows.insert(
                weld.builder,
                ProductionView {
                    builder: weld.builder,
                    jobs: vec![ProductionJobView {
                        queue_id: None,
                        def: unit.def,
                        progress: progress(weld.done, weld.ticks),
                        paid: true,
                        started: true,
                    }],
                    site: Some(ConstructionSiteView {
                        def: unit.def,
                        pos: unit.pos,
                        heading: unit.heading,
                        entity: Some(id),
                    }),
                    portal: None,
                    research: None,
                    officer_upgrades: None,
                },
            );
        }
        for unit in units.iter() {
            if rows.contains_key(&unit.id) { continue; }
            let Some(def) = db.unit(unit.def) else { continue; };
            let officer_upgrades = self.officer_upgrade_view(unit, def);
            let research = (!def.research_slots.is_empty() || !def.research_build.is_empty()).then(|| self.research_view(db, units, unit, def))
                .filter(|r| !r.unavailable.is_empty() || !r.pods.is_empty());
            if research.is_some() || officer_upgrades.is_some() {
                rows.insert(unit.id, ProductionView {
                    builder: unit.id, jobs: Vec::new(), site: None, portal: None, research, officer_upgrades,
                });
            }
        }
        rows.into_values().collect()
    }
}
