# PR #1830: Use standard flag starts and the authored fighter fog key

Evidence grade: read from the executables and hooks, static (#1793). Original runtime not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `ctfUnits#` | Sta2Classic | A resolved flag list could override the normal start. | Spawn and replay checks use the normal starting list. | The original ignores the flag list. |
| `clearFog` | FO hooks | A misspelling could disable fighter vision. | Only `clearsFog` controls it. Native keeps the alias. | The hooks read the plural spelling. |
