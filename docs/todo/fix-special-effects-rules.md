# Special effects: repulsion wave, flux wave, clearing nebulae

Left over from the change of the same name.

- [ ] [A1 A2 FO3 FO4 Roots] Repulsion wave and field: the push has a height part, straight away from where it starts; STA64 pushes in the plane only.
- [ ] [FO3 FO4 Roots] `clearEffects`: which of the Fleet Operations additions (spying, field repair, revealing and the like) are effects the nebula ends is not read; STA64 leaves them on.
- [ ] [A2 FO3 FO4 Roots] `canOnlyAttackPlanets`: a special ordered at anything but a planet is refused for such a craft (read from the executables, static); STA64 asks it for regular weapons only.
- [?] [A2] Repulsion wave: does the caster go with its usual dying phase and death ring, or at once?
- [?] [A2] Flux wave with a `spinRate`: does a craft start a new spin each time its systems return under the wave?
- [?] [A2] Flux wave with an enemy station in reach: does it end at once?
- [?] Flux wave: in STA64's headless frames the growing wave itself is hard to see, only a red glow round the ship that fired it. Compare with the original on a bench (seen in frames; the original not measured).
- [ ] [A2 FO3 FO4 Roots] A craft docked at a yard is hurt by a repulsion wave but stays in the dock; the original sets its speed like any other's, and what its dock then does is not read.
- [?] [FO4 Roots] Repulsion wave and special weapon autonomy: in Armada II an idle ship of a player never fires the wave by itself on the lowest level, the default there; on the middle and highest level it fires as soon as its friends near it, itself not counted, do not outnumber the enemies, and is destroyed (measured in the running game; STA64's rule agrees by reading). Still open: whether a computer player's ship does so in a real match (not settled), and Fleet Operations 4 and Roots, where the default level is the highest, so an idle ship would fire it by itself (not measured).
