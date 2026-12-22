# PR #PRNUM: Fog: stations leave lit last-seen copies

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Last-seen copies of stations | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | A station that left the local side's sight was not drawn at all | It stays as a still copy where it was last seen, with the team it had, until the station or the cell at its place is in sight again; a station destroyed out of sight keeps its copy until then; one destroyed in sight leaves none; ships never get one; no copies in a cutscene | The original keeps such copies in every game |
| Copy lighting (`ghostAmbient`, `ghostDiffuse`, `ghostSpecular`) | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 (Stock look) | Hull meshes out of sight were dimmed by a factor | A station copy's hull meshes are lit by the `light.odf` ghost material in place of each mesh's own, black for a colour the file does not give; the copy's team groups take the team colour times `ghostTeamColorFactor` (Armada II family) | The engine swaps its ghost lighting material in for every mesh of a copy |
