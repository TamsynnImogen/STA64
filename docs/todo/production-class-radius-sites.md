# Class radius for building sites (production/class-radius-sites)

- [x] Armada II family: an orbital station keeps its footprint as an obstacle to a new site (INTERIM); how the original tests the sites round a planet is not read. (done, fix/class-radius-last-uses: read; the square of its class radius, as for any other object)
- [?] Bench, stock Armada II: how near a station may be built to the long side of a long, thin station without `footprintBuffer`.
- [ ] Armada II family: a scout's flee point starts at the yard's model origin; the original starts at the middle of its shape, as building sites do.
- [ ] Armada I: how the computer player looks for a station's site is not read; STA64 keeps its own rings there.
- [ ] Armada II family: when no point round a base is free, the original's computer player goes on to its next base; STA64 goes on to wider rings round the same one.
- [ ] Fleet Operations 3, 4 and Roots: whether a ship whose engines are destroyed keeps a site away (INTERIM: it does not, as with whole engines).
- [ ] Armada II family: the rule that moves a goal off a standing object (`avoid/goal.rs`) searches a fixed distance round the ship; the engine widens that search by the largest object's radius and to whole cells. Take that over.
- [ ] Armada II family: the stuck-order watch can still end the order of a computer player's idle scout that is back at its start point beside its own yard, and now and then that of a warship. The scouts are not stuck by our reading (they are at their place); the warships are not traced.
- [ ] A craft that turns into its station is on the way and another builder is then sent to put a station beside its site: that order is not asked for the room the craft needs, so the craft can wait before its site until the stuck-order watch ends its order with the refund, after about a minute. Keep its room free.
