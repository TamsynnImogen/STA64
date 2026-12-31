# ODF: guard orders keep station as in the original (PR #2389)

## Follow-ups

- [ ] Guard order, speed: the original scales a guard keeping station from its ward's speed, as it does for formation followers; STA64's guard flies at its own speed toward the station (interim). Tracked: #2233.
- [ ] Guard order, the ward's attacker: the original remembers who hit the ward last; STA64 keeps no such record and takes the nearest enemy aiming at the ward or ordered to attack it, from saved state only (interim). Tracked: #2233.
- [ ] Guard order, turning toward an enemy: the guard turns at its own turn rate while it holds near its far point; how the original's servo call treats speed there is not read (interim). Tracked: #2233.
- [ ] Guard order, a held guard: while its station point lies inside a stopped object and the ward is idle, the guard keeps its old target; if that target is unreachable, the stuck-order watch could end the order after its timeout. Check whether the watch should excuse a held guard. Tracked: #2233.
- [ ] Guard order, snapshot: the stored station offset is not range-checked on load (a forged huge offset is accepted). Tracked: #2233.
- [ ] Armada I special attack (`orders/a1_special_attack.rs`, pre-existing): it reads `Weapons::current_target`, whose guard-fire, special-fire and beneficial-pick rows are last tick's values and not saved, so a loaded sim could decide otherwise on its first tick. Use saved state only, as the guard now does. Tracked: #2233.
