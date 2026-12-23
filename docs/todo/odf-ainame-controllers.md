# aiName: controller idle routines, hidden pods and objects without a controller (PR #2509)

## Needs your check

- [?] Roots and Fleet Operations: computer-owned hidden pods that name the starbase controller and carry specials now cast them on their own; confirm in a skirmish that no helper pod casts where it did not in the original (#2400).
- [?] Stock Armada II and Fleet Operations 3.x and 4.0: a repair ship at the lowest special-weapon autonomy no longer looks for ships to repair on its own; confirm against the default autonomy the install's game rules set (#2400).

## Follow-ups

- [x] Roots: the install's only repair-ship class names the craft controller, so with the search now the repair ship controller's alone no Roots repair ship repairs on its own, and the Roots medium-autonomy rule in `repair/ship.rs` is never reached with stock Roots data. Whether Roots' patched craft routine (the branch after the computer-player test) adds a repair search is not read; until it is, keep the earlier rule on Roots (accept the craft routine there too in `auto_repair`) or confirm the loss (#2400). Fixed in #2509: Roots accepts the craft routine too (interim, until the patched routine is read). Superseded in #NNNN: the patched craft routine has no repair search, so the interim is gone.
- [x] Hidden pods run as props, and `Autonomy::spawned` stores levels only for craft and stations, so a real pod keeps the engine default (lowest special-weapon autonomy) and `eligible_automatic_caster` never lets it cast; the pod test sets the autonomy by hand. Give a pod that runs a controller the class's default levels at spawn (or establish the original's level for it) so the casts described above happen in play (#2400). Fixed in #2509: a pod that runs a controller gets a craft's creation levels, a computer player's included.
- [x] Roots changes the craft idle routine (a cloak test removed, a branch after the computer-player test, the ally-assist test replaced) and the colony ship and repair ship routines; those changes are not read yet, so Roots keeps the stock routine in STA64 (#2400). Read; the repair gates, the ignored repair order and the marker freighter's idle mining built in #NNNN; the computer red-alert pursuit and the colony ship's changes stay open in `odf-ainame-idle-roots.md`.
- [ ] The salvage controller's idle towing of derelicts for an unowned scavenger when marauders may steal is not modelled; owned scavengers run the craft routine (#2400).
- [ ] The fighter controller (Fleet Operations 4.0 and Roots) on a class other than the fighter's: its guard of the carrier (orbit it, attack what threatens it, search and destroy without one) is not modelled; it runs the craft routine (#2400).
- [ ] The mine array's chase and return home run by class label; in the original they are the mine controller's, so a mine array naming another controller would not chase. A mine controller on a class other than the mine array does nothing (inferred) (#2400).
- [ ] The repair ship controller's search runs only on the repair ship class; what the controller does on another class is not traced (#2400).
- [ ] `GetCurrentCommand` on an object without a controller: the original reports the command the object was created with (inferred: none); STA64 answers the "go" number it uses for every mode it does not tell apart (#2400).
- [ ] Command palette of an object without a controller: the original keeps every button enabled and lights red alert, the lowest special-weapon autonomy, high movement and the first attack mode; STA64's palette keeps the buttons enabled and the view reports that alert and those autonomies, but whether its attack-mode button lights the first mode is not checked (#2400).
- [ ] The hook key on the research pod class that switches its update to the craft's (Roots and Fleet Operations 4.0) is not identified and not modelled (#2400).
- [ ] Whether a script or a hook weapon can aim at a hidden pod marked `invalidAsTarget` is not traced (#2400).
- [ ] The point-defence toggle of an object without a controller goes through its controller (inferred) and is refused with every order; Roots' point-defence cooldown value is not established (#2400).
