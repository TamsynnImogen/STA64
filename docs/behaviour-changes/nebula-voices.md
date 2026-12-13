# PR #1899: Nebula entry and warning voices as in each game

Evidence grade: read from the executable, static (not measured on the running games).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `nebulaType` 3 | Sta2Classic, Fo3, FleetOps4, Fo4 (and Native, by STA64's choice) | a craft kept the drones' damage over time while inside a hiding nebula | the damage over time ends on every craft inside such a nebula, every tick | the engine's effect step ends the craft's timed damage effects in a type 3 nebula |
| `nebulaType` 1 and 2 | same | no voice | a craft with an owner that enters the nebula gets the computer's entry line once per entry (the latch is set by a type 1 or 2 nebula and kept while any nebula covers the craft) | the engine's nebula damage step says it when the craft's entry latch is clear |
| `percentNebulaWarn` | same | parsed, unused | the computer's warning line while crew is under the fraction in a nebula with `disableCrew`, and after a tick of nebula damage while shields and hull are both under it (the engine's default when the class has none) | the engine's nebula damage step |
| replay format | all | 36 | 37 (36 is refused) | the type 3 rule moves the simulation; the content digest of a nebula that sets `nebulaType` includes it |
| Armada I | Sta1Classic | name-based refuge rule | unchanged: the keys are not read | the engine has no `nebulaType` and no warning rule |
