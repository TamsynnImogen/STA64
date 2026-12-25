# PR #2726: A given special leaves nothing behind that a save is refused for

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a special given for a time (`extraWeapon`, `extraWeaponTime`), when its time is over or a repair ability takes it | FO3, FO4, Roots | its recharge, regeneration, speed boost, aura, self-destruct countdown, reflector, gate, hologram and fusion stayed; the match could be saved, but the save was refused on loading | all of it ends with the weapon; a countdown that has run out still blows the ship up | the state is part of the weapon, which is deleted (recharge, regeneration, boost, aura, countdown: read from the hooks and the executable, static; the others inferred) |
| later given specials when an earlier one leaves | FO3, FO4, Roots | moved up a button, but their recharge and running effects stayed on the old one | recharge, effects, beams and waiting orders move along | same |
| gate, hologram or fusion started from a given or a taken special | A2, FO3, FO4, Roots | a save was refused while it ran; the open gate cost no `drainRate`; the fusion ended at once | works as from a special of the ship's own class | the three looked at the class's own specials only |
| guards of an object that leaves the map | all | ended on the next tick; a save in between was refused on loading | end at once | save fix; the guard flies the same way |
