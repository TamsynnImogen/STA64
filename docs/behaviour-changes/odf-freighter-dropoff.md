# PR #2140: Freighters unload only where each game allows

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Mine order without a node, loaded freighter, no station of its team takes its cargo | Sta2Classic, Fo3, FleetOps4 | Headed for a station that did not exist and stayed where it was with its load | Keeps its load and picks a node from where it stands at once (executable, static; stock bench run agrees for a full hold) | The engine looks for a drop-off first and, finding none, goes on to pick a node |
| Mine order without a node, loaded freighter | Fo4 | Unloaded at the nearest station first, then picked a node from there | Picks a node from where it stands at once, whatever it carries; a full hold sends it home as usual (executable, static) | Roots' engine replaces the mining step and does not look for a station there once the order has cleared the dock |
| Mine order without a node, cargo of one resource, no station takes it, the picked node gives another | Sta2Classic, Fo3, FleetOps4, Fo4 | Headed for a station that did not exist and stayed | The hold is emptied and the freighter mines the node's resource (executable, static) | A freighter's hold carries one resource; switching resource empties it |
