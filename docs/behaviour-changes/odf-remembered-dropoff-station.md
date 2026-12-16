# PR #2146: Freighters remember a drop-off station from a Mine order aimed at it

Evidence grade: read from the executables (stock Armada II, the Fleet Operations 3.x and Evolution engines, Roots' engine and the loader) and the Fleet Operations hooks, static; not run on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Mine order aimed at a mining station, starbase or trading station | Sta2Classic, Fo3, FleetOps4, Fo4 | Refused (no order), unless an enemy station and a freighter with a ships weapon | The freighter remembers the station; a human team's freighter drops its node, a computer player's keeps it | The engines' Mine order remembers a transfer station as the drop-off |
| Right-click of a freighter on an own finished station that takes its resource | Sta2Classic, Fo3, FleetOps4, Fo4 | A plain move for the whole selection | The Mine order on that station; in a mixed selection the other units (warships) keep their command instead of moving there | The freighter's context action on such a station is Mine, and the group vote gives that one order to the selection |
| Right-click of a damaged freighter on an own starbase that is also a repair yard and takes its resource | Sta2Classic, Fo3, FleetOps4, Fo4 | Repair at the yard | The Mine order on that station | The freighter's own action on a drop-off comes before the craft's repair action |
| Where a loaded freighter unloads | Sta2Classic, Fo3, FleetOps4, Fo4 | The nearest station that takes the cargo | The remembered station while it takes the load, else the nearest (the memory is then forgotten) | The engines prefer the remembered station |
| Roots freighter with no node and a remembered station | Fo4 | (no such state) | Valid: unloads there whatever the load; invalid: forgotten, and a full hold heads for the nearest for one step, after which the freighter decides as with none remembered (picks a node, or stops with its load); dying: a full hold still heads for it | Roots' replacement mining step, run again every update |
| Mission Lua `Freighter.station` | Fo4 | The station the freighter's berth ticket names | The remembered station, nil when none | The loader reads the engine's remembered-station field |
| Armada II `Mine(unit, station)` in missions | Sta2Classic, Fo3, FleetOps4, Fo4 | Mine without a node | Mine aimed at that station (remembered) | The script call passes any live object as the target |
