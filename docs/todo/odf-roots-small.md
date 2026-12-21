# Roots evolution builds, ship death switch and tech-tree bypass (PR #2408)

## Needs your check

- [?] Roots dying phase lengths: the standing, moving and hero lengths and the `southBuffer = 0` switch against Roots on the bench (a ship killed at rest, one killed moving, each with and without the key); bench checklist #1772.

## Follow-ups

- [ ] Roots dying phase, render: the changed explode routine also picks the debris style of one race's units by a class flag; STA64 draws the stock debris. Render only, no sim effect.
- [ ] `checkTechnologyAvailable`, replacement admission (FleetOps4, Fo4): the hooks read the computer player's active plan and only while its AI team is switched on. STA64 takes the race's Instant Action plan and ignores both a plan a mission loads later and a mission switching the seat's AI off; following them needs per-seat sim state.
- [ ] `checkTechnologyAvailable`, mission plans (Armada II family): a plan that leaves the line out starts at 0, so a mission seat running it builds without the tech-tree test. STA64's mission AI keeps the tree test (only Instant Action plans are read for the switch).
- [ ] AI build path for an `is_starbase` class in a yard's build list (Armada II family): the engine's AI build step sends it down the station path; STA64's AI queues it at the yard. Which builder the engine's station path then uses for a producer is not traced; measure before changing.
