# PR #<number>: Campaign difficulty changes damage, special weapons and Armada I computers, and has a control

Evidence for every rule: read from the executables, static. The Fleet Operations hooks do not touch these routines.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EASY_DAMAGE`, `HARD_DAMAGE` | A1, A2, FO | not read; the campaign level left damage alone | in a single-player campaign mission the human player's craft and stations take damage times the entry on easy, or on hard and hardcore; the engine's own value when the header has none | the damage routine scales by the level for the local human team |
| a mission script's `Damage*` | A2, FO | the points as given | times the same factor for the human player's craft, the part that passes on to the hull included | the calls go through the same routine |
| `EASY_`, `DEFAULT_`, `HARD_SPECIAL_WEAPON_FIRE_MODIFIER` | A1, A2, FO | not read; the engine's own values were fixed | the header's values set the wait between special weapons ships fire on their own, in a skirmish too | the engines read the entries |
| the level behind that wait | A1, A2, FO | the computer player's own level, medium in a campaign mission | in a campaign mission the mission's level for every team; elsewhere the computer player's level, or the one its start location fixes | the routine asks for the campaign level first |
| `MEDIUM_`, `HARD_AI_COST_AND_SPEED_HANDICAP` | A1 | not read; computer players built at the human player's time and cost | outside a scripted mission medium and hard computer players build in that share of the time and pay that share of the resources, truncated; easy is unchanged | the build time and cost getters of a computer team |
| campaign difficulty control | all | settings file only | a choice on the front end's Game options page; Armada I has no hardcore; it counts from the next mission start | the place is STA64's own choice |
