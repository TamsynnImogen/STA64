# Roots idle fighter fire follows its carrier (PR #2530)

## Follow-ups

- [ ] Roots: the automatic specials of an idle fighter with a carrier are not gated by the carrier (the hook's idle routine picks no target; whether its specials run elsewhere is not read).
- [ ] Roots: the flag the added shot passes to the regular fire call, and where the yellow-alert window sits in the fire choice it uses, are not read; STA64 keeps the fighter's own alert gate.
- [ ] Roots (review): an idle fighter under fire whose carrier is green or scouting does not return fire either, since the hold covers every opportunity, attackers included. Whether the hook's fighter routine leaves idle when the fighter itself is hit is not read; check with the carrier-threat attack above.
