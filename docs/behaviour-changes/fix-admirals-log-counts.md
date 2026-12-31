# PR #0000: What the Admiral's Log counts

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ships and stations built (Military, Build and Score screens) | Sta2Classic, Fo3, FleetOps4, Fo4 | those built in the match, or come of a change of class | every entry of the Ships list, so those a side starts with or a script brings count too | the engine counts the entries; it raises the military score |
| strength on the Timeline | Sta2Classic, Fo3, FleetOps4, Fo4 | finished, living craft of a class the lists have a group for | every craft and station there is, also one under construction or going down, at its full cost | the engine sums its list of craft without asking for their state |
| a Timeline column without any strength | Sta2Classic, Fo3, FleetOps4, Fo4 | the icons due there moved to the next column | they are lost | the column takes them and draws nothing |
| what a battle is | Sta2Classic, Fo3, FleetOps4, Fo4 | losses less than 20 seconds apart, anywhere | fighting at one planet: a hit on an enemy opens it, and it ends after five minutes without a new fighter or a loss. A target counts again after five minutes. A map without planets has one place | the engine keeps battles by place |
| ships lost in a battle | Sta2Classic, Fo3, FleetOps4, Fo4 | every loss in the time window | fighters of that battle that somebody destroyed, in Armada II also those boarders took | same |
| a ship boarders took | Sta2Classic | stayed on the old owner's list | ends there as taken, or assimilated, and opens an entry for its new owner, which counts as built | the engine writes both |
| a ship destroyed on its way to be decommissioned | Sta2Classic | recycled | destroyed | only a finished decommission is recorded as recycled |
| a derelict a neutral scavenger took home | Sta2Classic, Fo3, FleetOps4, Fo4 | recycled | the game's own word for it | the engine has an end of its own for it |
| `Entity:replace` by something that is no ship or station | Fo3, FleetOps4, Fo4 | recycled | the entry has no end | read from the hook, static |
| the log after loading a save | Sta2Classic, Fo3, FleetOps4, Fo4 | began at the load | goes on from the save | STA64's own: whether the originals keep it is not read |

A save now holds the log. A save made before has none, and its log begins at the load, as before.
