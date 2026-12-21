# Replace weapon state transfer and build-point exit (#NNNN, part of #2300)

## Follow-ups

- [ ] `transferStats` (FO3, FO4, Roots): the hooks also copy several other timed effects unscaled (sight given to another side, timed drains, a speed effect, invulnerability, a pause, and the hooks' own timed effects); STA64 copies only the slow and the timed disables (#2300).
- [ ] `transferStats` (Roots): when both objects carry one object-type flag (planets, inferred) the hook copies a block of their colony state; STA64 replacement results are ships and stations only (#2300).
- [ ] `transferStats`: the hooks merge the old object's per-team visibility and seen masks into the new one's; STA64 keeps no such mask for ships (sight is derived each tick). Revisit if a reader of a ship's seen state appears (#2300).
- [ ] `buildHardpoint` (Armada II family): the fallback distance, the exit leg and the rally use STA64's horizontal bounding circle and the unit's collision radius, not the engine's class radius; the model-centre height leaves out sprite nodes (odf-fidelity issue for the build point).
- [ ] `buildHardpoint` (Armada II family): STA64 still moves an exit point that lies inside the yard's collision shape further out along the heading (its own rule); the original's exit stops at the computed distance.
