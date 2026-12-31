# replacementEnemyOfAll: the enemy-of-all-unlike relation (PR #2270)

## Follow-ups

- [ ] The other readers of the object relation still ask the seats: the area launchers' and probes' hit condition (`combat/weapons.rs` area launch, `specials/a2.rs` probe hit), point defence (`combat/pd.rs`), the hit that raises an alert and counts for retaliation, a special that switches to an attack on its target, the automatic specials' enemy pick (4.0, Roots), boarding (derelict boarding included), kill credit for ranks, the Roots enemy-hit window of the invalid-target mark, freighter and mining enemy tests, the computer player's view, and whose hit an idle craft answers (an ally test). 4.0 data reaches the area launchers and derelict boarding. Each needs its engine reader checked for the object test before it moves to the unit-level relation (#2251).
- [ ] Shared sight and point-defence cover use the confirmed seat relation; whether the engine's sight sharing reads the object ally test with the flag is not traced (#2251).
