# PR #2858: A shield system a craft never had is not lost

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static. The retreat test and the
routines that damage, disable and set up systems are the same in stock Armada II, both Fleet Operations engines and
Roots. The retreat test asks whether the shield generator is disabled (permanently, or by a running effect), never
whether it is online. The rule of PR #2632 that a generator lost to damage is always "too low" was wrong: it took a
destroyed generator for a disabled one.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `retreatStrength`: an idle computer craft whose class has no shield generator (`shieldGeneratorHitpoints` 0) | Sta2Classic, FO3, FO4, Roots | always too damaged; under the hooks it flew to its base undamaged | by the usual measure: the shield share, under the hooks the hull share where the hull is the larger pool | the generator starts off, which STA64 read as lost to damage |
| `retreatStrength`: a computer craft whose shield generator was destroyed | Sta2Classic, FO3, FO4, Roots | always too damaged | by the usual measure | destroying a system does not disable it |
| `<System>Disabled` in mission scripts, for a system the class never had | Sta2Classic, FO3, FO4, Roots | yes | no, until a script or an effect disables it | the original asks for the same disable flag or timer |
| `craft.systems.shields` in a Roots script: `active = false` | Roots | the computer's craft always went home while the generator was off | the usual measure | as above: off is not disabled |
| `craft.systems.shields` in a Roots script: `permanentDisable = true` on a generator that is on | Roots | no effect on the retreat test | the computer's craft goes home | the test asks the flag, and no shield points were recorded |
