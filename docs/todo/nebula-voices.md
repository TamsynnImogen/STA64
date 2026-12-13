# Nebula entry and warning voices (#1740, read from the executable, static)

## Needs your check

- [?] Nebula voices (Armada II, Fleet Operations 3.x and 4.0, Roots): the computer's entry line in a type 1 and a type 2 nebula, once per entry, the low-crew line in a nebula that switches life support off, and the low-shields line after nebula damage; compare the wording per race with the stock events (bench checklist #1772).
- [?] Whether the original's voice call speaks for the local player's craft only (the call takes the craft; not read from the executable beyond that), and how often the low-crew and low-shields lines repeat in a long stay (the simulation says them on every tick the rule holds; the event's `TriggerInterval` spaces them).

## Follow-ups

- [ ] `nebulaType` 4, the refuge of a fleeing computer player in the Armada II family: the AI side belongs to the AI claim (#916; a note is on the issue). Armada I keeps its name rule.
- [ ] Entry latch: the original clears it from a fog mask sampled around the craft; STA64 clears it the tick the craft's own cell is in no nebula. Check at a nebula's edge and with a craft that stays near its border.
- [ ] Shield and hull warning after nebula damage: what the original tests of the hit after the craft has taken it is not traced; STA64 warns whenever the nebula dealt damage that tick.
- [ ] Roots: one `percentNebulaWarn` value is an officer-cap sentinel (it adds the class's `maxExtraWeapons` to the team's officer cap); a separate economy rule. Until then Roots reads the value as a warning threshold only.
- [ ] `nebulaType` 3 clears only the drones' damage over time (the one timed damage effect STA64 has); any other timed damage effect added later must be cleared by it too.
- [ ] A save loaded inside a type 1 or 2 nebula says the entry line once more (the latch is not in the snapshot).
