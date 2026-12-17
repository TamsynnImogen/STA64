# Beneficial beams draw no hull impact on an unshielded target (P8 PR-F)

## Follow-ups

- [ ] Armada I reads `beneficial` in a beam impact consumer too; the Armada I profile keeps drawing the impact (paused with the Armada I lane).
- [ ] The Hit-event hull spark (`impacts.rs`, `stock_hull_hits.rs`) is not gated by `beneficial`; a beneficial beam normally lands no hull damage, so it draws none. A beneficial weapon that does hull damage still draws it: confirm against the original on the bench (#1772).
- [ ] A beneficial beam on a target that is not a craft (planet) has no shield up, so it draws no impact either; the original's treatment of planets is not separately established.
