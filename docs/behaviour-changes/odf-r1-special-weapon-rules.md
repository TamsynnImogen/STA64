# PR #1957: FO special-weapon effect keys follow each game

Evidence grade for every row: read from the executables and hooks, static, unless the row says
otherwise. FO = Fleet Operations 3.x, 4.0 and Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `drain*Rate` on Uni ordnance | FO | drained per second for the summed time | the total over the summed time (rate / time per second) | the engine's timed drain divides the rate by its time. Visible in FleetOps4: shipped FO 4 weapons that drain hull or shields over several seconds took that many times the original's amount |
| overlapping Uni drains | FO | hits of one weapon merged into one drain (the longer time) | each hit runs its own drain; overlaps add up | each hit makes a new drain object |
| negative `drainSpecialEnergyRate` | FO | dropped | recharges while energy is above zero, past the maximum; nothing at zero | the drain takes `min(amount, energy)` while energy is above zero |
| Uni boarding | FO | `boardingRate` / 30 crew boarded every tick while `boardingTime` lasted; parties of one weapon merged | one party of `boardingRate` crew (a whole number) acts once when `boardingTime` runs out; each hit its own party | the hooks build the engine's boarding party, a timed effect (acting at expiry inferred from its timer class) |
| `boardingCrewSubtract` | FO | crew taken from the attacker every tick, at resolve time | the party is the crew removed from an attacking ship at the hit | the party is built at the hit |
| boarding flag in 3.x | Fo3 | never read | read under the 3.x hook's own spelling of the key | the 3.x hook's loader |
| extra-weapon re-hit with reset (always in 3.x) | FO | expiry set to now + new time (could shorten it) | the longer of the remaining and the new time | the hooks' rebuff routine |
| `affectedSystems = 99` | Fo4 (Roots) | 99 rolls | every effect with a non-zero chance once, with its time | a Roots-only patch in its hook; 3.x and 4.0 still roll 99 times |
| Uni effect chances above one | FO | clamped to one | summed as authored (no observable change: a roll is below one) | the hooks sum them unclamped |
| `ignoreShotDelayEffects` | A1, A2, Fo3 | removed the reload jitter | no effect | only the Evolution and Roots hooks read it |
| `ignoreShotDelayEffects` | FleetOps4, Fo4 | non-cannon weapons still took the reload upgrade and the fire-rate factor of a timed special | every weapon skips the team modifier and the hyper factor; crew factor kept | the hooks' shot-delay and hyper routines |
| `resourceweapon` | A1, A2 | read and run | no effect | no such class in Armada I or stock Armada II |
| `oneTimeMode` on an always-active resource weapon | FO | skipped | the full amounts once in the weapon's life, at its first tick; a grant the pool cannot afford is lost | the hooks mark the weapon used and grant with a factor of one |
| `autoExpireTime` | A1, A2 | expired the unit | no effect (`lifeTimer` still applies) | only the Fleet Operations hooks read it |
| negative `autoExpireTime` | FO | ignored | expires the craft on the first tick | the hooks count down any non-zero value |
| `percentTradeProfit` | A1 | read on a `trading_station` class | not read (default) | Armada I has no trading station |
| `requiredCrew` | Fo3 | not read | the replacement is refused while the team's crew pool holds fewer; nothing is spent | the 3.x hook's replacement check |
