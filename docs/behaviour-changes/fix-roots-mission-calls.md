# PR #3036: Mission fleets form up on their centre ship; the Admiral's Log and the team charge follow the script

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Fleet form-up in place (`SiegeFleet`, `AttackFleet`, `DefendFleet` of a mission script) | Sta2Classic, Fo3, FleetOps4, Fo4 | One formation move of the whole fleet to the middle of its ships. | The ships are split into the groups a move order makes; each group makes a formation move to where its centre ship stands, the member nearest the group's middle. | The engine's form-up does so. |
| `RemoveFromAdLog` | Sta2Classic, Fo3, FleetOps4, Fo4 | Passed to the client and listed as unhandled; the Admiral's Log kept the ship. | The ship's entries leave the Ships screen and it no longer counts as built; the log opens no new entry for it. | The engine deletes every record of the handle. |
| `AddToAdLog` | Sta2Classic, Fo3, FleetOps4, Fo4 | Passed to the client and listed as unhandled. | A ship taken out before gets a new entry. | The engine appends a record for a live craft. |
| `TeamKamikaze` | Sta2Classic, Fo3, FleetOps4, Fo4 | Not bound: the call stopped the script's step with an error. | Every craft of the team becomes special forces; derelicts, classes with `is_starbase`, the classes `evolver`, `constructionrig`, `freighter` and `cargo_ship`, and craft without working engines or life support (yards without engines among them) blow up; the rest attack the team's main enemy base. | The engine's routine does so. |
