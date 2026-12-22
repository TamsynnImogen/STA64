# transferStats carries timed effects and Roots colony state (PR #2473)

## Needs your check

- [?] transferStats: whether the hooks also copy the cloak, reveal, ram, extra-cooldown and resource timed effects onto the replacement (STA64 carries none of them); measure per effect kind in Roots, 4.0 and 3.x.
- [?] transferStats in Roots: which colony fields beyond the population the planet block copies (STA64 keeps only the population row; a colonizing ship stays with the source planet).

## Follow-ups

- [ ] transferStats: the weapon-slot status arrays between matching weapon counts (#2300), still the separate preserved-status path.
- [?] transferStats: effects the source cast on other objects (a drain on an enemy, a boost or aura it runs on others) keep naming the removed source id, as they do when any caster is removed; whether the hooks re-home them to the new craft is not traced.
- [ ] transferStats: the Roots planet test does not assert that the colonizer stays with the source planet (`copy_row` clears it on the copy); add the assertion.
