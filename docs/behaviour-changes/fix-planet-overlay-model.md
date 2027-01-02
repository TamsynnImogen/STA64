# PR #3050: Planets show their overlaySod model

Evidence grade: the key's rule is the existing one (static reading of the executables); that a planet shows it is seen on one frame of the original. Not measured: size against the original by pixels, and the glow of a planet out of sight.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `overlaySod` on a planet (class label `planet`) | Fo3, FleetOps4, Fo4 | not drawn | drawn around the planet; shown, hidden and dimmed with it | both passes that draw objects skipped the planet |
