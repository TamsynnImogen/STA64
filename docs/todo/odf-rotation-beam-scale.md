# Background spin direction and class; beam scales unclamped (odf/rotation-beam-scale)

## Needs your check

- [?] Bench (#1772), Armada II family: top-down view of a black hole and of a `planet_obj` with `Rotation = 1.0` in a test mod: counter-clockwise? (end-to-end check of the handedness derivation; STA64 shows it as `+rate` about Bevy's +Y.)
- [?] Bench: ion storm turns clockwise; measure its period at two fixed frame rates (the original steps once per drawn frame) and in network play; do nested mesh nodes turn visibly faster than their parent?
- [?] Bench: model beam ordnance with `lengthScale = 0` (nothing, or streaks?), `lengthScale = -5` (mirrored behind the ship; inside-out or normal?), `radiusScale = 0` (invisible?), `radiusScale = -2.5` (unchanged?), and a Borg bore ordnance with both keys removed (invisible?). STA64 draws nothing for zero, the mirrored model for a negative length and the rolled model for a negative radius (INTERIM, inferred).

## Follow-ups

- [ ] INTERIM: the ion storm spins at `Rotation` radians per sim tick (`IONSTORM_STEP_HZ` in `render/spin.rs`); the original steps per drawn frame. Pick the final cadence after the bench answer.
- [x] INTERIM: the ion storm turns its whole model about its up axis; the original turns every mesh node in its own frame and compounds down the hierarchy (identical for a single-mesh model). Done in odf/rotation-spin: each mesh node turns in its own frame.
- [ ] Armada I `Rotation` is not measured: STA64 keeps the earlier rule there (`background_obj` and black hole turn at `-Rotation`, no ion storm). Measure it and move it to the family rule if it matches. Native keeps the same rule.
- [ ] Armada I and Native replace a model beam `lengthScale` / `radiusScale` of zero or below by their one default; not measured.
- [x] A planet that is tilted spins about a doubly tilted axis in the original (the world components of its up vector are used as local-frame angles); STA64 spins about the pivot's up axis. Done in odf/rotation-spin.
- [ ] Beam drawn at zero scale: hide the entity (`Visibility::Hidden`) instead of a zero transform, so the normal matrix stays defined; check with a bench frame (review of #2501).
