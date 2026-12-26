# PR #2893: A builder gives up a site out of reach at once

Evidence grade: STA64's own rule; how the originals end a building order that cannot be carried out was not read or measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: a building order whose way only solids that stand still close (asteroid fields that do not move, stations, planets) | all, while path planning is on | The builder stood at the nearest point for up to a minute before the order ended | The order ends as soon as the builder stands there and the planner has looked for a narrow way in vain. What was paid comes back as before; the event `SiteOutOfReach` tells it apart. A way that ships or a moving field close for now still has the watch's minute, and so has one that Armada I's planner takes for open: it knows an asteroid field as a square of a set width, whatever the field's size | Waiting cannot open such a way |
| Computer player: the points round a site given up this way | those whose computer player searches the original's grid (the Armada II family) | Only the site itself sat out of the next searches, so the next builder could be sent right beside it | The points nearer to the site than the builder got, five steps of the grid at most, sit out as long as the site does | They are probably shut in with it |
