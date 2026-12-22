# PR #2497: ignoreTechtree follows the computer player's current AI plan

Evidence grade: read from the executable, static (the 4.0 and Roots hooks and the stock planner).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| replacement admission, computer owner | FleetOps4 | The seat race's Instant Action plan decided whether the tech test was skipped, for the whole match | The plan the seat holds now decides: its base plan, then every plan loaded into it (mission loads, skirmish stance and endgame plans); a seat a mission made no computer player takes the test | The hook reads the team's current plan |
| replacement admission, computer owner | Fo4 (Roots) | A computer owner whose race plan skipped the test skipped it | Only `ignoreTechtree` and `warpIn` skip it | Roots' hook jumps past the plan test |
| `warpIn` arrival test, computer owner | FleetOps4, Fo4 | The plan was asked on arrival | 4.0: the plan the owner held when the weapon fired decides; Roots: the plan is not asked | The hooks decide the bypass at the launch and keep it with the flight |
