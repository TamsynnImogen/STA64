# Specials: automatic casts follow the Fleet Operations rules for idle stations, cease-fire and specials in use (PR #2470)

## Needs your check

- [?] Stock Armada II skirmish: a computer player's stations other than sensor arrays no longer fire their special weapons while they have no attack under way; compare with stock Armada II (#2050).

## Follow-ups

- [ ] Roots, static is enough: which weapon states set the "in use" flag of a special that fires once (#2050)?
- [ ] Idle stations: a computer player's stations take the class's special-weapon autonomy at creation (only craft are raised to high); whether the engine's idle-station routine reads that autonomy at all is not read. STA64 keeps the autonomy test for stations (#2050).
