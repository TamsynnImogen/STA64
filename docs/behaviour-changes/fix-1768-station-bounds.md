# PR #1834: Use fixed station bounds in stock Armada II

Evidence grade: read from the executable, static (#1768). Original runtime not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Station clearance | Sta2Classic without rotation | A radius determined the horizontal footprint. | A scaled model box with common and per-side clearance determines placement and solid obstacles when available. | The stock rule uses fixed axes and includes authored margins. |
