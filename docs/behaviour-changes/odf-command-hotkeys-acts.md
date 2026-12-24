# PR #2557: commandHotkeys: the cancel command takes one build and has its key

Evidence grade for every row: read from the executable, static (stock Armada II and the Roots engine; no Fleet Operations hook replaces it). The rows about capture are also read from data. Not measured in a running game. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Cancel button of the build menu | Sta2Classic, Fo3, FleetOps4, Fo4 | Dropped the builder's whole queue. | Ends one build: the one in work, refunded, or the first in the queue; the rest goes on. A construction ship still drops its build and stops. | The original's cancel command takes one item. |
| Cancel button with nothing to cancel | Sta2Classic, Fo3, FleetOps4, Fo4 | Always ready. | Greyed. | The original disables the command. |
| Cancel command's `commandHotkeys` pair | Sta2Classic, Fo3, FleetOps4, Fo4 | Skipped. | Cancels one build at every selected producer; an armed map pick stays. | The original gives every pair's command. |
| A key that is both STA64's stop key and the input map's cancel key | Sta2Classic, Fo3, FleetOps4, Fo4 | A selected producer dropped its whole queue. | A producer with a build takes the cancel only; the rest of the selection stops as before. | Otherwise the stop would undo the one-build rule. The stop key itself is unchanged. |
| Capture command on a ship with `ASSAULT` but without `transporter` | Fo4 | Refused. | Offered. | The capture command's own ODF asks for the assault flag, not the transporter flag. |
