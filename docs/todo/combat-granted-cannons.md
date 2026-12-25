# Granted cannons and area launchers (combat/granted-cannons)

## Follow-ups

- [ ] `[FO3 FO4 Roots]` `targetLoop` on a granted cannon: STA64 keeps no memory of its last volley, so it does not turn to other targets (#2574). No weapon that Roots or Fleet Operations 4.0 gives uses the key; Fleet Operations 3.x data does (read from data).
- [x] `[FO3 FO4 Roots]` A granted `replaceweapon` that starts by itself (no button) does not start: the check for such weapons looks at built-in ones only (#2745). (done: `Sim::schedule_granted_replacement`, combat/granted-replace)
- [ ] `[FO3 FO4 Roots]` A granted area launcher whose ordnance does no damage and has no hit effect STA64 knows does nothing; it goes with the ordnance effects (#2573). Roots defines such a launcher, with an ordnance of class `plasmaoverdrive`, but nothing in play gives it (read from data). That class puts the chant's factors on the craft that fires, for `specialValue`, when the shot starts, hit or not (read from the executable, static); no STA64 code reads the class yet.
- [ ] `[FO3 FO4 Roots]` A granted weapon was measured to be triggered on every update, in a fight or not, with a regeneration in Roots only. STA64 takes the same for a granted area launcher (inferred); a granted cannon fires only when the ship's built-in ones may, by its alert and orders. Measure both.
- [ ] `[FO3 FO4 Roots]` A granted area launcher holds its fire under a cease-fire order and while its ship is ordered to fire at a point (inferred, not measured).
- [ ] `[A2 FO3 FO4 Roots]` An area launcher without `special` that is built into a craft takes the ship's target like a gun; whether the original lets it search around the ship is not established.
- [x] `[FO3 FO4 Roots]` The button of a granted `replaceweapon` was missing and its order dropped (#2745). (done: `Sim::ordered_special`, combat/granted-replace)
- [ ] `[FO3 FO4 Roots]` A granted `resourceweapon` or point defence with a button does not answer its press: the order looks at built-in ones only. No weapon that Roots gives is one (read from data); the other two were not checked.
- [ ] `[FO3 FO4 Roots]` A granted special with a button (`buttonSlot` above zero) other than a `replaceweapon` is ready at once instead of on its first wait. No weapon that Roots gives in play is one (read from data).
