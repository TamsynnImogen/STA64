# PR #1831: Honour craft separation opt-outs

Evidence grade: read from the Armada II executable, static. Derived for the FO hooks (#1777). Runtime not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `avoidMe` | Sta2Classic, Fo3, FleetOps4, Fo4 | All living craft participated in separation. | Explicit zero removes a craft from both sides of craft separation. Solid obstacles still apply. | Both craft must participate for a pair to push. |
