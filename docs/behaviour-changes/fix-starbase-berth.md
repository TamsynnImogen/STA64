# PR #2083: Use the starbase build point as the default freight berth

Evidence grade: static Armada II class reader and inherited Fleet Operations rule. Synthetic model regression, no original-engine timing measurement.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Starbase dockingHardpoint | Armada II, FO3, FO4, Roots | Could use the mining station fallback | An explicit dock wins, otherwise use buildHardpoint. An unresolved node on a loaded model uses its origin | The class selects its own default |
| Unreadable models, mining stations and other profiles | All | Existing approaches | Unchanged | Keep the rule specific to the verified class |
