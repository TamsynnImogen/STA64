# PR #2530: Roots idle fighter fire follows its carrier's alert

Evidence grade: read from the hooks and the executable, static (that the circled craft is the carrier is inferred from the hook's idle routine).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| idle fire of a fighter-class craft naming the fighter controller, with a carrier | Fo4 (Roots) | fired on its own under its own alert alone | fires on its own only while its carrier is neither at green alert nor scouting, and under its own alert | the hook's idle routine picks no target; Roots' engine adds the shot under the carrier gate |
