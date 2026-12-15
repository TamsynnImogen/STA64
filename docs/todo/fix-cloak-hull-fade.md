# Cloaked and building hulls fade under hull lighting

## Needs your check

- [?] Cloak opacity on the hull look in a running game of each profile: an own ship engaging, cloaked and disengaging, and an own ship captured while cloaked.

## Follow-ups

- [ ] Armada I cloak transition (bench): count the opacity steps over one engage of a single cloaking craft against the engage's duration, and set STA64's per-tick advance to the same steps per second. (settled: In Armada I the shared cloak-transition opacity moves by a fixed step on each simulate call of any transitioning cloaking device, not by elapsed time; the device's own timer is time-based. How many simulate calls the game makes per second is not settled statically; read from the executable, static)
- [ ] Hull fade: a faded unit's copy of a hull material does not follow the viewer's team-colour key (T) while faded; it does after the fade ends.
- [ ] Hull fade: a blended hull draws its own overlapping faces in mesh order, without depth sorting inside a part; compare with the original's cloaked draw order.
- [x] Hull fade: more than the fade buffer's slots of units faded at once leaves the rest opaque (logged once). (accepted: Fade buffer slot limit logged once; rare edge case)
- [x] Hull fade (review of #1947, medium): a look or profile switch (`update_view`) while a unit is faded rebuilds only the materials `HullSource.hull` names, which are the unit's copies; the shared material a faded part returns to at full opacity keeps the old look (always so for a part with its own emissive-mapped material) until a new part of that source takes the hull look. Rebuild `FadedHull::shared` in the switch too, with a test that switches the look while cloaked and then decloaks.
- [x] Hull fade (review of #1947): a part that leaves its unit's hierarchy while faded keeps `FadedHull` and a copy naming the unit's slot, which another unit may take once it is freed.
- [x] Hull fade (review of #1947): no test toggles hull lighting (H) while a unit is faded; cover the PBR copy and the hull copy handing over both ways.
