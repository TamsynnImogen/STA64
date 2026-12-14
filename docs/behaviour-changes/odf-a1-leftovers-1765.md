# PR #NNNN: Armada I fire arc, collision radius, life-support drain and repair-time units follow the original

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `restrictFireArc` | Sta1Classic | an arc only with a positive `fireArc` and the A2X arc switch on, so restricted weapons fired all round | a restricted weapon fires only inside a fixed horizontal wedge about the bow (half-angle about 30 degrees); `fireArc` is not read | Armada I has no `fireArc` key; its arc test uses a fixed engine wedge (read from the executable, static) |
| `collisionRadius` | Sta1Classic | parsed, no effect on any size | a positive value is the unit's radius instead of the model's | Armada I's object constructor takes it as the object radius when above zero (read from the executable, static) |
| life-support drain at `lifeSupportLoss` 0 | Sta1Classic | no drain | the flat one crew per second while life support is down | Armada I's drain has no rate test (read from the executable, static; moderate confidence on its guard) |
| `<system>RepairTime` at yards and repair beams | Sta1Classic | seconds per hit point | the time for the whole system: seconds per hit point = the value over the system's hit points | Armada I stores the key per point as the time over the hit points (read from the executable, static) |
