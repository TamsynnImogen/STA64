# PR #1858: Respect an empty Armada I hold

Evidence grade: static (#1716, #1731) and synthetic simulation fixture. No runtime comparison.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `maxScrap = 0` | Sta1Classic | The generic fallback supplied cargo space. | The existing slot limits describe an empty hold, so mining orders are rejected. | Only an omitted key should receive the game default. |
