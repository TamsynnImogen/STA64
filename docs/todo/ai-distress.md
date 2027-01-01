# Computer player plan switching, all-out attacks and distress calls, Armada II family (PR #2472)

## Follow-ups

- [x] Scouts on the scout order roam to random map points in a skirmish in the engines (a new point at the plan's `scoutRandomlyRatio` chance per step once they reach or stall at the old one, and fleeing when attacked); STA64's scout order searches near the ship for unexplored ground as a mission or player scout does. `scoutRandomlyRatio` stays unread (#2050). Done: the seat sends its plan's chance and its scouts roam (`sta_sim` `orders/a2_scout.rs`); the flight is there too, follow-ups in `odf-ai-scouting.md`.
