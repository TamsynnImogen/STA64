# PR #2170: Roots keys: subsystem repair times follow the original in passive repair too

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations 4 and Roots executables hold the same routine, Fleet Operations 3 graded from its hook map only).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `<system>RepairTime` under a timed hyper effect, passive repair | A2, FO3, FO4, Roots | the effect's repair factor was ignored | the modified time is divided by the factor, as at yards and repair ships | one routine computes the time for all three repair paths |
