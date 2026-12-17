# Roots system, hit-location and repair keys follow each game (part of #883)

## Needs your check

- [?] The Armada II family weighs a system under a timed switch-off that still has hit points; STA64 also gives no weight to a system a script switched off (or a derelict's switched-off systems). Whether the engine's weight rebuild drops those too is not traced.
- [?] With the facing blend, STA64 starts from the authored percentages (an absent `hullHitPercent` a full share); whether the blend reads the authored or the rebuilt weights is not traced.
- [?] A script switching off the shield generator zeroes the shields in every profile (`edit_subsystem_switch`); in the Armada II family a switched-off generator otherwise leaves them absorbing. Whether the script disable zeroes them is not traced.
- [?] Passive hull regeneration in the Armada II family also runs during stasis and while the shields are held; the rule's gates name only a live, non-exploding, non-derelict craft allowed to repair. STA64 leaves out units still under construction, whose hull its build step drives. Bench a stasis-held, damaged craft and a damaged station under construction (#1772).
- [x] `invincible` (odf-m2-fo-build-replacement.md:5): the research notes say units die through the hull-damage routine, not the health setter; whether self-destruct, an explode order and a black hole's capture spare an invincible object in the Fleet Operations engines is not settled. STA64 has no collision or fall damage. (done: none of them reads the flag, so none spares the object (executable and hooks, static); pinned by `an_invincible_craft_is_still_destroyed_by_a_black_hole`, `a_black_hole_loss_charges_the_destroyed_cost_once`, `an_invincible_craft_can_self_destruct_but_one_that_cannot_die_cannot` and `an_invincible_class_still_explodes_on_a_script_explode`, #2183)

- [?] Stock cloak shields, Armada II family: the original counts the `shieldDelay` hold down only while the generator is on, the craft may repair, is not derelict, its shields are below maximum and its shield rate is above zero, and a hit at zero restarts it. STA64 reuses the nebula return (generator off-time, a fully repaired generator, then the delay; no restart on a hit). Bench a decloak with a damaged generator and a hit during the wait (#1772).
- [?] Roots `unsafeCloakDistance`: STA64 reads an absent key as zero (shields stay up under the stock cloak). Check what the engine reads for a device without the key.
- [?] Armada II family passive repair: a system destroyed by a hit and also switched off by a script mends and comes back on in STA64 (the latch wins); whether the script disable holds it in the original is not traced.
- [?] Armada I with `<system>RepairTime` absent: STA64 keeps yards and repair ships instant and passive repair at one second a point. Bench a damaged and a destroyed system without the key at a yard, under a repair beam and left alone (#1772).

## Follow-ups

- [x] `invincible` script property (odf-m2-fo-build-replacement.md:6): mapping it onto the class flag needs a per-object flag next to the cannot-die one; the unit flags have no free bit and formats are frozen until alpha. (done in #2158: the script property is a per-object flag, `Edit::Invincible`, apart from the cannot-die flag; test in `craft_systems_tests.rs`)
- [x] `repair/service.rs` keeps its own copy of the default `healthRate` share; use `combat::damage`'s constant there once #2116 is merged (not touched here to stay out of its functions). (done: `service.rs` reads `DEFAULT_HEALTH_RATE_SHARE`, odf/roots-system-keys)
- [x] Modified repair time: the Armada II family divides it by the repair factor of the craft's timed hyper effect, not by a team repair upgrade (no upgrade or research term enters the formula). (done: passive repair passes the divisor like yards and repair ships, odf/roots-repair-times)
- [ ] Stock cloak in the Armada II family: suppress the shields-down effect while the cloak holds the shields at zero (render side).
