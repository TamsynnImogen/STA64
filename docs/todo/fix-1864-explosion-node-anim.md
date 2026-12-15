# Explosion sprite nodes' animation (PR #1872)

## Needs your check

- [?] Roots bench: a ship's and a station's death glows fade out as in Roots; bench checklist #1772.
- [?] Fleet Operations 3.x and 4.0 bench: a flipbook explosion sprite whose node fade ends before its flipbook is cut at the fade's end, and the death glows fade in and out; bench checklist #1772.

## Follow-ups

- [ ] Explosion sprite nodes (#1864): `spr_anim::value` played once lerps from the last key back towards the first between the last key's time and the animation's length; whether the original does so when it plays once is not established (static follow-up). No stock or Fleet Operations explosion node animation is affected (their last key sits at the length).
- [x] Explosion sprite nodes (#1864): `animate_sprites` evaluates each node's animation per node and frame (a name lookup and two small allocations in `spr_anim::value`); hull sprite nodes evaluate once per name and frame (#1236). Share that when many explosions overlap. (accepted: Per-node animation allocation performance nit)
- [x] Explosion sprite nodes (#1864): a node whose animated colour is black is hidden because every explosion sprite is drawn additive; a sprite table's `@tmaterial` is not read for explosion sprites (no stock or Fleet Operations explosion sprite is alpha-blended). (accepted: Black nodes hidden by additive draw; no stock sprite alpha-blended)
