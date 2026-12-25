# PR #2718: Granted weapons: the regeneration without `special`, first wait, class already aboard

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `extraWeapon` naming a `regeneration` without `special` | FO3, FO4, Roots | did nothing | heals hull and shields and repairs the systems: every other tick on a unit with special energy, every tick on one without; while the unit's weapons are switched off it stays on or off as it was | measured in Roots; FO3 and FO4 inferred from the same engine class |
| `extraWeapon` naming a weapon class the unit already has | FO3, FO4, Roots | granted a second one | not granted | read from the executable, static |
| first shot of a granted weapon, also of one carried to a replacement by `transferExtraWeapons` | FO3, FO4, Roots | at once | after its first wait, as every new weapon | read from the executable, static; the replacement's inferred |
