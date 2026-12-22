# PR #2467: Render: model beams and in-flight ordnance models follow each game

Part of #2333. Presentation only; simulation behaviour and replay digests are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `tractor_bm` target end (`shotGeometry`, `lengthScale`, `radiusScale`) | A2, FO3, FO4, Roots (Stock look) | Ended at the target's centre. | Ends on the target hardpoint its weapon picked (falling back to the target's centre when the model has none); the other model beams stay on the target's centre. | Matches the original engine's tractor beam attachment (read from the executable, static; #2333). |
| `micro` shot in flight (`shotGeometry`, `shotSpeed`, `lifeSpan`) | A2, FO3, FO4, Roots (Stock look) | Drawn as a generic bolt. | Drawn as its `shotGeometry` model at unit scale, leaving the firing hardpoint along a straight line at `shotSpeed`, shown until `lifeSpan` or `Hit`. | Matches the original engine's micro drain ordnance drawing (read from the executable, static; #2333). |
| `transwarpdrive` ordnance (`shotGeometry`, `initialDistance`, `lifeSpan`) | A2, FO3, FO4, Roots (Stock look) | Drawn as a generic bolt/beam. | Drawn as its `shotGeometry` model at unit scale, `initialDistance` ahead of the shooter, facing the destination (under the Fleet Operations hooks: the target object's place when there is one, else the target point), for `lifeSpan`. The simulation launches the drive at a target point only so far, so the object-target case is not reached yet. | Matches the original engine and Fleet Operations hooks (read from the executables and hooks, static; #2333). |
