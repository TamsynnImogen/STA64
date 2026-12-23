---
"sta64": patch
---

Fleet Operations, Evolution and Roots: a replace weapon's open-spot search now keeps its point inside the map edge (MAP_EDGE_BUFFER plus a small margin), as the originals do. A warpIn unit with replacementFindOpenSpot therefore starts at the map edge instead of off the map, and a warp-in destination at the very edge is pulled inside it.
