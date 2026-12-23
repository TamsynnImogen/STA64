# PR #2548: aiName: Roots takes a colony ship out of its computer fleet on a colonize order

| key / rule | profiles | before (STA64) | after | why |
| --- | --- | --- | --- | --- |
| `aiName` colony ship controller, colonize order | Roots (Fo4) | A computer player's colony ship ordered to colonize stayed in its skirmish AI fleet, whose next send could call it away | It leaves the fleet when it takes the order; other profiles keep it | Roots' colony ship controller clears the ship's fleet on a colonize order (read from the executable, static) |
