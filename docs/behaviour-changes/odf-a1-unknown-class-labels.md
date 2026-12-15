# PR #2070: Armada I profile: ODFs with a class label Armada I does not have create no object

Evidence grade for every row: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `classLabel` naming a class Armada I does not register | Sta1Classic | any label on STA64's unit class list, or any non-empty label with `unitName`, made a unit | no object: the file is skipped with a load warning, with or without `unitName` | Armada I looks the label up in the object classes it registers at start-up; a missing label yields no class, and there is no default class |
| `craft` class | Sta1Classic | a unit | no object, as above (Armada I's own ships use `wingman`) | Armada I registers no object class under that label |
| `cargo_ship` class | Sta1Classic | skipped by its own rule (#2064) | skipped by the general rule, same warning text | the cargo-ship rule is one case of the general one |
