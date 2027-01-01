# PR #2990: Unfinished stations, colony ships and placement

## A station does nothing until it is finished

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

## Colony ships and planets follow the original's conditions

Evidence grade: read from the executable, static (Armada II; the Fleet Operations builds and Roots keep the
stock colony routines). STA64's own profile runs the same code. Armada I has no colony ships.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| start of a colony beam ship (`crewRedStatus`, `specialEnergy`) | A2, FO | at any crew and energy | crew share above `crewRedStatus` and full special energy; the cursor shows it | the original's order test asks both |
| crew of a colony beam ship at the end | A2, FO | stays aboard | what is above the `crewRedStatus` share goes to the planet, up to its limit | the original hands it over |
| second colony beam ship of the same player | A2, FO | refused | works on the planet beside the first | only another player's colonizer bars it |
| maximum crew of a planet | A2, FO, Native | set when a ship handed over its crew | follows the population; crew above it is lost | every write of the population sets it |
| derelict colony ship | A2, FO, Native | could colonize | takes no colonize order, and stops colonizing | a derelict has nobody to do it |
| landing colony ship | A2, FO | refused only another colonize order | refuses every order | the original's landing cannot be interrupted |
| colonizer pods in flight | A2, FO | not drawn | drawn as their `shotGeometry` model | they are objects in the original |

## Stations can be built where the original allows them

Evidence grade: read from the executables and the Fleet Operations hooks, static. The room of a craft that turns into
its station and the ghost without removed nebulae are STA64's own.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ground a nebula takes from stations (`effectRadius`) | A2, FO, Roots | a square two and a half times `effectRadius` to each side | `effectRadius` to each side | the wider margin belongs to the route cost only |
| `MAP_EDGE_BUFFER` not set | A2, FO, Roots | no margin for sites, open spots and scouts' points | the engine's own margin | the header only overrides it |
| `nebulaType = 6` on the deep map depth | A2, FO, Roots | blocks a site at any height | blocks where its sphere reaches the site's vertical band | tested as any other object |
| `beneficialBuildForce` with `beneficialBuild` | FO, Roots | not read | the site is refused unless a listed object is near (`beneficialBuildInvert`, FO 4 and Roots: unless none is) | the hooks' placement test |
| `beneficialBuild` without force | FO, Roots | not read | the ghost's footprint turns blue near a listed object | the hooks' own tile set |
| `replacementDontRemoveFootprint` with a `destroyFootprint` source | FO, Roots | the old footprint stayed blocked | it is free | the hook clears it before the new object stands |
| height of a site | all | the builder's | the order point's, `cfgTACTICAL_WHERE_MODE` and the Shift lift included; from the minimap (A2 only) the middle of the combat floor and ceiling | an armed build takes the same point as a move |
| footprint under a `footprintAligned` ghost | FO 4, Roots | its rectangle | the station-grid cells it covers | the hooks draw cells there |
| nebula footprints while a site is chosen | A2, FO, Roots | the bounding square of every nebula | the ground it blocks, none where building is allowed | shows the rule that counts |
| nebula a mission removed | all | the ghost still refused the site, the sim took it | both take it | ghost and sim agree |
| site beside one a craft is on its way to turn into | all | allowed, and the craft could wait before its site | refused where the craft could not reach its middle | the craft's order must not die |
| left click with the height key held | A2, Native | an armed command lost the lift on the click | it takes the point as shown | the click goes where the ghost stands (STA64's own) |
| site search of a computer player | A2, FO, Roots | did not know these rules | asks the same ones | a refused site would hold up its base |
| build list of a computer player with a `beneficialBuildForce` station none of whose objects stands | FO, Roots | the station was built anywhere | passed over until one stands, the later rows go on | STA64's own: the list must not stop (what the original does there is not read) |
