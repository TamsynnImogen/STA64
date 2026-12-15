# Team colours by each game's fixed name list (#1804, part of #1752)

## Needs your check

- [?] Bench (#1772): how many colours the Fleet Operations set-up screen offers (STA64 assumes every numbered entry of the hook's table).
- [?] Bench (#1772): a team colour name the file leaves out shows black in the running game (the null colour, inferred from a zero-initialised static).

## Follow-ups

- [ ] Race base colour: the originals also look up each race's colour by race name in the same table (its consumer is not traced); STA64 reads the names but uses no race colour.
- [ ] The built-in fallback palette (`STOCK_TEAMCOLOR` in `crates/sta64/src/viewer/mod.rs`, used when no team colour file is mounted) is a copy of a stock file: replace it with authored colours under the clean-room cleanup (#1773). #1752 asked to complete it with the missing table entries; not done, so no further game-file values enter the code.
- [ ] Team colours (bench): on Fleet Operations, Roots and Armada I, repeat a colour name in the team colour file with another value and see which one the game shows. (settled: Stock Armada II reads the team colour file through its ordinary parameter-file reader, which keeps a file's first assignment of a key (measured for ODFs), as STA64 does; read from the executable, static)
- [x] The rest of the Group 12 package: nanite panel drift (#1753), button borders and button ODF tints (#1754). (accepted: Pointer to other Group 12 packages; no action)
