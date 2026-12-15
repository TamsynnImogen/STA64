# Bench scene content check and default resources (PR #2011)

## Needs your check

- [x] Install-gated, run 2026-12-14 by the reviewer (STA64 headless only, no original game): on the stock A2 install a complete craft builds; on the Evolution install a craft with missing weapon ODFs is refused, one line per missing reference naming the object; `AllowMissing=all` builds the same scene. Refusals also fire for another armed craft there whose ordnance ODF and glow textures are absent from the install.

## Follow-ups

- [ ] The `spawn` bench command does not run the content check (only `[Object.*]` sections do).
- [ ] The content check runs when STA64's side builds its scene, which in a pair comes after the original-game run (`tools/pair/refit_side.py`) has finished; a pair is not yet refused before the original starts. Add a scene-check preflight the driver calls first.
- [x] The refusal exits with the bench's usual build error code (2), not 65. (accepted: Exit code choice for refusal; cosmetic)
- [ ] The pair driver does not forward `Resources=` to the original side; it needs a credit command in the original-side scene harness. Until then pairs keep `Resources=none`.
- [x] `Resources=map` adds nothing: the bench's bare start gives no per-map starting stock, so `map` equals `none` there until a map's own start values are applied. (accepted: Resources=map equals none until start values applied; known limitation)
