# PR #2044: Mission fleets follow each game's stage rules

Evidence grade: read from the executable, static (Roots: read from the Roots executable, static); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `SetFleetDestination` | Armada II family | every member was ordered at once, one order per ship | the fleet acts on the next mission tick, through its stage machine, with one group move of all members | the engine's setter only stores the point; the fleet's tick sends it |
| `AddShip` after a destination | Armada II family | the late member was ordered at once | no order; the member joins the fleet's next send | the engine's `AddShip` gives no order |
| `AddShip` on a dead or unknown handle | Armada II family | the handle was kept as a member | silent no-op | the engine accepts live craft only |
| `AddShip` of a ship in another fleet | Armada II family | the ship was in both fleets | it leaves the other fleet | one fleet per ship in the engine |
| Fleet team | Armada II family | none; members of any team stayed | the fleet takes the team of the last ship added; members dying, gone or on another team leave on the next tick | engine weeding each tick |
| Empty fleet | Armada II family | lived as long as the script held it | deleted on the next tick; later calls on it do nothing | engine deletes empty fleets |
| Siege fleet | Armada II family | each member flew to weapon range of the destination | gathers in column at a rally point, breaks through the enemy armed stations around it (artillery, else line ships; a spotter for unseen ones), then moves to the destination and holds its attack stage; line ships answer attacks on members; per-game rules for Roots | the engine's siege stage machine |
| Attack fleet | Armada II family | each member flew to weapon range of the destination | waits, moves in the X formation, attacks once most members are near and one is close, forms up when quiet | the engine's attack stage machine |
| Move fleet formation and stay flag | Armada II family | stored, no effect | the fleet's formation (column by default) is sent with each move, and the move mode (formation or group) with each non-warp move; a warp move (the default, `TryToWarp`) still takes the content's default mode until B1b | the engine's group move |
| `SetFormation` on siege and attack fleets | Armada II family | accepted and stored | not bound (the call is reported as unbound) | only the move fleet class has the slot |
