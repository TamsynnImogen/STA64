# Prices and recycling refunds follow the cost options

## Follow-ups

- [ ] Fleet Operations 3 recycling by fractions: its hook always pays the four `recycle<Resource>` amounts times the cost factor and has no fractions, so a unit that sets none (nor inherits any) returns only its crew (read from the hook, static). STA64 pays the race or yard fractions of the listed cost there, which with a low unit cost option can still be more than the build cost. Pay the amounts alone, and regrade the four fraction keys for Fleet Operations 3.
- [ ] Yard choice for a recycled craft: the engine's own routine, which no hook replaces, weighs the fractions with the team's scaled costs in every Armada II family game (read from the executable, static); STA64 uses the listed costs in Fleet Operations 3 and for a unit with explicit amounts in Fleet Operations 4 and Roots (`Sim::recycle_cost`).
- [ ] The Admiral's Log counts a started build as spending its listed cost (`admirals_log/report.rs`, already interim), not the price the seat paid. Read what the original's debriefing adds, then follow it.
