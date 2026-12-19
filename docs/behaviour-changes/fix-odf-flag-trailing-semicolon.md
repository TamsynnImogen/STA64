# PR #2206: a flag accepts the trailing semicolon numbers already accept

Evidence grade: read from the executable, static (the engines read a flag as the value's leading number); the affected keys read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| any flag read through `Odf::bool` written `1;` or `0;` | all | not a flag: the caller's default, and a warning where the caller gives one | 1 or 0, as without the `;` | the number readers already accepted the `;`; the classic engines read the leading number |
| `isTranswarpGate` written `1;` on a sensor array | Sta2Classic and every profile mounting such data | not a transwarp gate | a transwarp gate | the row above |
| `canTrade` written `1;` | FleetOps4, Fo4 | warned, trading kept on by default | trading on, no warning | the row above; the value is unchanged |
