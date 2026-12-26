# PR #2866: A Fleet Operations cloak gives back the shields it took

Evidence grade: read from the Fleet Operations and Roots hooks, static; the countdown under the cloak, its new start and
the return of the recorded points in one step are also measured in Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cloakingdeviceimp` with `disableShield`: the shields after the cloak | FO3, FO4, Roots | recharge from zero | the points the ship had when it cloaked return in one step | the hook uses the craft's shield record |
| `decloakShieldDelay` | FO3, FO4, Roots | started when the cloak lifted | runs under the cloak and starts again each time it ends; after the cloak the rest of it is left | the hook disables the generator for one step at a time |
| The same with 0, the default | FO3, FO4, Roots | recharge from zero after the cloak | the recorded points recharge under the cloak and are back when it starts to lift | the points are back for a moment on every step |
| A hit on the empty shields under the cloak | FO3, FO4, Roots | no effect on the wait | sets the wait to the class's `shieldDelay` | it is the craft's one shield countdown |
| The wait while the shields could not regenerate (generator damaged or off, derelict, no repair, `shieldRate` 0) or in a region with `disableShields` | FO3, FO4, Roots | ran on | stands still | as above |
| The shield generator's state while the shields wait | FO3, FO4, Roots | the shield generator counted as disabled by a weapon effect | the shields are at zero, the generator counts as on, as it already did in a nebula, under a stock cloak and in a transfer | a simplification of STA64: in the original the generator is off meanwhile (read from the executable, static); see `docs/todo/fix-cloak-returns-shields.md` |
