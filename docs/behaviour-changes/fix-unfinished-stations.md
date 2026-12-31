# PR #0: A station does nothing until it is finished

Evidence grade: read from the executables, static (Armada I and Armada II; the Fleet Operations builds leave
these routines alone). The originals keep a placeholder object, which is no craft, in the building's place
and make the building when the construction ship has finished it. STA64's own profile follows the same rule.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `rangeScan` of a station under construction | all | sees and explores its full range | sees and explores nothing; its owner still sees it | the placeholder has no scanner |
| shields and special energy under construction | all | recharge from the first tick | no recharge, no special energy; both start full with the finished station | the building does not exist yet |
| attacking a station under construction | all | attack orders were taken, by click too, and it could be destroyed | no attack order takes it, a click on it is a move, and a hit does nothing | the placeholder is no attack target and its damage routine does nothing |
| boarding it, or attacking it with `weaponIndexForShips` | A2, FO, Native | taken | refused | only a craft can be a target |
| last-unit elimination | A2, FO, Native | a station under construction kept its player in the match | it does not count | the count goes over craft |
| construction ship lost | all | the station went on building by itself and was finished | the site disappears without an explosion; nothing is refunded | the construction ship deletes its placeholder when it goes |
| siege fleets of missions and computer players, other attacks and all-out attacks of a computer player | all | a station under construction was picked as a target | passed over until it is finished | it takes no attack order |
