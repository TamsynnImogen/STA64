# PR #2078: Rumble explosions, cloak look and small render rules follow each game

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.
Presentation only: no sim, replay or digest change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `rumbleArea`, `rumbleDuration`, `rumbleStrength` on a `rumbleexplode` | FO3, FO4, Roots | not read; no camera shake | the overview camera shakes for `rumbleDuration` with the hook's random step, area falloff and quadratic fade, on the client's own random numbers | the hook's rumble explosion scrolls the camera each step |
| `rootNode` on a `rumbleexplode` impact explosion | FO3, FO4, Roots | always at the hit node (else the hit) | nonzero: at the target's root in its frame | the hook places it at the root transform |
| immediate cloak during an engage (Refit look) | all | the engage's completion bands played | no bands, the cloaked opacity at once | the immediate cloak sets the cloaked look in the same step |
| cloak ripple (Stock look) | A2, FO3, FO4, Roots | flat opacity ramp | a per-point ripple around the ramp while engaging and disengaging; a `cloakingdeviceimp` keeps it fully cloaked; Roots' own variant | the engines' vertex-alpha cloak callback, kept in state 2 by the hooks for their cloak |
| `cityTextureName` absent on a race | A2, FO3, FO4, Roots | no city layer | the engine's default stem | the race constructor's default |
| `cityTextureName` on a race | A1 | read (no stock race sets it) | ignored: no city layer | no reader in the Armada I engine |
