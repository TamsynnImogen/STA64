# PR #2559: buttonSlot: a special press orders every craft with the weapon, ready or not

Evidence grade: read from the executables and the Fleet Operations hooks, static. Not measured in a running game. Armada I, Native, computer players and mission scripts are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buttonSlot`, who a special press orders | Sta2Classic, Fo3, FleetOps4, Fo4 | Only craft that could fire the weapon now | Every selected craft with the weapon and its technology, also when recharging, short of energy, cloaked or with its weapons off | The original's test asks only the technology and whether the craft is a copy (executable, static) |
| Special button enabled | Sta2Classic, Fo3, FleetOps4, Fo4 | Greyed when no craft could fire now (the later Fleet Operations builds: only a recharging single selection stayed enabled) | Enabled while any selected craft may use the weapon | Same test (executable, static) |
| Unready special without a target | Sta2Classic, Fo3, FleetOps4, Fo4 | Order refused, nothing happened | Tried once: no shot, nothing spent and nothing waits; it ends the craft's warp unless `warpEnable` is set, and a recharging or short weapon still applies its `regularWeaponDelay` | The original tries it once and stores no order (executable, static) |
| Targeted special, in reach, recharging or short of energy | Sta2Classic, Fo3, FleetOps4, Fo4 | Order refused, the craft went on with its old orders | Replaces the old orders and is used up without a shot; the follow-up (`switchToAttack`, `needTarget`) and `regularWeaponDelay` apply | The original's trigger takes the order before the weapon drops the shot (executable, static) |
| Targeted special with the weapons off | Sta2Classic, Fo3, FleetOps4, Fo4 | Order refused | Kept until the weapons are back; another order, a stop or the loss of the target ends it | The original tries such an order again every tick (executable, static) |
| Order that arrives in reach with an unready weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | Used up, without `regularWeaponDelay` | Used up, with `regularWeaponDelay` | Same trigger rule (executable, static) |
| Targeted special of a fully cloaked craft without `cloakEnable` | Sta2Classic, Fo3, FleetOps4, Fo4 | Order refused | The craft decloaks once in reach, then fires; for an order at a point only Fo4 decloaks, elsewhere the order waits | Executables, static |
| `allowBuildQueuePop`, whose class is asked | Fo3, FleetOps4, Fo4 | The builder's: 0 on a yard locked its whole queue, 0 on a ship did nothing | The queued item's: it stays through a cancel, a click and a stop, and the yard's other items go | The hooks ask the queued item's class (hooks, static) |
