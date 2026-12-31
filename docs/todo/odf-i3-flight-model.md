# Movement and map-object keys from sweep slice R4 (PR #1966)

## Needs your check

- [?] Fleet Operations (3.x, 4.0, Roots): order a ship at rest a short move to empty space and compare how fast it gets going with the original; STA64 now accelerates at `backwardAccel` times the forward acceleration for the whole approach to a point at rest (read from the hook, static; bench question in #2946).

## Follow-ups

- [x] Nebula `damageValue`: settled in every profile: each tick the amount (base plus a random share of the range, times the tick length) goes to the craft damage routine, which does nothing for zero or less (no healing); so a negative value damages only on draws above zero, as STA64 now does. (done: A2, FO 3.x, FO 4, Roots (executable, static) and A1 (executable, static): as stated)
- [x] Nebula `damageValue` below zero with `damageVariance = 0`: `combat::casualty::varied` returns the value unfloored when the variance is not positive, so the nebula tick deals a negative amount and raises shields (or hull) instead of the stated floor at zero. Floor the drawn amount in `nebula.rs` and add a test (review of #1966; needs a build).
- [ ] Ion storm `damageValue`, Armada II family: damage is the whole-number `damageValue` times the tick length through the craft damage routine, which ignores amounts of zero or less, so a negative value deals no damage (as now). But any non-zero value, negative included, still runs the storm's effect on the craft, including the computer warning line; keep the negative value for that test instead of reading it as zero. Armada I: see the ion storm switch item. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static). A1: the key is an on/off switch (executable, static))
- [ ] Ion storm `damageValue` in Armada I: the ion storm class reads it as an on/off switch (default off), not as an amount; treat the Armada I key as a switch. (build-ready: A1: switch, default off (executable, static). A2 family: amount (see odf-i3-flight-model.md))
- [x] `backwardAccel` absent under the Fleet Operations hooks: the original leaves the value undefined; STA64 takes the forward acceleration. (accepted: backwardAccel undefined in original; forward fallback)
