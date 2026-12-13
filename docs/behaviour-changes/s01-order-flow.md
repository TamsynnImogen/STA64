# PR #1900: Extra-weapon cap, the COMBAT flag, switchToAttack and warpEnable follow each game

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| COMBAT type bit (`combat`) | Sta2Classic, Fo3, FleetOps4, Fo4 | any armed craft took attack, transport attack and search-and-destroy | a craft whose class lacks the bit (absent counts as off) refuses those orders; auto-fire is unchanged | the engine's can-handle-new-command check reads the bit |
| `switchToAttack`, `needTarget` | Sta2Classic, Fo3, FleetOps4, Fo4 | a special left the craft's order as it was | after a special that took: enemy target (ordnance without `forceInvalidateTarget`) becomes an attack on it, any other special an untargeted attack; key off and `needTarget` on stops the craft; a cloak stops a craft in an attack state | the engine's commanded-special follow-up |
| `warpEnable` | Sta2Classic, Fo3, FleetOps4, Fo4 | a special ordered at warp left the warp | a special on a weapon without the key ends the craft's warp and its movement and attack orders | the command handler cancels warp |
| `maxExtraWeapons` | Sta2Classic, Fo3, FleetOps4, Fo4 | the tech-assimilation beam was always offered; stolen weapons were capped, granted extra weapons (Fleet Operations ordnance) were not | the beam is offered only below the cap; granted extra weapons are capped as well | the add routine and the beam's availability test read the cap |
| Replay format | all | format 36 | format 38 (37 is taken by #1899); 36 and 37 are refused | order-flow rules change a craft's orders after a special |
