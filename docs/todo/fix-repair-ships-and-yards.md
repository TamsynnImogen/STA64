# Repair ships, yards and systems (fix/repair-ships-and-yards)

## Follow-ups

- [ ] Armada I: its retreat test also counts a running disable timer that a weapon effect set. One such effect records the points of the pool, another only stops the generator, which reads as an empty record (read from the executable, static). Which weapon has which was not read; STA64 leaves both out (`TimedShieldEffect::NotAsked` in `repair/rules.rs`).
- [?] Armada I: a craft docked at a repair yard regains its pool by the yard's rate and by its own on top (`regenerate_pool_at_yard`, `repair/service.rs`). Whether the original's docked craft regenerates by itself in the same step is a bench question.
- [ ] Armada I: whether its repair ships repair stations, and how fast one works, was not read (`RepairShipRules::ARMADA_1`).
