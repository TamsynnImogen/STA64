# PR #2550: aiName: the mine array's chase follows the mine controller; no current command without a craft process

Evidence grade: read from the executable, static (stock Armada II; Roots, Fleet Operations 3.x and 4.0 run the same routines unpatched).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| mine array whose `aiName` names another controller, or none | Sta2Classic, Fo3, FleetOps4, Fo4 | chased enemies and flew home by its class | never chases and stays where it was made | the chase and the flight home are the mine controller's, not the class's |
| `GetCurrentCommand` on a unit without a behaviour controller | Sta2Classic, Fo3, FleetOps4, Fo4 | answered the go command | answers no command | only a craft process takes up an order as the current command, so it stays the none it was created with |
| `GetCurrentCommand` on a unit with the mine controller | Sta2Classic, Fo3, FleetOps4, Fo4 | answered the stop command | answers no command | the mine controller is no craft process |
| `InStopMode` and `OutOfSpecialAttackMode` on a unit with the mine controller | Sta2Classic, Fo3, FleetOps4, Fo4 | true | false | both ask the craft process and answer false without one |
