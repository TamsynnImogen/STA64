# PR #2560: Sweep: match end with derelicts, cancel command and unready specials

Evidence grade: read from the executables and the Fleet Operations hooks, static, unless a row says otherwise. Not measured in a running game. Armada I and Native are unchanged unless a row names them.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buttonSlot`, targeted order for a ram, transwarp drive or terrain artillery weapon on a craft that cannot fire now, and for a ready drive or artillery weapon out of reach | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused; the craft went on with its old orders | The common rule: closes in, used up without a shot when recharging or short of energy in reach, kept while the weapons are off | The original has no exception for them (executable and hooks, static) |
| Match end, only seats with derelicts left | Sta2Classic, Fo3, FleetOps4, Fo4 | A seat that then lost its last derelict was eliminated and the other won with a derelict alone; the same when a last crewed ship was lost as the other seat's became a derelict | Nobody has won; the seat is out once another seat has something crewed again, or once nobody has anything left | The original's last-seat test finds no seat there (executable, static); when the seat is announced as out is STA64's rule |
| Match end, capture the flag and defend the planet | all with these modes | A stranded ally of the winner counted as a winner for one tick | It is out on the same tick | The original tests on every update (executable, static) |
| `allowBuildQueuePop` = 0, a mission script removes the item | Fo3, FleetOps4, Fo4 | Silently refused | Removed and refunded | The hooks gate the player's cancel alone (hooks, static); the script call is ours |
| `allowBuildQueuePop` = 0 on a station a construction ship has not begun | Fo3, FleetOps4, Fo4 | Kept through a stop or a move | Given up | The hooks ask only the build in work and the queue (hooks, static) |
| Computer player orders a trading station where it has no base (`warpIn` destination) | Fo3, FleetOps4, Fo4 | Founded no base | Founds one | Read from the executable, static |
| Cancel command, a second press before the view shows the first | Sta2Classic, Fo3, FleetOps4, Fo4 | Named the same build again and was lost | Takes the next build | A press takes one build (executable, static); the wait for the view is STA64's |
| Cancel command, build menu | Sta2Classic, Fo3, FleetOps4, Fo4 | Stayed open | Closes, unless the first selected producer had more than one build queued | Read from the executable, static |
| Stop press on the cancel key while the HUD gives no cancel | Sta2Classic, Fo3, FleetOps4, Fo4 | A producer with a build got neither | It gets the cancel, or the stop when it has no build any more | STA64's shared key |
