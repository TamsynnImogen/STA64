# PR #2863: A builder that cannot get to its site gives the station up

Evidence grade: STA64's own rule; how the originals end a building order that cannot be carried out was not read or measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: a craft on its way to a building site | all | Not watched. A builder that could not get to its site kept the order without end, and the station's cost where it is paid in advance | Watched as on a move: its route is planned again after 20 s without headway, and the order ends 40 s after the last replan without any. A builder that stands as near as it gets looks for a way every 5 s. The station is given up, what was paid comes back, and `OrderAbandoned` and `OrderBlocked` are raised as for a move. A craft that builds, or turns into its station, is not watched | A builder should not stand under an order it cannot carry out |
| Computer player: a builder whose order the watch ended | all | - | Free at once for the next station. The point it was sent to sits out of the site search for a while, as every point taken does | The computer should build elsewhere |
