# PR #2841: A ship that fell behind its formation flies on from a solid over its point

Evidence grade: STA64's own rule (ADR 0011 G6), not measured in the originals. Native is unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A follower far behind its formation flies to a point of its own, where its place was when it set out. That point lies inside a planet, a station or an asteroid field | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | It stopped at the edge and never counted as having reached the point. Once nobody else was under way the group ended, and the ship stayed there | At the edge it counts as having reached the point, takes up its place in the formation again and flies on to it | No ship is left behind |
