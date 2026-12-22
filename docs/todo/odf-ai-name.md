# aiName: idle routine by controller (PR #2476)

## Needs your check

- [?] Roots: stations that name the craft controller now join a fight near them (an attack order on the attacker, at high movement autonomy as Roots' assist requires); confirm in a Roots skirmish that such a station behaves as before apart from that (#2400).

## Follow-ups

- [ ] Armada I: whether an object without a controller fires on its own (its idle routine is the controller's in the Armada II family); STA64 still lets it fire there (#2400).
- [ ] Roots and Fleet Operations 4: whether the damaged-ship cycle of the next-ship key passes over a unit without a controller (#2400).
- [ ] The idle routine of the colony ship, trader, salvage, repair ship, cargo ship, mine, missile and fighter controllers: STA64 keeps the class label's routine for them (#2400).
- [ ] Point defence and probe launches of a unit without a controller: STA64 stops its probes but leaves its point defence on; where the original runs point defence is not traced (#2400).
- [ ] Automatic specials of an idle station (#2470): key the station test by the starbase controller rather than the class label once that PR is merged (#2400).
