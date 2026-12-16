# PR #2141: Freighters drop their cargo when their node runs dry, as the Armada II family games do

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A freighter's node runs dry (or is otherwise no longer valid) with cargo aboard, and the next node it picks gives another resource | Sta2Classic, Fo3, FleetOps4, Fo4 | Took the old cargo home first, then went to the new node | The hold is emptied and the freighter heads for the new node and mines its resource (executable, static) | A freighter's hold carries one resource; switching resource empties it, on this path as on the Mine order without a node |
