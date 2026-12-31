# Roots evolution builds, ship death switch and tech-tree bypass (PR #2408)

## Needs your check

- [?] Roots dying phase lengths: the standing, moving and hero lengths and the `southBuffer = 0` switch against Roots on the bench (a ship killed at rest, one killed moving, each with and without the key); bench checklist #2946.

## Follow-ups

- [ ] Roots dying phase, render: the changed explode routine also picks the debris style of one race's units by a class flag; STA64 draws the stock debris. Render only, no sim effect.
- [ ] `checkTechnologyAvailable`, mission plans (Armada II family): a plan a mission switches to copies the switch onto the seat's active plan only when its file sets the line; without it the active plan keeps the value it had (the Instant Action plan's, or `newdefault.aip`'s, else 0). STA64's mission AI keeps the tree test (only Instant Action plans are read for the switch) (executable, static; review of #2408).
- [ ] AI build path for an `is_starbase` class in a yard's build list (Armada II family): the engine's AI build step sends it down the station path; STA64's AI queues it at the yard. Which builder the engine's station path then uses for a producer is not traced; measure before changing.
