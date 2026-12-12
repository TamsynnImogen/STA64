# PR #NNNN: team colours by each game's fixed name list

Evidence grade for every row: read from the executable (Armada I, Armada II) and from the Fleet Operations hooks, static. That an absent entry is black is inferred (a zero-initialised static; the run-time value is a bench question).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| order of the team colour ODF's lines | Sta1Classic, Sta2Classic | seat and team colours by line position in the file | by name: entry n is the value of the game's n-th table name, wherever it stands in the file | the engines read the file through a fixed name table |
| a table name the file leaves out | Sta1Classic, Sta2Classic | the following lines moved up one seat | that entry is black; the other seats keep their names' colours | absent names take the engine's null colour |
| a numbered seat colour the file leaves out | Fo3, FleetOps4, Fo4 | the seat took the neutral colour and the set-up screen offered one swatch fewer | the seat and its swatch are black; the screen always offers the table's numbered swatches | absent names take the null colour; the hook's table has fixed length |
| an Armada I map's team table naming an entry the file lacks | Sta1Classic | the object kept its previous colour | black | the entry exists in the engine's table with the null colour |
| keys outside the game's name table (numbered seat keys in Armada I or II, Armada II names in Fleet Operations, the hooks' last name, and names no game lists) | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | numbered keys switched seats to numbered lookup in any profile; other keys took a seat by line position | no effect | the engine never looks them up |
