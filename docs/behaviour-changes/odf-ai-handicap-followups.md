# PR #2486: Computer players plan and recycle with their handicapped costs

Evidence grade for every row: read from the executable, static (stock Armada II family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Computer seat's affordability check and held-back money | A2 family | read the unscaled build costs | reads the seat's handicapped, truncated costs | the original's AI reads its needs through the team's cost getters |
| Recycle refund | stock A2 | recycle fractions of the unscaled cost | fractions of the team's build-cost getter: a computer seat's handicapped, truncated cost; for every seat, a resource its race does not use and a latinum-free race's latinum count as 0 | the engine pays the fractions of the cost getters |
