# PR #0000: Order square, order ring, laid paths and map lines

Evidence grade: read from the executable, static (the Armada I patrol path: measured), except the rows marked as STA64's own.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `GRID_FX_MAX_SIZE` absent | all | The order point's square was sized from a stand-in value | It is sized from the value built into the originals, so it is a quarter larger | The built-in value was read |
| Order point square | Sta1Classic | Not drawn | Drawn on the mid plane, without a height post | Armada I draws it |
| Order point square and posts while input rests | all | Stayed at the last point under the in-game menu, a mission window, the chat box and the editor | Hidden until input runs again | STA64's own: the point is not tracked then |
| Armed Patrol, waypoint key held, command button | Sta2Classic, Fo3, FleetOps4, Fo4 | The click cancelled the armed Patrol | The click lays a point; letting the key go orders a patrol looping through the points | The originals send a laid path with the armed command |
| Armed Patrol's waypoint key | Sta1Classic | Always Tab | The player's `enter_waypoint` key | STA64's own wiring: one key for all waypoints |
| Tab after a path laid with a rebound waypoint key | all | The first Tab release did not switch the strategic icon mode | It switches it | STA64's own wiring |
| Range rings and fire arc preview | Fo3, FleetOps4, Fo4 | Drawn before the frame moved the craft and the placement ghost, one frame behind | Drawn after | STA64's own drawing order |
