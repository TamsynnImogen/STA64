# Replace weapon state transfer and build-point exit (#2405, part of #2300)

## Follow-ups

- [x] `transferStats` (FO3, FO4, Roots): the hooks also copy several other timed effects unscaled; STA64 copies the same list (#2473, corrected by the `odf/transferstats-replace` PR) (#2300).
- [x] `transferStats` (Roots): the flag is the shipyard flag, not a planet flag; the block is the yard's rally point, which STA64 copies since the `odf/transferstats-replace` PR (#2300).
- [ ] `transferStats`: the hooks merge the old object's per-team visibility and seen masks into the new one's; STA64 keeps no such mask for ships (sight is derived each tick). Revisit if a reader of a ship's seen state appears (#2300).
- [ ] `buildHardpoint` (Armada II family): the fallback distance, the exit leg and the rally use STA64's horizontal bounding circle and the unit's collision radius, not the engine's class radius; the model-centre height leaves out sprite nodes (#2406).
- [ ] `buildHardpoint` (Armada II family): STA64 still moves an exit point that lies inside the yard's collision shape further out along the heading (its own rule); the original's exit stops at the computed distance (#2406).
- [ ] `transferStats` (FO3, FO4, Roots): a cloaked source whose weapons the cloak holds passes the switched-off weapons to the new craft as a system the step rule brings back; check that a cloaked replacement cannot fire for the tick between the step rule and the cloak's own hold. Read so far: the replace weapon's path carries the cloak state whenever both units have a device (read from the hooks, static; STA64 follows since the `odf/transferstats-replace` PR, and the carried cloak holds the weapons again); whether the original's cloak hold sets the weapons system offline is not established (review of #2405, #2300).
- [ ] `buildHardpoint` (Armada II family): only producers with a build list get the model-centre rally height; a trade rally from a station without one keeps the origin height. Check whether the original's rally for such stations also takes the sphere centre (review of #2405, #2406).
