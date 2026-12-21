# Follow-ups from `miningRate` live-shot tail behaviour

- [?] Redirecting a freighter mid-shot to a second node of the same resource: without a per-shot target node in the snapshot record, the remaining ticks of a shot already in flight credit from the freighter's current node instead of the previous node.
- [?] First-tick hit delay and end-frame rounding of a mining-beam shot: STA64 mines from the fire tick for `lifeSpan` ticks (at least one); the original's first-hit frame and end-frame boundary are not measured.
