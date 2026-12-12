# PR #1880: Limit legacy explosion sound lookups

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `explSound` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | Death effects, explosions and rings looked up the full filename | Lookup uses the first 15 characters including the extension. Native keeps the full name. | Armada I and II static, Fleet Operations derived (#1843) |
