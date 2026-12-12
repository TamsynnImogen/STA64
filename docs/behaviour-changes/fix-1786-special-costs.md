# PR #1854: Gate special use costs by class

Evidence grade: static hook class readers (#1786). No runtime measurement. The race scaling of costs on paying classes is a separate question in #1800.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Resource and crew use costs | Fo3, FleetOps4, Fo4 | Ram and cloak control charged authored amounts. | Both ignore them. The existing digest records zero and special energy is unchanged. | Neither class reads those amounts. |
