# Building and falling apart

- [ ] Roots: which model it picks for a cocoon is not read (STA64: the evolver's `cocoon`, else the stock cocoon).
- [ ] A craft whose recycling has started takes no new order in the original, so it cannot be cancelled then (Armada II, read from the executable, static); in STA64 any order ends it (`economy/recycle.rs`) and the craft is whole again.
- [ ] A recycling that has started and loses its yard, and whether a unit being recycled can be clicked: not read (STA64: whole again at once, without pieces; it can be clicked).
- [ ] A damage or light part that should go out while its unit is recycled can show again when the recycling is cancelled, until the next change of its state (`hide_recycled` cannot see the request).
- [ ] A recycled unit shot down that leaves sight in its dying phase and returns is drawn whole and leaves the pieces of its whole hull.
- [ ] Armada I: whether a unit being recycled comes apart (STA64: as in the Armada II family), what a cancelled build and a build whose builder dies leave on screen, and whether a starbase without `buildAnimation` keeps still while it builds, are not read (STA64: the unfinished model goes at once; the starbase plays its tracks).
