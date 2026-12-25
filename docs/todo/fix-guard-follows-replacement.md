# Guards follow a ward that is replaced (fix/guard-follows-replacement)

- [?] Fleet Operations and Roots: guards of a ship or starbase that a replacement weapon swaps (`replacementRegisterAsNew = 0`) go on with the new one; compare with the original.
- [ ] The hooks give the engine's follow order, which the ships behind the leader of a formation move carry out, the same second look for a leader that was swapped (read from the hooks, static). STA64 has no such order; look at what the ships of a formation do when their leader is swapped on the way.
- [ ] A guard with `replacementMaintainOrders` whose ward is swapped while the guard is busy with something the hooks do not record (a special weapon), and that is then swapped itself, hands on no guard order: `OrderRecords::remove` forgets the record that names the old ward. Move the record to the ward's successor; whether the hooks still find the ward then is not read.
- [ ] Guards go on with a ward that changes class with a new owner, also when that owner is now an enemy. Inferred from the other changes of class; read what the original does.
