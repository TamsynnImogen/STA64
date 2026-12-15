# Nebula entry and warning voices (#1740, read from the executable, static)

## Needs your check

- [?] Nebula voices (Armada II, Fleet Operations 3.x and 4.0, Roots): the computer's entry line in a type 1 and a type 2 nebula, once per entry, the low-crew line in a nebula that switches life support off, and the low-shields line after nebula damage; compare the wording per race with the stock events (bench checklist #1772).
- [?] How often the low-crew and low-shields lines repeat in a long stay (the simulation says them on every tick the rule holds; the event's `TriggerInterval` spaces them), and that an ally's craft says nothing (bench checklist #1772).

## Follow-ups

- [ ] `nebulaType` refuge (Armada II family): a fleeing computer craft heads for the nearest nebula of the refuge type when it is nearer than the least threatened spot (AI side: coordinate on #916). Armada I keeps its name rule. (build-ready: A2, FO 3.x, FO 4, Roots: as above (executable, static). A1: by name (done))
- [ ] Roots (Fo4 only): a class whose `percentNebulaWarn` parses to exactly the engine's fixed sentinel value (compare the parsed 32-bit float bit for bit, not the fixed-point value) carries an officer-cap bonus: when a shipyard, starbase, construction rig or evolver of team T finishes building that class, T's raw officer limit rises by the class's `maxExtraWeapons` (whole number, zero when absent); when any craft of that class is destroyed (the dying step, not a removal), its current owner's raw limit falls by the same amount; no clamp. Map-placed and script-spawned units never add but do subtract; a captured unit added to its builder and subtracts from its captor. The race officer multiplier applies on top as usual. The same value still acts as the nebula warning threshold. Sta2Classic, Fo3, FleetOps4: no such rule. (build-ready: Roots: sentinel adds maxExtraWeapons on build finish (builder's team), subtracts on destruction (current owner), unclamped (executable, static). A2, FO 3.x, FO 4: no sentinel in the engines or hooks (executable, static). A1: no such rule. Bench: whether decommission or recycling reach the destroy step (shared with the destroyed-cost item))
- [x] `nebulaType` 3 clears only the drones' damage over time (the one timed damage effect STA64 has); any other timed damage effect added later must be cleared by it too. (accepted: Future constraint note for timed damage effects)
- [x] A save loaded inside a type 1 or 2 nebula says the entry line once more (the latch is not in the snapshot; the original saves it). (accepted: Entry line repeats after load inside nebula; minor)
- [ ] A phase-cloaked craft takes no nebula effects at all in the Armada II family, voices included (read from the executable, static); STA64's nebula pass does not exempt it yet.
- [x] A craft that changes owner while its latch is set (captured inside a dangerous nebula) keeps the latch as in the original; not tested. (accepted: Test-only gap for owner change with latch)
