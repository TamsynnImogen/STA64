# Nebula entry and warning voices (#1740, read from the executable, static)

## Needs your check

- [?] Nebula voices (Armada II, Fleet Operations 3.x and 4.0, Roots): the computer's entry line in a type 1 and a type 2 nebula, once per entry, the low-crew line in a nebula that switches life support off, and the low-shields line after nebula damage; compare the wording per race with the stock events (bench checklist #1772).
- [?] How often the low-crew and low-shields lines repeat in a long stay (the simulation says them on every tick the rule holds; the event's `TriggerInterval` spaces them), and that an ally's craft says nothing (bench checklist #1772).

## Follow-ups

- [ ] `nebulaType` refuge (Armada II family): a fleeing computer craft heads for the nearest nebula of the refuge type when it is nearer than the least threatened spot (AI side: coordinate on #916). Armada I keeps its name rule. (build-ready: A2, FO 3.x, FO 4, Roots: as above (executable, static). A1: by name (done))
- [ ] Roots: one `percentNebulaWarn` value is an officer-cap sentinel (it adds the class's `maxExtraWeapons` to the team's officer cap); a separate economy rule. Until then Roots reads the value as a warning threshold only.
- [x] `nebulaType` 3 clears only the drones' damage over time (the one timed damage effect STA64 has); any other timed damage effect added later must be cleared by it too. (accepted: Future constraint note for timed damage effects)
- [x] A save loaded inside a type 1 or 2 nebula says the entry line once more (the latch is not in the snapshot; the original saves it). (accepted: Entry line repeats after load inside nebula; minor)
- [ ] A phase-cloaked craft takes no nebula effect at all in the Armada II family: while its phase cloak (phase device, or Fleet Operations cloak with `phaseCloak`) is fully cloaked, skip it in every nebula pass (system disables, `disableCloak`, damage, regeneration, repair, speed caps, entry and warning voices). (build-ready: A2, FO 3.x, FO 4, Roots: the nebula's effect routine returns at once for a phased craft (executable and hook, static; unchanged in Roots). A1: paused)
- [x] A craft that changes owner while its latch is set (captured inside a dangerous nebula) keeps the latch as in the original; not tested. (accepted: Test-only gap for owner change with latch)
