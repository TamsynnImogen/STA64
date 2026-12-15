# PR #2127: Special-weapon keys from the per-game sweep follow each game (Roots first)

Evidence grade: read from the executable, static (engines and Fleet Operations hooks), unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `containbreach` ordnance | Sta2Classic, Fo3, FleetOps4, Fo4 | not built: the class did nothing outside Armada I | built; acts on its first update with a target (never flies, also from an area missile) and switches life support off for `specialValue` seconds | same class and routine in every Armada II-family engine |
| `maxTargets` absent | Sta2Classic, Fo3, FleetOps4, Fo4 (area cannon, area missile) | unlimited targets | the class's built-in cap | both launcher classes default to the same cap in every engine |
| `maxTargets`, `hitCondition` on other launchers | Sta2Classic, Fo3, FleetOps4, Fo4 | read on every special launcher | ignored except on the area cannon and area missile | only those two classes read them |
| `hitCondition` 1 and 2 | every profile (area launchers) | 1 took allies only, 2 enemies only; neutrals never hit | 2 skips allies, 1 skips enemies; neutrals always pass | the area filter skips one relation only |
| tractor beam tow | Sta2Classic, Fo3, FleetOps4, Fo4 | flat snap to `targetRange` (or both radii) | 3D pull of the excess distance per second, as Armada I already did | one tractor routine in every engine |
| tractor beam break | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | ended when the target left the weapon's range | ends when the centres are more than a fixed multiple of the weapon range apart (3D) | same |
| tractor `targetRange` absent | every profile | read as one | the class's built-in tow distance | class constructor default |
| flux wave `expansionTime`, `retractionTime` absent | Sta2Classic, Fo3, FleetOps4, Fo4 | zero | the black hole creator's defaults | the constructors share them |
| centred black hole on a planet | Sta2Classic, Fo3, FleetOps4, Fo4 | opened at the shooter for any unit with a planet role | opens at the shooter only for class `planet`; moons and other types take the target's position | the planet query answers yes for the planet type only |
| negative `drainShieldRate`, `drainHullRate` | Fo3, FleetOps4, Fo4 | dropped | shields added while above zero (capped at maximum); hull healed (capped at maximum health) | the engine's timed drain applies signed amounts |
| `autoExpireTime` on a visible unit | Fo3, FleetOps4, Fo4 | only hidden helpers expired | every unit with a non-zero value expires | the hooks' pre-simulate countdown runs for every craft class |
| `required{Dilithium,Latinum,Metal,Biomatter}` | Fo3 | not read | a replacement is refused unless each pool holds the amount times the cost multiplier; nothing spent | 3.x hook check |
| replacement tech test | Fo3 | tech test without `warpIn`, reversed for mode 1 | no tech test at all | the 3.x hook has no tech check |
| replacement tech test for a computer player | FleetOps4, Fo4 | always tested | skipped when the seat race's Instant Action plan sets `checkTechnologyAvailable` to 0 (interim: that plan stands for the current plan) | the hooks' admission helper reads the AI plan switch |
| `defaultGreenAlert` | Sta2Classic, Fo3, FleetOps4, Fo4 | alert only | alert green and both autonomies low | the stock creation block sets all three |
| computer player's craft autonomy at creation | Sta2Classic, Fo3, FleetOps4, Fo4 | stock Armada II only, only the special level (high, craft with a special), and idle seats counted as computer players | movement autonomy high for every craft of a seat an AI runs, special autonomy high with a special, after every class default; idle seats keep the class defaults | the stock creation step runs in every engine; the hooks do not change it |
| `maxTargets`, `hitCondition` on the Armada I special path | Sta1Classic | read on every launcher; an absent `maxTargets` was zero, so an area hold hit nothing | read on the area cannon and area missile only, with the class cap when absent; other launchers take every target | only those classes read the keys |
| `defaultMovementAutonomy`, `defaultAlertStatus` | FleetOps4, Fo4 | not read | applied after the green-alert defaults, -1 none | the hooks' creation step reads all three keys |
| colony ship reader and colonizing beam (`cleansingWeaponIndex`, `colonybm`) | Fo3, FleetOps4, Fo4 | stock Armada II only | every Armada II-family profile | the Fleet Operations engines keep the stock routines |
