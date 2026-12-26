# PR #2865: Shields come back after a crew transfer with the points they had

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static; for the transfer the wait
after one pulse, the shorter wait after a long transfer and the returned points are also measured on stock Armada II.
The routines are the same in stock Armada II, Fleet Operations and Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `disableShieldsOnTransport`: the shields after a crew transfer, at both ends | Sta2Classic, FO3, FO4, Roots | full, 3.3 s after the last pulse, whatever they were | the points from before the first pulse, one second and the class's `shieldDelay` after the last one; a little sooner after many pulses; at once with a `shieldDelay` of 0, so between two pulses too | the original records the points once and lets the countdown run a step at each pulse |
| The same wait | Sta2Classic, FO3, FO4, Roots | ran on whatever happened | starts again with a hit on the empty shields and an enemy's boarding pulse, stands still while the shields could not regenerate (generator damaged or off, derelict, no repair, `shieldRate` 0), and a yard shortens it | it is the craft's one shield countdown |
| `disableShields` (nebula) and a stock cloak: entered again before the shields are back | Sta2Classic, FO3, FO4, Roots | the whole `shieldDelay` starts over | the countdown goes on where it was, after the second the generator stays off | a later cause does not set the countdown |
| The same, the return itself | Sta2Classic, FO3, FO4, Roots | one tick later | one tick sooner, with that tick's recharge | the order of the original's update |
| A yard's repair during the wait after a nebula or a stock cloak | Sta2Classic, FO3, FO4, Roots | inside the first second it counted against that second too; nothing inside the nebula | shortens the countdown only, at any time | the repair runs the countdown itself |
| A replacement with `transferStats` while the source's shields wait for their return | FO3, FO4, Roots | started with no shields | has the source's points, in proportion to the two maximums, on its first step | as the hooks copy them |
| `retreatStrength`: a computer craft after a Fleet Operations cloak | FO3, FO4, Roots | for a second after the cloak measured by the points it had (or as too damaged with a `decloakShieldDelay` of 0) | for one step only, then by its live shields | the hook disables the generator for one step, not a second (measured in Roots). This corrects PR #2862 |
| The shields after a nebula and after a crew transfer | Native | fixed waits of 4 s and 3.3 s; full after a transfer; lost if the generator was off at the end | the rules above, with a `shieldDelay` of 3 s where none is set. A yard does not shorten the wait there, and a hit on the empty shields starts it again only with the `shield_zero_hold` feature | one rule for all; STA64's own profile has none of its own |
