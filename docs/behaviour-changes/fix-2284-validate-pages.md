# PR #2348: Production: validate submenu parents and the expanded build limit

Evidence grade: documented Live build submenus on p. 549, A2FOExtensions 7eaa2c7 and synthetic STA64 replay. In-game legacy comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| buildItemXRefitY | A2, FO3, FO4, Roots | flattened all named pages without checking the resolved parent or total | require a parent, ignore later duplicate pages and reject expansions over 57 resolved slots | prevent unintended products from reaching the build menu or synchronized orders |
