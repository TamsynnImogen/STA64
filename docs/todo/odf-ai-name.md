# aiName: idle routine by controller (PR #2476)

## Needs your check

- [?] Roots: stations that name the craft controller now join a fight near them (an attack order on the attacker, at high movement autonomy as Roots' assist requires); confirm in a Roots skirmish that such a station behaves as before apart from that (#2400).

## Follow-ups

- [ ] Armada I: whether an object without a controller fires on its own (its idle routine is the controller's in the Armada II family); STA64 still lets it fire there (#2400).
- [x] Roots and Fleet Operations 4: whether the damaged-ship cycle of the next-ship key passes over a unit without a controller (#2400). Read: Roots' damaged-ship key ignores the controller, and Fleet Operations 4 runs the stock cycle, which passes over it (`odf-damaged-cycle.md`).
- [x] The idle routine of the colony ship, trader, salvage, repair ship, cargo ship, mine, missile and fighter controllers: STA64 keeps the class label's routine for them (#2400). Done in `odf-ainame-controllers.md`'s PR; what is left is listed there.
- [x] Point defence and probe launches of a unit without a controller: STA64 stops its probes but leaves its point defence on; where the original runs point defence is not traced (#2400). Traced: point defence runs on its own toggle and energy, without the controller, as STA64 does.
- [x] Automatic specials of an idle station (#2470, merged): the station test in `specials/automatic.rs` (`caster.kind == EntityKind::Station` before `idle_station_casts`) still keys by the class label; in the Armada II family key it by the starbase controller's idle routine (`controller::idle_routine`), which also covers the Roots stations that name the craft controller (#2400). Done in #2476.
- [x] A craft or station whose `aiName` is missing, empty or unknown under an Armada II family profile now does nothing on its own and refuses every order, with no load-time hint: warn once per class when content is read, so a mod author sees a misspelt name (#2400). Done in #2476 for a name the game does not know: one content warning per class.
- [x] A commandable class with no `aiName` at all under an Armada II family profile gets no load-time warning, on purpose: stock and Roots helper craft leave the key out and are meant to stay passive, so a warning would fire on unmodified content. Only a name the game does not know warns (#2400).
