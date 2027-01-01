# PR #3003: A black hole's model is drawn at its scaleSize

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `scaleSize` of a black hole (`blackhole_obj`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Ignored: the model was drawn at `ScaleSOD` alone | Drawn at `ScaleSOD` times `scaleSize` (default 1); pull and horizon unchanged | The class scales its model once as the object enters the world (read from the executables, static) |
