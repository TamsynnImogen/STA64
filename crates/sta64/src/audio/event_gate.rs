//! How a request for an `events.dat` event on [`Bus::Voice`](crate::sim_link::Bus::Voice) is
//! admitted, the Armada II event audio rules (read from the executable, static; the Fleet
//! Operations hooks keep them):
//!
//! - **`TriggerInterval`**: an event plays at most once per interval (default one second),
//!   counted per event and shared by every unit and every caller.
//! - **`Voice`** on (the default): the lines asked for in one frame are sorted by
//!   `SoundPriority`, highest first. If no voice line plays, the first one starts; the others
//!   (and every line while a voice line plays) wait at the back of a queue for priority 1, at
//!   its front for priority 2, and are dropped for priority 0. When the voice line ends, the
//!   front of the queue starts.
//! - **`Voice 0`**: the single effect slot; dropped while another such line plays.
//!
//! A request that names no event (a file) keeps the plain rule: dropped while a voice line plays.
//!
//! Pure: the caller says whether a voice line plays and how long an effect line lasts, so tests
//! need no mixer.

use std::collections::{HashMap, VecDeque};

/// What the events table says about an event; see `sta_assets::audio::Event`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventInfo {
    /// The event's place in the table: the key its interval is counted under.
    pub id: usize,
    pub voice: bool,
    pub priority: i32,
    pub interval: f32,
    pub global: bool,
}

/// A line asked for: the event, and the race whose lines it plays (`None`: the local player's).
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub name: String,
    pub race: Option<String>,
}

impl From<&str> for Said {
    fn from(name: &str) -> Self {
        Said { name: name.to_owned(), race: None }
    }
}

/// A line waiting for the voice slot.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub said: Said,
    pub since: f64,
}

/// What to do with a request now.
#[derive(Debug, Clone, PartialEq)]
pub enum Admit {
    /// Start it on the voice slot.
    Voice(Said),
    /// Start it on the effect slot.
    Effect(Said),
}

#[derive(Debug, Default)]
pub struct EventGate {
    last: HashMap<usize, f64>,
    waiting: VecDeque<Waiting>,
    effect_until: f64,
}

impl EventGate {
    /// INTERIM: the engine ages waiting lines and drops old ones, but the limit is not read yet
    /// (not measured); a line older than this is dropped instead of starting late.
    pub const WAIT_LIMIT: f64 = 10.0;

    /// Whether the event may trigger at `now` (its interval has passed); records it if so.
    pub fn trigger(&mut self, now: f64, info: &EventInfo) -> bool {
        if self.last.get(&info.id).is_some_and(|&t| now - t < f64::from(info.interval)) {
            return false;
        }
        self.last.insert(info.id, now);
        true
    }

    /// One frame: the event requests that passed [`EventGate::trigger`], in the order asked,
    /// and whether a voice line plays. Returns what to start; effect lines the caller starts
    /// must be reported with [`EventGate::effect_started`].
    pub fn frame(&mut self, now: f64, voice_busy: bool, requests: Vec<(Said, EventInfo)>) -> Vec<Admit> {
        let mut out = Vec::new();
        let mut voices = Vec::new();
        for (said, info) in requests {
            if info.voice {
                voices.push((said, info.priority));
            } else if now >= self.effect_until {
                // Held until the caller knows its length; nothing else takes the slot this frame.
                self.effect_until = f64::INFINITY;
                out.push(Admit::Effect(said));
            }
        }
        self.waiting.retain(|w| now - w.since <= Self::WAIT_LIMIT);
        // Stable: equal priorities keep the order they were asked in.
        voices.sort_by_key(|(_, p)| std::cmp::Reverse(*p));
        let mut voices = voices.into_iter();
        if !voice_busy {
            if let Some((said, _)) = voices.next() {
                out.push(Admit::Voice(said));
            } else if let Some(w) = self.waiting.pop_front() {
                out.push(Admit::Voice(w.said));
            }
        }
        // A collected batch is filed in priority order, so the front-pushes run back to front to
        // keep the highest one first.
        let rest: Vec<_> = voices.collect();
        for (said, _) in rest.iter().filter(|(_, p)| *p == 1) {
            self.waiting.push_back(Waiting { said: said.clone(), since: now });
        }
        for (said, _) in rest.iter().filter(|(_, p)| *p >= 2).rev() {
            self.waiting.push_front(Waiting { said: said.clone(), since: now });
        }
        out
    }

    /// An effect line started at `now` and lasts `seconds` (`None`: it did not start).
    pub fn effect_started(&mut self, now: f64, seconds: Option<f32>) {
        self.effect_until = seconds.map_or(now, |s| now + f64::from(s));
    }

    /// The voice bus was stopped (a cutscene starts): nothing waiting starts afterwards.
    pub fn clear(&mut self) {
        self.waiting.clear();
        self.effect_until = 0.0;
    }

    pub fn waiting(&self) -> impl Iterator<Item = &str> {
        self.waiting.iter().map(|w| w.said.name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: usize, voice: bool, priority: i32) -> EventInfo {
        EventInfo { id, voice, priority, interval: 1.0, global: false }
    }

    fn req(name: &str, i: EventInfo) -> (Said, EventInfo) {
        (name.into(), i)
    }

    #[test]
    fn trigger_interval_is_per_event_and_shared() {
        let mut g = EventGate::default();
        let a = EventInfo { interval: 5.0, ..info(3, true, 1) };
        // Two units, the same event inside the interval: one play.
        assert!(g.trigger(0.0, &a));
        assert!(!g.trigger(4.9, &a));
        // Another event is on its own clock.
        assert!(g.trigger(1.0, &info(4, true, 1)));
        assert!(g.trigger(5.0, &a));
    }

    #[test]
    fn voice_priorities_drop_queue_back_and_front() {
        let mut g = EventGate::default();
        // A voice line plays: priority 0 is dropped, 1 waits at the back, 2 at the front.
        let out = g.frame(0.0, true, vec![req("p1a", info(1, true, 1)), req("p0", info(2, true, 0)), req("p2", info(3, true, 2)), req("p1b", info(4, true, 1))]);
        assert!(out.is_empty());
        assert_eq!(g.waiting().collect::<Vec<_>>(), ["p2", "p1a", "p1b"]);
        // The slot frees: the front starts, one per frame.
        assert_eq!(g.frame(1.0, false, vec![]), [Admit::Voice("p2".into())]);
        assert_eq!(g.frame(2.0, false, vec![]), [Admit::Voice("p1a".into())]);
    }

    #[test]
    fn a_free_slot_takes_the_frames_highest_priority() {
        let mut g = EventGate::default();
        let out = g.frame(0.0, false, vec![req("low", info(1, true, 1)), req("high", info(2, true, 2)), req("none", info(3, true, 0))]);
        assert_eq!(out, [Admit::Voice("high".into())]);
        assert_eq!(g.waiting().collect::<Vec<_>>(), ["low"], "priority 0 is dropped, 1 waits");
    }

    #[test]
    fn effect_slot_drops_while_busy() {
        let mut g = EventGate::default();
        assert_eq!(g.frame(0.0, false, vec![req("fx1", info(1, false, 2))]), [Admit::Effect("fx1".into())]);
        g.effect_started(0.0, Some(2.0));
        // Dropped, not queued, whatever its priority; the voice slot is separate.
        assert_eq!(g.frame(1.0, false, vec![req("fx2", info(2, false, 2)), req("v", info(3, true, 0))]), [Admit::Voice("v".into())]);
        assert_eq!(g.waiting().count(), 0);
        assert_eq!(g.frame(2.0, true, vec![req("fx3", info(4, false, 0))]), [Admit::Effect("fx3".into())]);
    }

    #[test]
    fn waiting_lines_expire_and_clear() {
        let mut g = EventGate::default();
        g.frame(0.0, true, vec![req("old", info(1, true, 1))]);
        assert!(g.frame(EventGate::WAIT_LIMIT + 0.1, false, vec![]).is_empty());
        g.frame(20.0, true, vec![req("cut", info(1, true, 2))]);
        g.clear();
        assert!(g.frame(20.1, false, vec![]).is_empty());
    }
}
