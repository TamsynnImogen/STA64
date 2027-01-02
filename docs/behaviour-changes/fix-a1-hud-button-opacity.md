# PR #2939: Restore Armada I button artwork with the default material

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Texture alpha for button sprites with the `default` material | Armada I stock HUD | Texture alpha controls opacity | The RGB artwork is opaque and any authored `@skip` colour is transparent | The original draws this material with alpha blending and alpha testing disabled |
