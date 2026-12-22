# PR #2486: Computer players plan and recycle with their handicapped costs

Evidence grade for every row: read from the executable, static (stock Armada II family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Computer seat's affordability check and held-back money | A2 family | read the unscaled build costs | reads the seat's handicapped, truncated costs | the original's AI reads its needs through the team's cost getters |
| Recycle refund of a computer seat | stock A2 | recycle fractions of the unscaled cost | fractions of the seat's handicapped, truncated cost | the engine pays the fractions of the cost getters |
