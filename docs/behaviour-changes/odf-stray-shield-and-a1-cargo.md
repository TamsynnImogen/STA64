# PR #2064: keys no original game reads are ignored (singular maxShield, Armada I cargo ship)

Evidence grade for every row: read from the executable, static (all five games scanned, ASCII and UTF-16).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `maxShield` (singular) | Sta2Classic, Fo3, FleetOps4, Fo4, Roots, Native | read first as the shield strength, ahead of `maxShields`; also a directional-shield total | not read; only `maxShields` counts | no game reads the singular spelling |
| `cargo_ship` class | Sta1Classic | accepted as a unit class | no object: the file is skipped with a load warning, with or without `unitName` | Armada I has no cargo ship class |
| `m_maxResource`, trader role of `aiName` | Sta1Classic | read as cargo capacity; `TraderProcess` gave the trader role | gone with the class: the file creates no object | Armada I has neither the key nor the class |
