# transferStats: what the Fleet Operations replace path carries (PR #2507)

## Follow-ups

- [ ] `transferStats` (Roots): the rally copy needs both objects to be shipyards; STA64 counts any unit that can hold a rally as a yard, trade stations included. Read which classes the engine builds as yards and narrow the test.
- [ ] Replace weapon (FO3, FO4, Roots): the hooks copy a whole motion block onto a new craft with engines; STA64 carries speed and turn rate only. Check whether any other part of that block (heading rates, acceleration state) has a visible counterpart.
- [ ] Replace weapon (FO3, FO4, Roots): the hooks copy two further cloaking-device fields whose meaning is not read; STA64 carries the cloak's state, timer, pending request and recloak wait only.
- [ ] Replace weapon with `replacementKeepOwner` (FO3, FO4, Roots): the hooks copy a freighter's load without emptying the source's hold, so the load exists twice; STA64 does the same. Confirm nothing later in the activation empties the source.
- [ ] `transferStats`: the hooks' copies keep naming the old caster; STA64 names the new unit as the caster of an effect the source cast on itself. No reader of these kinds' caster is known; revisit if one appears.
- [ ] `transferExtraWeapons`: whether a recreated extra weapon starts with a full or an empty shot timer is not read (static).
- [ ] Rank promotion and capture swaps (`exchange_vessel`) are not the replace weapon's path and keep their own carry rules; compare them with the hooks' promotion path when it is next touched.
