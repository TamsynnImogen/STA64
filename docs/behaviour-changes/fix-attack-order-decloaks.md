# PR #2996: An attack order decloaks ships whose cloaking device sets cloakEnable

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cloakEnable` on an attack order given to a fully cloaked ship | Sta2Classic, Fo3, FleetOps4, Fo4 | Any weapon aboard with the key kept the cloak. The originals' cloaking devices set it themselves, so an attack order decloaked none of those ships | The ship decloaks. The key is asked only of the special an order fires, as before for a special with a target. Allied cloak auras, the Fleet Operations cloak with `disableWeapons = 0` and Roots' fire-from-cloak class still keep it | Attack decloak measured on stock Armada II; which weapon is asked: read from the stock and the Roots executable and the Fleet Operations hooks, static |
