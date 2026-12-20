# PR #2249: Explosions and shockwaves per game

Evidence grade: read from the executable, static (Fleet Operations rules: read from the hooks, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `createObject` (rumble explosion) | Fo3, FleetOps4, Fo4 | The object was not built | A unit dying with a rumble `fireball`, or going with a rumble `selfDestruct` (self-destruct, latinum load, mine array), builds the explosion's `createObject` at its place and facing, owned by no player | The hooks build it on the explosion's first frame |
| Self-destruct and latinum ring kills | Sta2Classic, Fo3, FleetOps4, Fo4 | Credited to the exploding craft | Credited to it only when its `selfDestruct` explosion sets `blameTheExploder`; otherwise no killer | The ring carries the craft as its damage source only with that key |
| Mine array ring kills | Sta2Classic, Fo3, FleetOps4, Fo4 | Credited to the mine array | No killer | The engine gives a mine array's ring no damage source |
| `selfDestruct` naming a shockwave ODF | Sta2Classic, Fo3, FleetOps4, Fo4 | No blast | The shockwave is the blast, at the self-destruct's radius | The engine builds the named ODF as its own class |
| Repulsion wave wedge (`rays`, `waveArc`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Half of `waveArc` either side | The angle of the arc's last ray from the ray table, a last ray past the side mirroring back; half of `waveArc` with a warning where the original never finishes building the table | The engine's hit test uses the table's last ray as its edges |
| Repulsion wave arc mesh | Sta2Classic, Fo3, FleetOps4, Fo4 | Rays spread evenly over `waveArc` | Rays at the ray table's whole-degree angles | The arc's mesh is built from the same table |

Armada I (Sta1Classic) and Native are unchanged.
