# PR #1745: HUD officer text keys, hover-bar percent sign and trade label follow each game

Evidence grade for every row: read from the executable, static (Armada I, stock Armada II; the Fleet
Operations engines and hooks leave the routines unchanged, except where a row says otherwise). The
label's size and place on a trade button, and Armada I's info bar, are not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| officer readout tooltip | Sta2Classic, Fo3, FleetOps4, Fo4 | a key guessed from the player's race name, else the default officer keys | the player's race ODF `officerTooltip` and `officerVerboseTooltip`, defaults when absent | the engine reads the keys from the race ODF; a name is no key |
| officer readout tooltip | Sta1Classic | a key guessed from the player's race name | the `officerTooltip` and `officerVerboseTooltip` of the player's race GUI cfg, defaults when absent; the race ODF's own keys are not read | Armada I reads them from the cfg |
| officer word of a build tooltip's cost line | Sta2Classic, Fo3, FleetOps4, Fo4 | a key guessed from the builder's race name | the player's race `officerRes`, default key | the engine uses the user team's race |
| officer word of a build cost line | Sta1Classic | a key guessed from the first letters of the item's race name | the item's race `officerRes`, default key (which race counts is not settled, the item's stays) | a mod's own key was missed |
| "requires n officers to operate" text | Sta2Classic, Fo3, FleetOps4, Fo4 | count, then the fixed "to operate" text | count, the selected object's race `officerRes` word, then the fixed "to operate" text | the engine inserts the word |
| "requires n ... to operate" text | Sta1Classic | the fixed "to operate" text | the race's `officerOperate`, default the fixed key | Armada I reads the key |
| hull, shields and special-energy percentage on the hover info bar (also mode 0 and the mode-2 fallback) | Sta2Classic, Fo3, FleetOps4, Fo4 | the bare number | the number and a percent sign (modes 1 and 2 text unchanged) | the engines append it; Armada I keeps the bare number (not read) |
| trade button label | Sta2Classic, Fo3, FleetOps4, Fo4 | none | commands with `displayTrade`: the exchange rate of dilithium or metal as a whole percentage (`isBuy`: the inverse), zero for other resources | the engine draws it |
