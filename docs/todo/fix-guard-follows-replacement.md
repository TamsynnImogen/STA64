# Guards follow a ward that is replaced (fix/guard-follows-replacement)

- [?] Fleet Operations and Roots: guards of a ship or starbase that a replacement weapon swaps (`replacementRegisterAsNew = 0`) go on with the new one; compare with the original.
- [ ] The hooks give the engine's follow order, which the ships behind the leader of a formation move carry out, the same second look for a leader that was swapped (read from the hooks, static). STA64 has no such order; look at what the ships of a formation do when their leader is swapped on the way.
- [ ] Evolution: some guards still end their order away from a ward that was not replaced, in a handful of our test runs. Find out why.
