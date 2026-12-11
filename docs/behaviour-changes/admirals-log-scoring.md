# PR #1746: Admiral's Log scoring and opening follow the Armada II engine

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations
engines and hooks leave the routines unchanged). Native and Armada I have no log.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| fallback weights | Sta2Classic | the entry's value was replaced by a fixed value kept in the code when the header lacked it | an absent or non-numeric entry keeps the engine's own built-in value | the engine keeps the built-in when the lookup fails |
| where weights are read | Sta2Classic, Fo3, FleetOps4, Fo4 | the scoring header was read directly | `RTS_CFG.h` with its includes, case-sensitive | the engine parses the rules header, which includes the scoring header |
| economy weights | Sta2Classic, Fo3, FleetOps4, Fo4 | not scored (only 8 military and colony weights) | dilithium, latinum, metal, biomatter and trade weights; the crew weights stay unread | the engine reads these and never the crew ones |
| score formula | Sta2Classic, Fo3, FleetOps4, Fo4 | military points as a float sum, shown with no decimals | counts cut toward zero, columns cut toward zero, whole-number running totals; score = winners' bonus + military + economy + science (pods times a fixed factor) | the engine's integer pipeline |
| biomatter race economy | Sta2Classic, Fo3, FleetOps4, Fo4 | not scored | uses only the biomatter weights; other cells show "-"; its economy total is never reset, so it grows with every log built for the same seat slot while the program runs (bug-compatible) | the engine's economy screen starts that race's total from the slot's previous value |
| military screen | Sta2Classic, Fo3, FleetOps4, Fo4 | killed, built and lost texts, a peak of combined forces, "gained and lost" colonies | ships and stations each with killed, lost, built, highest live count and the kill ratio with two decimals (0.00 when nothing was lost); planets; total | the engine's military screen |
| log opens | Fo3, FleetOps4, Fo4 | no log | log kept like Sta2Classic | same engine code |
| log opens after | Sta2Classic | only an Instant Action game with a result | every game end: Instant Action, campaign missions (won, lost, quit), multiplayer, and quit to the main menu (interim, not traced); not after the map editor, a tutorial, an in-game load or restart, or exit to the desktop | the engine's post-game gate |
