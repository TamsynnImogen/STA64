# Computer player plan switching, all-out attacks and distress calls, Armada II family (PR #2472)

## Needs your check

- [?] Armada II family skirmish: a normal or hard computer seat changes its plan as its strength moves against the other computer seats' (aggressive, exploring, defensive), and late in the match goes very aggressive; compare when the originals' seats turn (#2050).
- [?] Armada II family skirmish: late in a match, or earlier for a seat far behind, every armed computer ship attacks one enemy unit its team sees, at intervals; compare the moment and the spread of targets with the originals (#2050).
- [?] Armada II family, skirmish and campaign: computer ships near an attacked unit come to its help and idle strike forces head for the attacker; compare how many come and from how far (#2050).

## Follow-ups

- [ ] The engines test whether a responder has a current target; the view does not show one, so STA64 counts a seat attack order on a live unit or a shot in the last few seconds as a target (interim).
- [ ] A distress caller that is transporting stops its transport outside missions in the engines; STA64's caller keeps transporting (and a transporting ship does not answer).
- [ ] The all-out attack's enemy list holds the units the team sees and, in the engines, also the enemy stations the team has ever seen; STA64 lists the ones it sees now (interim).
- [ ] An all-out attack also gives each own craft that cannot fight an order the engines' code calls through a table (likely a self-destruct or recycle; not established); STA64 leaves such craft alone.
- [ ] When an all-out attack finds the seat has nothing left to send, the engines send a message that takes the seat out of the game; STA64's own end rules decide instead.
- [ ] How often the engines make a crewless craft call its strike forces was not read (the call comes from the craft's own update); STA64 tries on each AI step, under the skirmish cooldown (interim).
- [x] Scouts on the scout order roam to random map points in a skirmish in the engines (a new point at the plan's `scoutRandomlyRatio` chance per step once they reach or stall at the old one, and fleeing when attacked); STA64's scout order searches near the ship for unexplored ground as a mission or player scout does. `scoutRandomlyRatio` stays unread (#2050). Done: the seat sends its plan's chance and its scouts roam (`sta_sim` `orders/a2_scout.rs`); the flight is there too, follow-ups in `odf-ai-scouting.md`.
- [ ] The tech-test switch of a race's plan (`checkTechnologyAvailable`) is taken from its Instant Action list only; the endgame, offensive and defensive lists a seat switches to keep that list's rows exempt (interim).
- [ ] The engines' "unknown" stance at setup is uninitialised memory; STA64 treats it as no stance, so the first step always loads (the race's Instant Action list again, then the stance's personality).
- [ ] The difficulty level the engines give a sixth seat kind was not named; STA64 has easy, normal and hard skirmish seats, and a mission's seats count as normal.
- [ ] Skirmish presets: the easy and hard presets' own miner and attack counts are overridden by whatever the switched plans set (`min_resource_force` and friends), as every plan load does.
- [ ] Who answers a call: the engines order every non-station craft of the seat in range that passes the tests (miners, rigs and unarmed craft included; what an unarmed craft does with the attack order was not read); STA64 orders only its warships (armed craft that are neither miners nor rigs) (interim).
- [ ] The two-seat soak of planner part 5 asserts only that plans load, calls go out and get answers; its forced-pass count counts ticks with a pass pending, not passes. Assert the normal seat's stance path and count forced passes per AI step when the soak is next touched (review of #2472).
