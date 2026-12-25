//! The seat a local MCP client may play, as the link carries it: who holds it, and the orders on their way.
//! The transport and the answers are `mcp`'s.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::{PlayerId, SimEvent, Tick};

pub(crate) const LEASE_TIME: Duration = Duration::from_secs(90);
const QUEUE_LIMIT: usize = 32;

struct Lease {
    id: String,
    expires: Instant,
}

/// Owned by an eligible live SimLink, so a new map never inherits a lease.
pub(crate) struct SeatControl {
    pub(crate) player: PlayerId,
    pub(crate) bounds: (sta_sim::Vec3, sta_sim::Vec3),
    lease: Option<Lease>,
    next_seq: u32,
    pending: Vec<Command>,
    pub(crate) results: VecDeque<Value>,
}

impl SeatControl {
    pub(crate) fn new(player: PlayerId, bounds: (sta_sim::Vec3, sta_sim::Vec3)) -> Self {
        Self {
            player,
            bounds,
            lease: None,
            next_seq: 0,
            pending: Vec::new(),
            results: VecDeque::new(),
        }
    }

    pub(crate) fn claimed(&self) -> bool {
        self.lease.is_some()
    }

    pub(crate) fn claim(&mut self, now: Instant) -> Result<String, String> {
        if self.claimed() {
            return Err("This seat is already controlled by a connected MCP client.".into());
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| "Could not generate a seat lease.")?;
        let id = format!("{:032x}", u128::from_le_bytes(bytes));
        self.lease = Some(Lease {
            id: id.clone(),
            expires: now + LEASE_TIME,
        });
        self.results.clear();
        Ok(id)
    }

    pub(crate) fn authorize(&mut self, id: Option<&str>, now: Instant) -> Result<(), String> {
        let Some(lease) = &mut self.lease else {
            return Err("No active seat lease. Claim the seat first.".into());
        };
        if id != Some(lease.id.as_str()) || lease.expires <= now {
            return Err("This seat lease is no longer valid. Claim the seat again.".into());
        }
        lease.expires = now + LEASE_TIME;
        Ok(())
    }

    pub(crate) fn release(&mut self) -> bool {
        let was_claimed = self.lease.take().is_some();
        self.pending.clear();
        self.results.clear();
        was_claimed
    }

    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        if self
            .lease
            .as_ref()
            .is_some_and(|lease| lease.expires <= now)
        {
            self.release()
        } else {
            false
        }
    }

    pub(crate) fn enqueue(&mut self, order: Order) -> Result<u32, String> {
        if self.pending.len() >= QUEUE_LIMIT {
            return Err(
                "The seat's order queue is full. Let the match advance before retrying.".into(),
            );
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.pending.push(Command {
            player: self.player,
            seq,
            kind: CommandKind::Order(order),
        });
        Ok(seq)
    }

    /// Match setup may already have queued a speed choice for this seat.
    pub(crate) fn reserve_setup_sequence(&mut self, next: u32) {
        self.next_seq = self.next_seq.max(next);
    }

    /// Drop controller commands already in the local router at handoff and
    /// apply the MCP player's orders in the ordinary tick/replay batch.
    pub(crate) fn merge_orders(&mut self, batch: &mut Vec<Command>) -> Vec<u32> {
        if !self.claimed() {
            return Vec::new();
        }
        // A tick-zero claim may precede the first batch. GameSpeed belongs to
        // session setup and must survive handoff, including in the replay.
        batch.retain(|command| command.player != self.player || matches!(command.kind, CommandKind::GameSpeed(_)));
        let submitted = self.pending.iter().map(|command| command.seq).collect();
        batch.append(&mut self.pending);
        batch.sort_by_key(Command::sort_key);
        submitted
    }

    pub(crate) fn record_results(&mut self, tick: Tick, submitted: Vec<u32>, events: &[SimEvent]) {
        for seq in submitted {
            let rejected = events.iter().any(|event| matches!(event,
                SimEvent::Rejected { player, seq: rejected } if *player == self.player && *rejected == seq));
            if self.results.len() == QUEUE_LIMIT {
                self.results.pop_front();
            }
            self.results
                .push_back(json!({ "sequence": seq, "tick": tick, "accepted": !rejected }));
        }
    }
}
