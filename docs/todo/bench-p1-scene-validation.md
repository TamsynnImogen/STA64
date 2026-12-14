# Bench scene content check and default resources (PR #2011)

## Needs your check

- [?] Install-gated: build a scene on the Evolution install whose attacker names missing weapon ODFs and one whose model names a missing texture, with `--install-content`; both should be refused with the object and kind (no original game is needed; not run here, the install is not read by this PR's tests).

## Follow-ups

- [ ] The `spawn` bench command does not run the content check (only `[Object.*]` sections do).
- [ ] The content check runs when STA64's side builds its scene, which in a pair comes after the original-game run (`tools/pair/refit_side.py`) has finished; a pair is not yet refused before the original starts. Add a scene-check preflight the driver calls first.
- [ ] The refusal exits with the bench's usual build error code (2), not 65.
- [ ] The pair driver does not forward `Resources=` to the original side; it needs a credit command in the original-side scene harness. Until then pairs keep `Resources=none`.
- [ ] `Resources=map` adds nothing: the bench's bare start gives no per-map starting stock, so `map` equals `none` there until a map's own start values are applied.
