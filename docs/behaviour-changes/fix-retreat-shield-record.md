# PR #2862: Computer ships stay in a nebula, a cloak or a crew transfer while they had shields

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static. The retreat test, the
nebula, transporter and stock cloak routines are the same in stock Armada II and Roots; the Fleet Operations cloak
is the hooks' own. PR #2632 introduced the recorded shield points and had most causes the wrong way round: it recorded
them for scripts and stock timed effects and not for the nebula, transfer and cloak below.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `retreatStrength`: a computer craft whose shields a nebula (`disableShields`) or a stock cloak took down | Sta2Classic, FO3, FO4, Roots | measured by its live shields, zero: it went home (under the hooks only where the shields are the larger pool) | measured by the points it had, not as a share: it stays unless almost none were left. So for a second after the cause too; then the live shields, zero, count until they return | the original records the points there |
| The same for a crew transfer (`disableShieldsOnTransport`), at both ends | Sta2Classic, FO3, FO4, Roots | as above | as above | as above |
| The same for a Fleet Operations cloak with `disableShield` | FO3, FO4, Roots | recorded only after the shields were set to zero: it went home | recorded before: it stays unless almost no shields were left, until one step after the cloak | the hook records the points first |
| `retreatStrength`: a computer craft whose shield generator a script switched off | Sta2Classic, FO3, FO4, Roots | stayed if it had a point of shields left | goes home, unless it is undamaged with full shields (a yard has nothing to repair) | a script records nothing, which reads as too low |
| The same for a weapon effect that takes the shields down for a time (shield disruptors) | Sta2Classic | stayed if it had a point of shields left | always goes home, an undamaged craft too; the yard takes it, since its shields count as empty | the stock effect records nothing; the hooks' own effect does, so FO3, FO4 and Roots keep the rule |
| `shieldDelay` of 0 | Sta2Classic, FO3, FO4, Roots | no rule | the shields return at once, and for the rest of the second the craft counts as too damaged | the disable timer outlives the record |
| `disableShieldsOnTransport` at the receiving end of a transfer between friends | Sta2Classic, FO3, FO4, Roots | the sender's class decided for both | each ship's own class decides | the original asks each class |
| A replacement with `transferStats` while the source's shield generator is disabled | FO3, FO4, Roots | took over the recorded points unchanged | takes them in proportion to the two shield maximums, for one step | as the hooks copy them |
| A replacement with `transferStats` while an Armada I style weapon (`shieldh`, `warpcoreoverload`) has the source's shields or engines disabled | FO3, FO4, Roots | the disable ended | it runs on for the time left | the hooks copy every timed disable |
