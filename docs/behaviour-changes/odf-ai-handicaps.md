# PR #PR_NUM: Computer players: build-time and cost handicaps by difficulty

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static
(stock Armada II; the Roots engine runs the same routines byte for byte, Fleet Operations 3.x and
4 run the stock executable). Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| computer seat's build time | A2, FO3, FO4, Roots | the item's own build time | the item's `buildTime` times the seat level's `RTS_CFG.h` speed handicap (easy, medium, hard; engine value when absent), then the build-time modifier; in scripted missions too | the engine's build-time getter scales computer teams by level and has no mission test |
| computer seat's recycle time | A2 | a share of the item's build time | a share of the handicapped build time | stock recycling reads the team's build time |
| computer seat's build cost | A2, FO3, FO4, Roots | the full cost | each resource cost times the seat level's cost handicap, truncated to a whole number, outside scripted missions; crew and officers unchanged | the engine's and hooks' cost getters |
| computer seat's `destroyed*Cost` | FO3, FO4, Roots | the full resource parts | the resource parts times the cost handicap, not truncated, outside scripted missions; crew unchanged | the hooks' destroy routine |
| negative build cost of a computer seat | FO4, Roots | the full refund | scaled like a positive cost (interim) | the hooks read the cost as unsigned and produce a meaningless amount; STA64 does not copy that |
| `EASY_`/`MEDIUM_AI_COST_HANDICAP`, `EASY_`/`MEDIUM_AI_SPEED_HANDICAP` | A2, FO3, FO4, Roots | not read | read; in the content digest when set | the engines read them from `RTS_CFG.h` |
