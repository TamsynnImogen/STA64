# Computer player plan switching, all-out attacks and distress calls, Armada II family (PR #2472)

## Follow-ups

- [ ] A distress caller that is transporting stops its transport outside missions in the engines; STA64's caller keeps transporting (and a transporting ship does not answer).
- [ ] The all-out attack's enemy list holds the units the team sees and, in the engines, also the enemy stations the team has ever seen; STA64 lists the ones it sees now (interim).
- [ ] An all-out attack also gives each own craft that cannot fight an order the engines' code calls through a table (likely a self-destruct or recycle; not established); STA64 leaves such craft alone.
- [x] Scouts on the scout order roam to random map points in a skirmish in the engines (a new point at the plan's `scoutRandomlyRatio` chance per step once they reach or stall at the old one, and fleeing when attacked); STA64's scout order searches near the ship for unexplored ground as a mission or player scout does. `scoutRandomlyRatio` stays unread (#2050). Done: the seat sends its plan's chance and its scouts roam (`sta_sim` `orders/a2_scout.rs`); the flight is there too, follow-ups in `odf-ai-scouting.md`.
- [ ] Who answers a call: the engines order every non-station craft of the seat in range that passes the tests (miners, rigs and unarmed craft included; what an unarmed craft does with the attack order was not read); STA64 orders only its warships (armed craft that are neither miners nor rigs) (interim).
- [ ] The two-seat soak of planner part 5 asserts only that plans load, calls go out and get answers; its forced-pass count counts ticks with a pass pending, not passes. Assert the normal seat's stance path and count forced passes per AI step when the soak is next touched (review of #2472).
