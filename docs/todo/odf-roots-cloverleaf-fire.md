# Roots idle fighter fire follows its carrier (PR #2530)

## Follow-ups

- [ ] FO 4.0: the hook fighter's idle routine circles its carrier and neither picks a target, fires nor joins a fight on its own; STA64 still runs the craft's idle fire and assist there, because it lacks the fighter's attack on whatever threatens its carrier within `operationRange`. Model that attack first, then drop the idle fire and assist for a fighter with a carrier under FO 4.0.
- [ ] Roots: the same carrier-threat attack is missing, and STA64's idle assist (which the original fighter routine does not run) stands in for it; the assist of an idle fighter with a carrier is not gated by the carrier's alert.
- [ ] FO 3.x: one read finds the hook fighter routine in the Evolution and Roots hooks only, another lists its name in all three hooks; read the 3.x hook's fighter routine and its idle fire.
- [ ] Roots: the automatic specials of an idle fighter with a carrier are not gated by the carrier (the hook's idle routine picks no target; whether its specials run elsewhere is not read).
- [ ] Roots: the flag the added shot passes to the regular fire call, and where the yellow-alert window sits in the fire choice it uses, are not read; STA64 keeps the fighter's own alert gate.
- [ ] The idle fighter's cloverleaf flight around its carrier is not modelled: STA64 leaves an idle fighter where it is until it strays past `operationRange`.
- [ ] Roots (review): an idle fighter under fire whose carrier is green or scouting does not return fire either, since the hold covers every opportunity, attackers included. Whether the hook's fighter routine leaves idle when the fighter itself is hit is not read; check with the carrier-threat attack above.
- [ ] Review nit: `crates/sta_sim/src/fleet_ops4.rs` gains a trailing blank line at the end of the file; drop it with the next edit there.
