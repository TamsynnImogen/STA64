# PR #2779: Shots at directional shields end the shields-down effect

Evidence grade: read from the source of A2FOExtensions and from the library as installed, static. Not measured in the game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shields-down effect of a craft with authored directional shields (`directionalShields` and its sector strengths): a shot leaves the sector it strikes empty | Armada II, FO3, FO4, Roots | a running effect went on | it ends | read from A2FOExtensions, static |
| the same: a blast, or a shot whose shooter is gone, empties one sector while others hold charge | Armada II, FO3, FO4, Roots | the effect started | none starts until every sector is empty | read from A2FOExtensions, static |
| the same: one sector has charge again while others are empty | Armada II, FO3, FO4, Roots | the effect ran until no sector was empty | it ends with the first sector that has charge | read from A2FOExtensions, static |
