# Replace weapon state transfer and build-point exit (#2405, part of #2300)

## Follow-ups

- [ ] `transferStats` (FO3, FO4, Roots): the hooks also copy several other timed effects unscaled (sight given to another side, timed drains, a speed effect, invulnerability, a pause, and the hooks' own timed effects); STA64 copies only the slow and the timed disables (#2300).
- [ ] `transferStats` (Roots): when both objects carry one object-type flag (planets, inferred) the hook copies a block of their colony state; STA64 replacement results are ships and stations only (#2300).
- [ ] `transferStats`: the hooks merge the old object's per-team visibility and seen masks into the new one's; STA64 keeps no such mask for ships (sight is derived each tick). Revisit if a reader of a ship's seen state appears (#2300).
- [ ] `buildHardpoint` (Armada II family): the fallback distance, the exit leg and the rally use STA64's horizontal bounding circle and the unit's collision radius, not the engine's class radius; the model-centre height leaves out sprite nodes (#2406).
- [ ] `buildHardpoint` (Armada II family): STA64 still moves an exit point that lies inside the yard's collision shape further out along the heading (its own rule); the original's exit stops at the computed distance (#2406).
- [ ] `transferStats` (FO3, FO4, Roots): a copied timed disable keeps its source; when the old unit was its own source (a field weapon holding its own caster's engines while its cloud grows), the copy's source is the removed unit, which the snapshot check for that effect refuses. Map a self-applied source onto the new unit and add a save round trip (review of #2405, #2300).
- [ ] `transferStats` (FO3, FO4, Roots): a cloaked source whose weapons the cloak holds passes the switched-off weapons to the new craft as a system the step rule brings back; check that a cloaked replacement cannot fire for the tick between the step rule and the cloak's own hold (review of #2405, #2300).
- [ ] `buildHardpoint` (Armada II family): only producers with a build list get the model-centre rally height; a trade rally from a station without one keeps the origin height. Check whether the original's rally for such stations also takes the sphere centre (review of #2405, #2406).
