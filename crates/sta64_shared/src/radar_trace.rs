//! Opt-in campaign input diagnostics (#1464): what became of the commands a radar click gave. The clicks
//! themselves are logged by `ui::radar_trace`, which inserts the [`Trace`] when it is asked for.
use super::*;

/// The radar click being followed and the units still waiting for it. Written by `ui::radar_trace`; `sim_link` takes
/// out the units whose command came through.
#[derive(Resource, Default)]
pub struct Trace {
    pub source: &'static str,
    pub frame: u32,
    /// A radar click was logged this frame.
    pub clicked: bool,
    pub waiting: BTreeMap<EntityId, (PlayerId, u32, u64)>,
}

impl Trace {
    pub fn commands(&mut self, link: &mut SimLink, batch: &[Command]) {
        for command in batch.iter().filter(|c| c.player == link.player) {
            let Some(order) = command.kind.order() else {
                continue;
            };
            let (Order::Move {
                units, queue, to, ..
            }
            | Order::MoveWarp { units, queue, to, .. }) = order
            else {
                continue;
            };
            for &id in units {
                let plan = link.source.get().movement_plan(id);
                let tick = link.curr.tick + 1;
                let seq = command.seq;
                let warp = matches!(order, Order::MoveWarp { .. });
                eprintln!(
                    "radar run={} frame={} command_tick={tick} seq={seq} unit={id:?} destination={to:?} warp={warp} queued={queue} previous_target_legs={plan:?}",
                    self.source, self.frame
                );
                self.waiting.insert(id, (command.player, seq, tick));
            }
        }
    }

    pub fn observe(&mut self, before: &WorldView, after: &WorldView, events: &[SimEvent]) {
        self.waiting.retain(|&id, &mut (player, seq, tick)| {
            let status = if events.contains(&SimEvent::Rejected { player, seq }) {
                "rejected"
            } else {
                match (before.unit(id), after.unit(id)) {
                    (Some(old), Some(new)) if old.pos == new.pos => return true,
                    (Some(_), Some(_)) => "first_displacement",
                    _ => "missing",
                }
            };
            eprintln!(
                "radar frame={} tick={} clock={} unit={id:?} command_tick={tick} seq={seq} {status}",
                self.frame, after.tick, after.clock
            );
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::{Fixed, MoveStats, Sim, command::LocalRouter};

    #[test]
    fn a_queued_move_reports_the_existing_leg_and_first_change_without_affecting_the_sim() {
        let run = |enabled: bool| {
            let mut sim = Sim::new(7);
            let id = sim.spawn(
                0,
                SimVec3::ZERO,
                (Fixed::ZERO, Fixed::ONE),
                MoveStats::from_f32(140., 100., 1., 1., 1.),
            );
            let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
            let mut trace = Trace::default();
            let a = SimVec3::from_f32([0., 0., 800.]);
            let b = SimVec3::from_f32([100., 0., 800.]);
            for (to, queue) in [(a, false), (b, true)] {
                link.submit(CommandKind::Order(Order::Move {
                    units: vec![id],
                    to,
                    queue,
                    mode: None,
                }));
                link.tick_traced(enabled.then_some(&mut trace)).unwrap();
                let (target, legs) = link.source.get().movement_plan(id).unwrap();
                assert_eq!(target, Some(a));
                assert_eq!(legs, if queue { std::slice::from_ref(&b) } else { &[] });
            }
            for _ in 0..10 {
                link.tick_traced(enabled.then_some(&mut trace)).unwrap();
            }
            assert_ne!(link.curr.unit(id).unwrap().pos, SimVec3::ZERO);
            assert!(trace.waiting.is_empty());
            link.curr.digest
        };
        assert_eq!(run(false), run(true));
    }
}
