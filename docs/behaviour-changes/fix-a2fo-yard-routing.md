# PR #1895: Route A2FOMultiYardBuild orders to a single selected shipyard

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| MultiYardBuild in info.ini with A2FOMultiYardBuild | Armada II family | Build and palette Cancel used the lead producer | Build selects one shortest queue with rotating ties. Palette Cancel selects the first longest queue. Requires 2–30 completed identical owned shipyards. | Static extension contract and synthetic orders. Separate from selection work in #960. |
