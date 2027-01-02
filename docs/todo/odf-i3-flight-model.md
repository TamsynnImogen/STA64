# Movement and map-object keys from sweep slice R4 (PR #1966)

## Needs your check

- [?] Fleet Operations (3.x, 4.0, Roots): order a ship at rest a short move to empty space and compare how fast it gets going with the original; STA64 now accelerates at `backwardAccel` times the forward acceleration for the whole approach to a point at rest (read from the hook, static; bench question in #2946).

## Follow-ups

- [x] Nebula `damageValue`: settled in every profile: each tick the amount (base plus a random share of the range, times the tick length) goes to the craft damage routine, which does nothing for zero or less (no healing); so a negative value damages only on draws above zero, as STA64 now does. (done: A2, FO 3.x, FO 4, Roots (executable, static) and A1 (executable, static): as stated)
- [x] Nebula `damageValue` below zero with `damageVariance = 0`: `combat::casualty::varied` returns the value unfloored when the variance is not positive, so the nebula tick deals a negative amount and raises shields (or hull) instead of the stated floor at zero. Floor the drawn amount in `nebula.rs` and add a test (review of #1966; needs a build).
- [ ] Ion storm `damageValue`, Armada II family: any non-zero value, a negative one included, also makes the computer say a warning line for a craft the storm harms, under a flag of its class. STA64 says no line for ion storms. The value is kept as written, so a negative one is there for the test and deals no damage. Missing before it can be built: which event the line is and which class flag it asks; both take one more look at the executable. (Rule read from the executable, static.)
- [ ] Ion storm `damageValue` in Armada I: the ion storm class reads it as an on/off switch (default off), not as an amount (read from the executable, static). Missing before it can be built: what a storm that is switched on does to a craft, and how much. Until then STA64 uses the number as the damage per second there too (INTERIM).
- [x] `backwardAccel` absent under the Fleet Operations hooks: the original leaves the value undefined; STA64 takes the forward acceleration. (accepted: backwardAccel undefined in original; forward fallback)
