# PR #2665: units pick their own targets by one rule

Evidence grade: derelicts measured in Roots for a human's ships at red and yellow alert and on search and destroy; the computer's ships, the exempt race, the other games and the other rows read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| derelicts, own pick (idle and moving fire, assist, guard, attack without a target, a computer's pursuit) | Sta2Classic, FO3, FO4, Roots | shot at like any enemy | left alone, by humans and computers; an attack order, search and destroy and the ships of one race still take them | the engine's choice skips them |
| derelicts, automatic specials | Sta2Classic, FO3, FO4, Roots | could be the target, or the near or shielded enemy a special cast at a place asks for | neither, but still counted among the enemies nearby | the same choice |
| enemy inside a target-hiding nebula, the ship outside | Sta2Classic, FO3, FO4, Roots | assist, guard, attack without a target, search and destroy, a computer's pursuit and the pick after a `beneficial` special could take it, and the ship then never fired | none of them takes it | every pick asks the same test; the idle one already did |
| what a nebula hides, on the first tick of a game and after a load | Sta2Classic, FO3, FO4, Roots | not known yet, so a pick could take a hidden enemy | known before the first pick | a loaded game goes on as the saved one |
| best target behind a planet | Sta2Classic, FO3, FO4, Roots | passed over: an idle ship fired at the second best | kept: the ship holds its fire until the line is clear | the choice ignores planets, only the shot asks |

The last row corrects the row "target choice behind a planet" of PR #2181.
