# The invalid-target mark (forceInvalidateTarget, lodShift) per game (PR #2247)

## Needs your check

- [?] Explicit attack on a target an own beam holds: one volley on the update of the order, then no regular fire while the hold lasts (stock Armada II, Fleet Operations, Roots; read from the executables, static). Bench checklist #1772.
- [?] An idle teammate next to a target its own side holds does not open fire, while another player's ship does. Bench checklist #1772.
- [?] Roots: after a hold ends, teammates go on ignoring the target until the Roots hook's window since the last enemy hit has passed. Bench checklist #1772.
- [?] Roots: a computer player's holding beam with `lodShift` set: its side keeps firing at a target whose crew is above the value, and stops once the crew falls to it. Bench checklist #1772.
- [?] Fleet Operations hooks: whether the hook's toggle-weapon class (the Roots holding and tractor weapons) fires through the engine's commanded-special path, so that the cast-time mark and the follow-up order apply. Bench checklist #1772.

## Follow-ups

- [ ] The engine marks the target of a commanded special before it tests whether the cast took; when it calls that path for a cast that fails is not traced. STA64 marks only a cast that took.
- [ ] Every new order that names a craft or station clears the ordering side's mark on it in the original; STA64 clears it for attack and special orders only (not transport, guard, repair or decommission orders).
- [ ] An idle craft answering an ally's attacker (the assist) is not filtered by the mark; whether the engine's answer passes its valid-target test is not traced. The idle craft's own pick is filtered.
- [ ] The same per-side mask also carries the transporter's boarding target and the Fleet Operations hooks' class key `invalidAsTarget` (a mark for every side on every update); neither uses the mask in STA64 yet.
- [ ] Automatic specials with an immediate effect read the computer's threat, shield and distance picks too; which of the filtered or unfiltered picks each reads is not traced, so they still see marked enemies.
- [ ] AI: the computer player's threat assessment leaves marked enemies out of its picks; STA64's computer player has no such assessment to filter (#2050).
- [ ] Roots `lodShift` damage multiplier: the engine compares the target's craft shield field; what it reads on an object that is not a craft is not traced. STA64 applies the multiplier to craft and stations only.
- [ ] STA64 ends an attack without a target that finds nothing to pick (a marked enemy included); the engine keeps the attack command, and what it then does is not traced.
