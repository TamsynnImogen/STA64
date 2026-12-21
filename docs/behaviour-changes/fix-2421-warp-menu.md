# PR #2443: Restore the Fleet Operations Warp choice and honour it in matches

The original Instant Action menu was exercised on Armada II, Fleet Operations 3.2.7, 4.0.0.0 and Roots. Changing only the visibility value in private hook fixtures distinguished the menu switch from the in-match choice.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `GAME_OPTIONS_WARP` | FO3, FO4, Roots | No Warp choice | Absent or 1 offers the control where content permits warp. Both 0 and 2 hide it | Measured in Advanced on each host, including the mixed content and host case. Guide p. 114 |
| `allow_warp` | FO3, FO4, Roots | The simulation ignored the match setting | Off prevents warp even when a mission permits it. On respects the content and mission vetoes | The original menu changes the saved match option and summary. The native movement gate already applies this choice in stock Armada II |
| Saved setup and lobby | FO3, FO4, Roots | The preset field was ignored and the host had no choice | A visible control can restore Off. Hidden controls keep the default. The host can agree a setting with all peers | STA64 applies the same visibility in both layouts and the lobby. Legacy multiplayer comparison remains open |
