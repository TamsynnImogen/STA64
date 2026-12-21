# Roots evolution builds, ship death switch and tech-tree bypass (PR #2408)

## Needs your check

- [?] Roots dying phase lengths: the standing, moving and hero lengths and the `southBuffer = 0` switch against Roots on the bench (a ship killed at rest, one killed moving, each with and without the key); bench checklist #1772.

## Follow-ups

- [ ] Roots dying phase, render: the changed explode routine also picks the debris style of one race's units by a class flag; STA64 draws the stock debris. Render only, no sim effect.
- [ ] `checkTechnologyAvailable`, replacement admission (FleetOps4, Fo4): the hooks read the computer player's active plan and only while its AI team is switched on. STA64 takes the race's Instant Action plan and ignores both a plan a mission loads later and a mission switching the seat's AI off; following them needs per-seat sim state.
- [ ] `checkTechnologyAvailable`, mission plans (Armada II family): a plan a mission switches to copies the switch onto the seat's active plan only when its file sets the line; without it the active plan keeps the value it had (the Instant Action plan's, or `newdefault.aip`'s, else 0). STA64's mission AI keeps the tree test (only Instant Action plans are read for the switch) (executable, static; review of #2408).
- [ ] AI build path for an `is_starbase` class in a yard's build list (Armada II family): the engine's AI build step sends it down the station path; STA64's AI queues it at the yard. Which builder the engine's station path then uses for a producer is not traced; measure before changing.
- [ ] AI build path for a `shipIsBuiltByShips` craft listed by a yard (Armada II family): the engine's station path is handed the producer the AI build step chose, so a yard that lists the class would be asked to place it at a site; STA64 never queues it at the yard and builds it only by a builder ship that lists it. What the engine's yard then does is not traced; no reference install sets the key (review of #2408).
- [ ] `checkTechnologyAvailable` default (Armada II family): every engine plan is created from `newdefault.aip` before its own file loads, so a plan without the line takes `newdefault.aip`'s value and 0 only when that file does not set it either. STA64 reads no `newdefault.aip` outside Armada I and takes 0. No reference install's `newdefault.aip` sets the line, so only mods differ (executable, static; review of #2408).
