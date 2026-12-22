# PR #2488: ODF: buttonSlot tech gate for special-weapon buttons

Evidence grade: read from the executable, static (the lookup and the tree flags); the own-name lookup also read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| special weapon whose tech item the tree does not list | Sta2Classic, Fo3 | took a place in the craft's list and had a button | no place, no button | the engine lists a special only when the weapon is possible for the team: listed in its tree |
| special weapon listed as `-1` or `-2`, or needing a `-1` item | Sta2Classic, Fo3 | had a button | no button | those marks clear the item, and `-1` everything that depends on it |
| special weapon whose tree item is listed as not buildable | FleetOps4, Fo4 | had a button | no button | the hook's tech item must be possible; an unlisted weapon keeps its button (lookup not read) |
