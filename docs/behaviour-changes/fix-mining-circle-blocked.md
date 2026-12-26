# PR #2831: Freighters and visiting traders do not stop for ever at a station in their way

A loaded freighter circles its moon until its dock lies on the outer side (Armada II family; read from the executable, static). The routine does not look at stations; ships of the original slide over them. Flying straight to the dock when a station stands in the way is STA64's own rule. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A loaded freighter at a moon with a station on the part of the circle still ahead of it | all with a mining beam | Flew into the station and stood there for ever; its order ended and began again every minute | Leaves the circle and flies to its dock on the planned way | Ships go round stations in STA64, so the circle does not lead past one |
| A Ferengi trader that leaves a trading station close to the map edge | all with visiting traders | Flew to the nearest map edge even where the station left it no room there, stood beside the station for ever and kept the next visitor from docking | Leaves over the nearest edge that has room for it | As above |
