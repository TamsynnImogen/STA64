# Granted cannons and area launchers (combat/granted-cannons)

## Follow-ups

- [x] `[FO3 FO4 Roots]` A granted `replaceweapon` that starts by itself (no button) does not start: the check for such weapons looks at built-in ones only (#2745). (done: `Sim::schedule_granted_replacement`, combat/granted-replace)
- [ ] `[FO3 FO4 Roots]` A granted area launcher whose ordnance does no damage and has no hit effect STA64 knows does nothing; it goes with the ordnance effects. Roots defines such a launcher, with an ordnance of class `plasmaoverdrive`, but nothing in play gives it (read from data). That class puts the chant's factors on the craft that fires, for `specialValue`, when the shot starts, hit or not, and lights that craft with the chant's glow (read from the executable, static); no STA64 code reads the class yet.
- [ ] `[FO3 FO4 Roots]` A granted weapon was measured to be triggered on every update, in a fight or not, with a regeneration in Roots only. STA64 takes the same for a granted area launcher (inferred); a granted cannon fires only when the ship's built-in ones may, by its alert and orders. Measure both.
- [ ] `[A2 FO3 FO4 Roots]` An area launcher or area cannon without `special` that is built into a craft is only set off by the ship's regular fire. It then searches round its own ship within its range and hits every acceptable object up to its count limit, not the ship's target (read from the executable, static). STA64 fires it at the ship's target.
- [x] `[FO3 FO4 Roots]` The button of a granted `replaceweapon` was missing and its order dropped (#2745). (done: `Sim::ordered_special`, combat/granted-replace)
- [ ] `[FO3 FO4 Roots]` A granted `resourceweapon` or point defence with a button does not answer its press: the order looks at built-in ones only. No weapon that Roots gives is one (read from data); the other two were not checked.
