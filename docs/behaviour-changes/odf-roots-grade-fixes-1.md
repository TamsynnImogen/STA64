# PR #2628: Roots ODF grades corrected, with fixes for five keys

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `overrideSubSystem` on a reflect weapon, speed boost, area effect, regeneration or point defence | Fleet Operations 3.x and 4.0, Roots | could not be switched on while the weapons were down, or was switched off again on every tick | goes off once when the weapons go down; switched on again it works and stays on | the trigger tests the key, and a running weapon does not test its carrier's weapons (read from the hooks and the executable, static) |
| `registerTargetHit = 0` | Fleet Operations 3.x and 4.0, Roots | the hit still drew idle allies, made a computer player call for help and keep its fleets fighting, and played the under-attack and after-combat voices | none of these | the struck object keeps no record of such a hit (read from the hooks, static) |
| `clearsFog = 0` on anything but a fighter (in Roots not asked of effect objects, see the next row) | Fleet Operations 3.x and 4.0, Roots | ignored | the object clears no live fog for its owner or allies, but still uncovers explored ground | the live scan passes over every object whose class sets it, the explored scan does not ask (read from the hooks and the executables, static) |
| `clearsFog = 0` on a fighter | Fleet Operations 3.x and 4.0, Roots | explored nothing | uncovers explored ground | as above |
| sight of an effect object (class `u_ball_obj`) | Roots | cleared fog within its `rangeScan` | none, live or explored, whatever `clearsFog` says | measured: such objects gave no sight with the key at 0 or 1, a craft with the same range did |
| the biomatter resource for a race with `planetCrewAccumulationModifier = 0` | Roots | the ordinary name; no shortage voice for any race | the other name in the cost list and the readout tooltips, and another voice event for the shortage | the race's value is tested for zero (read from the executable, static) |
| the biomatter shortage voice for every other race | Roots | silent | the ordinary event | as above |
| a yard without `repairSide` | Roots | ships dock on the left side | no side offset | the yard's root class leaves the value at zero (read from the executable, static) |
