# The probe torpedo per game (#2253)

## Follow-ups

- [ ] A non-special area launcher with other ordnance than a probe fires as a plain weapon on a craft in the Armada II family, where the engine lets it search around itself (on an effect object it does: `combat::effect_objects`).
- [x] The area cannon's further `hitCondition` values hold for probes too (done: `combat::hit_condition`, combat/hit-condition).
- [ ] The area launcher fires only while its owner's special energy covers the launcher's cost and its toggle is on, and each shot subtracts the cost (read from the executable, static); STA64 fires probes on the shot timer alone.
- [x] Presentation: a probe draws its sprite and the launcher plays its fire sound in the original; STA64 draws no probe and raises no fire event for it. (done: `render::fx::probes`, fix/reported-specials)
