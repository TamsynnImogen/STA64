# The bio pulse's formation and shots

Armada II family; the originals' side of every item is read from the executables, static.

## Differences to accept or to follow

- [ ] An order to a main unit without enough supporters in the selection takes the nearest of the player's own in the weapon's range (STA64's earlier rule, kept so that scripts and single-ship orders work). The original's button is off then, and only ordered ships take part.
- [ ] A stop ends the pulse. In the original it leaves the group waiting.
- [ ] A target that moves off while the group flies to it is followed. The original's group goes to the point it chose at the start.
- [ ] A supporter is not checked for facing along the main unit before the group sets off; the original asks for that. The circle does not pitch with a target at another height; the original turns it along the line to the target.

## Missing

- [ ] From the approach to the end the original's main unit cannot have its engines disabled.
- [ ] The special button stays on with too few of the ships selected, and the press then does nothing when too few are near. The original turns it off; a fusing weapon does here (`ships_to_fuse`).
- [ ] A bio pulse ordered without the research says nothing; other specials name what is missing (`StartRefused`).
- [ ] A stance or special autonomy the player sets while a pulse runs is replaced by the earlier one when it ends. The original restores the earlier one too (executable, static); decide whether the player's should win.
- [ ] A new order for the same pulse while it runs starts it again from the gathering, so a mission script that repeats the order faster than the ships gather never fires. Measure what the original does.
- [ ] A pulse whose `specialEnergyLossRate` is 0, or is made up by the recharge, runs until the target is gone or an order ends it, as in the original (executable, static).
- [ ] A press without a target, and the cast itself, skip the steps other specials run after an order (`after_commanded_special`): the press a script can ask for, and the mark on the target.
- [ ] The computer voice's line for a cancelled weapon when a bio pulse breaks up.
- [ ] `IsBiopulseFleet` in mission scripts still answers no for a group at a bio pulse (`crates/sta_mission/src/api/a2/fleets.rs`).

## Needs your check

- [?] Bench, stock Armada II: whether a plain move order to one ship breaks the group up (read so; the command's number was not traced from the click), whether the circle stands upright, and whether the group backs off when it is too near.
