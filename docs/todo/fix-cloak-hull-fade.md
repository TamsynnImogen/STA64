# Cloaked and building hulls fade under hull lighting

## Needs your check

- [?] Cloak opacity on the hull look in a running game of each profile: an own ship engaging, cloaked and disengaging, and an own ship captured while cloaked.

## Follow-ups

- [ ] Armada I cloak transition: how many cloaking-device simulate calls the original makes per second is not established; STA64 advances the shared opacity once per sim tick per transitioning device, which may run it faster or slower than the original (bench: count the steps over one engage).
- [ ] Hull fade: a faded unit's copy of a hull material does not follow the viewer's team-colour key (T) while faded; it does after the fade ends.
- [ ] Hull fade: a blended hull draws its own overlapping faces in mesh order, without depth sorting inside a part; compare with the original's cloaked draw order.
- [ ] Hull fade: more than the fade buffer's slots of units faded at once leaves the rest opaque (logged once).
