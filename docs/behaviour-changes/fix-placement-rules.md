# PR #0: Stations can be built where the original allows them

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
