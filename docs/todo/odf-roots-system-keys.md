# Roots system, hit-location and repair keys follow each game (part of #883)

## Needs your check

- [?] The Armada II family weighs a system under a timed switch-off that still has hit points; STA64 also gives no weight to a system a script switched off (or a derelict's switched-off systems). Whether the engine's weight rebuild drops those too is not traced.
- [?] With the facing blend, STA64 starts from the authored percentages (an absent `hullHitPercent` a full share); whether the blend reads the authored or the rebuilt weights is not traced.
- [?] A script switching off the shield generator zeroes the shields in every profile (`edit_subsystem_switch`); in the Armada II family a switched-off generator otherwise leaves them absorbing. Whether the script disable zeroes them is not traced.
- [?] Passive hull regeneration in the Armada II family also runs during stasis and while the shields are held; the rule's gates name only a live, non-exploding, non-derelict craft allowed to repair. STA64 leaves out units still under construction, whose hull its build step drives. Bench a stasis-held, damaged craft and a damaged station under construction (#1772).
- [?] `invincible` (odf-m2-fo-build-replacement.md:5): the research notes say units die through the hull-damage routine, not the health setter; whether self-destruct, an explode order and a black hole's capture spare an invincible object in the Fleet Operations engines is not settled. STA64 has no collision or fall damage.

## Follow-ups

- [ ] `invincible` script property (odf-m2-fo-build-replacement.md:6): mapping it onto the class flag needs a per-object flag next to the cannot-die one; the unit flags have no free bit and formats are frozen until alpha.
- [ ] `repair/service.rs` keeps its own copy of the default `healthRate` share; use `combat::damage`'s constant there once #2116 is merged (not touched here to stay out of its functions).
