# PR #1832: Check product race restrictions when building

Evidence grade: read from the executables and hooks, static (#1818). Original runtime not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `requiredAlliedRace` | Fo3, Native | Only filtered flagged slots. | Admission and palette check mutual allies including the owner. Eliminated allies count with alternate objectives. | The class requirement applies even without a flagged slot. |
| `buildableByOwnerRaceOnly` | Fo3, Native | Ignored. | The product race must match the current owner for orders, buttons and hotkeys. | A captured yard can belong to another race. |
