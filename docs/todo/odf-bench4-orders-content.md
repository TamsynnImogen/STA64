# canAttack and load warnings (#1763, #1766, #883)

## Needs your check

- [?] Bench: the attack cursor and button for a `canAttack = 0` craft (static: no game reads the key for either).

## Follow-ups

- [ ] `canAttack` (#1766): the AI's own repair and queue handlers that read the key (the engine breaks such a craft off) are not modelled (#2050).
