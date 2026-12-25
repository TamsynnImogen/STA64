# PR #2692: Computer ships and replacements look for a free spot as the original does

Evidence grade: read from the executable and the hooks, static; not measured. The three hooks run the same search.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| the search for a free spot: a computer ship that retreats to its base without a yard (`retreatStrength`, `crewRetreatRatio`), `replacementFindOpenSpot`, `warpIn` | Fleet Operations 3.x and 4.0, Roots | nine points a ring, as far apart as the ship is wide; only the distance to other objects counted | square rings in fixed steps, row by row, up to the hooks' number of tries; each point takes the class's full placement test: the whole ship inside the map edge, station clearance, nebulae and planned sites | the engine's search |
| `replacementFindOpenSpot`, and `warpIn` where the result starts at its source | as above | the ship being replaced did not count: its successor took its place | it blocks its own spot: the successor appears beside it | the engine's search leaves nothing out |
| a computer ship at its spot | as above | could be sent on when a nearer spot fell free; ships sent together could get the same spot | keeps the spot it was given and stays there; stopped on its way, it tries again as long as each flight brings it nearer | STA64's own, see docs/DIFFERENCES.md |
| a computer ship looking for its spot | as above | on every tick | once a second, so it can leave up to a second later | a long search costs time; STA64's own |
