# PR #2529: warpIn: arrival speed and map-edge clamp

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Open-spot search of a replace weapon (`replacementFindOpenSpot`, and every `warpIn` destination) | FO3, FO4, Roots | The point was searched where it lay, off the map or at the very edge included; when nothing was free the raw point was answered | The point is first moved inside the map by `MAP_EDGE_BUFFER` plus the search's fixed margin (whole units), candidates not strictly inside the map shrunk by `MAP_EDGE_BUFFER` are skipped, and the moved point is answered when nothing is free | Read from the executable, static (the engine's open-spot search, which all three hooks call) |
| `warpIn` with `replacementFindOpenSpot` | FO3, FO4, Roots | The result started off the map | It starts on the map at its edge, then flies in as before | Follows from the row above |
