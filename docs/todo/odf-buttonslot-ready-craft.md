# buttonSlot: special-weapon buttons count only craft that may fire now (PR #2539)

## Needs your check

- [x] Every Armada II profile: whether the original's "may fire now" test answers yes for a craft whose special is on (an active toggle drained of energy, recharging or with its weapons down). STA64 counts such a craft as able to fire (the sim's ready tests answer yes for an active special), so it lights the button and takes the plain press's switch-off. Read the test's energy and recharge branches for an active weapon, or bench (#1772). (read from the executable, static: the test has no energy, recharge or weapons-off branch, so an active weapon always counts; what this leaves open for craft that are not ready is in docs/todo/odf-roots-bench-sweep.md)
- [?] Bench (#1772), Roots first: a fixed-panel selection of two craft with the same toggle special, one recharging and off, the other on: stock Armada II lights the button, the Fleet Operations builds light it too; with both off and one recharging, a plain press orders only the other.
