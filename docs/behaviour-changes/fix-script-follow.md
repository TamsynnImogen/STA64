# PR #3041: A mission's go command toward an object follows it

Evidence grade: read from the executable, static. Profiles: Sta2Classic, Fo3, FleetOps4, Fo4.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Goto(unit, object)`, `giveOrder(Order.Go, object)`, `SetCommandWhatWhoVO` and `SetCommandWhatWhoParamVO` with a move command, toward a ship | A2 family | The unit flew to where the ship was at the call and was idle there. | It goes after the ship until another order or the ship's loss and keeps a place beside it; its command stays go. | The engine heads for where the object is on every update and never ends the order by itself behind a ship. |
| The same toward a ship, where the unit's team may travel through wormholes (`player.useWormholes`) | A2 family | The unit took a wormhole pair that made the way to the ship's place at the call shorter. | It takes such a pair to where the ship is now, also when the ship gets far away later, and follows on from the far side. | The engine plans the way to an object as it plans one to a point. |
| The same toward a ship that changes its class (a rank-up, a new owner's class, a replacement weapon whose result goes on under the old log entry) | A2 family | The unit flew to where the ship was at the call. | It follows the new ship. | As a guard does; whether the engine hands a go command on in the same way is not read. |
| The same toward a station or another object that stands still | A2 family | The unit flew for the object's middle and was idle when it got there or could get no nearer. | It stops as soon as the gap to the object is below its `tooCloseToTurn`, goes after the object if a script moves it, and stops where it is when the object is lost. | As above. |
| The same toward a wormhole that is lost on the way | A2 family | The unit flew on to where the wormhole was. | It stops. | As above. |
| A freighter choosing its own resource node in a match with fog and shroud both off | A2 family | Only nodes its own team's sensors had covered. | All nodes of the map. | The engine marks every node as seen for every team in such a match. |
| Network protocol, save container | all | 126, 11 | 127, 12 | The new order, and the setup's fog choice as a match option. |
