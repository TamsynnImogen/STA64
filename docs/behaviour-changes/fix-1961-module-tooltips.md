# PR #1983: Resolve module button tooltips through the mounted string table

Evidence grade: read from the hooks (static, #1961) for string lookup. Synthetic tests cover both layouts.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `module#ButtonTooltip` | Fo3, FleetOps4, Fo4 | Buttons displayed the value verbatim. | Both layouts resolve it through the mounted string table. Missing entries retain the literal and locked buttons still show the requirement. | A mod can supply a translated caption by key. |
