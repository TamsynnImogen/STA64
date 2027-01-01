# PR #3038: A mission's orders do what the original's do: every engine command, three-axis spins, special shots at unseen targets

Evidence grade: read from the executable, static. Profiles: Sta2Classic, Fo3, FleetOps4, Fo4.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `CommandAllShips` with a command that needs a target | A2 family | Commands other than attack, mine and the ones without a target stopped the script's step with an error. | A move, follow or guard stops the craft; patrol, rally point, recrew, decommission, super repair and transport are their orders; the engine's own commands give no order and are listed. | The engine's command handler does so without a target. |
| `SetCommandWhatWhoVO`, `SetCommandWhatWhoParamVO` | A2 family | Commands other than go, attack, guard, mine and trading raised an error, and a parameter with go, attack or mine too. | Patrol, rally point, recrew, decommission, super repair, wormhole and go to rally point work; the parameter is ignored where the engine ignores it. | As above. |
| `SetCommandWhatWhoWhereVO` | A2 family | Any command but build raised an error. | It always builds the named class at the position. | The engine's routine does not read the command. |
| Alert order (button or script) | A2 family | The craft kept the target or point it was ordered to attack, and a special that waited for its target. | It forgets them and its attack goes on without one; yellow and green also let go of what it is engaging. | Every command of the engine resets the ordered target. |
| `SetAngularVelocity` | A2 family | Yaw only, and only with the engines off. | Pitch, yaw and roll of a craft with its engines off or without a crew, for good. | The engine turns such a craft by all three rates. |
| A script's order and the computer player's for one craft in one update | A2 family | The computer player's won. | The script's stands. | The engine runs the script after the computer players. |
| `ResetStrategyCycle` | A2 family | Every computer player planned at once; its map, goal and matching passes kept their rhythm. | The cycle starts again and each team plans at its own step of it. | The engine sets back one counter that all passes read. |
| A held order for a special aimed at a unit (terrain artillery) | Fo3, FleetOps4, Fo4 | It waited until the owner saw the unit. | It fires in reach, seen or not. | The shot tests range and obstacles only. |
| A script's special without a target that cannot fire now | A2 family | Its `regularWeaponDelay` was not applied. | It holds the regular weapons, as a player's press does. | One routine handles both. |
| A freighter choosing its own resource node, human team | A2 family | It also took nodes only an ally had seen. | Only nodes its own team's sensors have seen (Fleet Operations: or those of a team with a higher number, as before). | The engine's seen bit is the team's own. |
