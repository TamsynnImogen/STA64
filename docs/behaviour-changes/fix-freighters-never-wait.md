# PR #2970: Freighters and traders never wait for ever

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Freighter that finds no node | Armada II family | A human player's freighter ended its work when empty (Roots: also when loaded); a loaded one without a station kept heading home | Waits where it is, loaded or empty, and takes the next node that appears | The Mine order stays and its step runs again every update (read from the executables, static) |
| Station a freighter heads for | all | Also a derelict one, one being decommissioned or one under temporary control | Passes over them; a derelict one stops unloading | Read from the executable, static (Armada II family); inferred for Armada I |
| Circle round the node | all with a mining beam | Looked for stations only: rocks or another planet on it could hold a freighter for good | Looks for everything solid | Ours: ships of the original slide over them |
| Trade ship whose place in a dock line another station covers | Armada II family, Native | Flew at the station for ever and never joined the line | Waits its turn beside that station | Ours, as for freighters |
| Craft that stops short of a long repair or recycling station | all | With a large `tooCloseToTurn` it could wait for ever | Counts as arrived where its flight model stops it | Ours |
| Visiting trader (`aiName`) | Armada II family | Came from the middle of a map edge, left over the nearest edge and waited there, not repaired | Comes from a random point off the map, values its goods from there, flies home after the visit or when its station is lost, and has hull and crew restored | Read from the executable, static |
| Number of visiting traders | Armada II family | Never reduced | Up to two for each trading station, none without one; one on a visit gets home before it goes | Read from the executable, static |
| Freight and trade legs through wormhole gates | Roots | Always flew the long way | Take a gate pair that shortens the way, whatever the team's travel switch | Read from the executable, static |
| Craft in a gate's queue | all | A freighter or trade ship there could go on working | Does no work until it is out | The gate flies the craft |
| Trade offer of a click on a station | Armada II family | Every player's station | Own and allied stations | Read from the executable, static |
