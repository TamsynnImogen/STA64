# PR #1883: Use the craft delay after shield-disabling nebulae

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `disableShields`, `shieldDelay` | Sta2Classic, Fo3, FleetOps4, Fo4 | Fixed four seconds, even if the generator was damaged | Wait one second, require a working generator at full health, then wait the configured delay. Missing delay retains four seconds total for a healthy generator. | Static Armada II rule and family audit (#1775). The return value was measured separately. |
