# Every definition field the simulation reads counts in the content digest (PR #2954)

## Needs your check

- [?] Join a match with one changed weapon key, for example `needTarget`. The join is refused and names the weapon.

## Follow-ups

- [ ] The guard test compares the names of fields and of the methods in `def.rs` that read raw keys. It does not find one that is digested in one game or for some classes only, or a field that shares its name with a digested field.
