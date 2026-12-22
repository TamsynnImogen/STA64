# PR #2507: transferStats: what the FO replace path carries

Evidence grade: read from the executable, static (the Fleet Operations hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `transferStats` timed effects | Fo3, FleetOps4, Fo4 | a speed boost, a boarding party on its way aboard (both kinds) and the hooks' repair effect on the source ran on the new unit | they end with the source | the hooks recreate a fixed list of effect kinds and these are not in it |
| `transferStats` timed effects | Fo3, FleetOps4, Fo4 | a cloak-detection reveal on the source ended with it | it runs on the new unit for the time it had left, unscaled | the hooks' list includes it |
| `transferStats` planet copy | Fo4 | a planet replaced by a planet took the source's colony population | the new planet keeps its own class's colony state | the block read as a planet copy is a shipyard block |
| `transferStats` yard rally | Fo4 | a new yard started without a rally | a yard replaced by a yard takes the source's rally point | that shipyard block copies the rally point |
| replace weapon cloak, motion, load | Fo3, FleetOps4, Fo4 | the new craft started uncloaked and still, with an empty hold | it takes the source's cloak state (both with a device), speed and turn (engines online) and a mining freighter's load capped at the new hold, whatever `transferStats` says | the hooks' replace-vessel creation copies these outside the `transferStats` test |
