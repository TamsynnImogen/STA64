# Special effects: repulsion wave, flux wave, clearing nebulae

Left over from the change of the same name.

- [ ] [A1 A2 FO3 FO4 Roots] Repulsion field (`rfield`): the original sets the craft's speed once and lets it wear off as for any craft without engines; STA64 keeps the speed until the engines return (read from the executable, static). `step_pushes` in `crates/sta_sim/src/specials/a2/push_wave.rs`.
- [ ] [A1 A2 FO3 FO4 Roots] Repulsion wave: the push has a height part, away from the wave's middle in space; STA64 pushes in the plane only.
- [ ] [FO3 FO4 Roots] `clearEffects`: which of the Fleet Operations additions (spying, field repair, revealing and the like) are effects the nebula ends is not read; STA64 leaves them on.
- [ ] [A2 FO3 FO4 Roots] `canOnlyAttackPlanets`: a special ordered at anything but a planet is refused for such a craft (read from the executables, static); STA64 asks it for regular weapons only.
- [?] [A2] Repulsion wave: does the caster go with its usual dying phase and death ring, or at once?
- [?] [A2] Flux wave with a `spinRate`: does a craft start a new spin each time its systems return under the wave?
- [?] [A2] Flux wave with an enemy station in reach: does it end at once?
- [?] Flux wave: in STA64's headless frames the growing wave itself is hard to see, only a red glow round the ship that fired it. Compare with the original on a bench (seen in frames; the original not measured).
