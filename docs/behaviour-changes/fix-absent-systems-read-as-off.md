# PR #2869: Systems a class does not have read as off, and a yard is offered for what it repairs

Evidence grade: the script answers are read from the executable, static. The offer of a repair by a click on a yard is
STA64's own: Armada II has none (read from the executable, static), Armada I is not read.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `<System>Active` and `craft.systems.<name>.active` for a system the class does not have | Sta2Classic, Fo3, FleetOps4, Fo4 | true, unless disabled | false until a script writes `active = true`, then true also with `permanentDisable` | such a system starts off, and the questions read the online state |
| Right-click on a repair yard with a ship whose only damage is on a system | all | a move | a repair, unless a script disabled that system for good (Armada II family) | the sim repairs it |
| The same with a whole ship whose weapons are switched off | all | a repair, which the sim dropped | a move | nothing to repair |
| The same with a ship short of a tenth of a crew up to a whole one, or whose owner has no more than that left | all | a move | a repair | the sim takes it |
