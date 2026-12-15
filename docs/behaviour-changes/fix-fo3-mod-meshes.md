# PR #2128: SOD texture alpha cuts a hull only under an alpha-tested texture material

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD mesh texture material `default`, lighting material not self-illuminating | all SOD profiles | the texture's alpha cut the part out below 0.5 (a rule taken from Refit's hull look, "open girders"); a model whose textures keep other data in the alpha (common in Fleet Operations 3.x mods, also in some stock Fleet Operations 3.x models) drew as scattered fragments in the world, while its HUD portrait was whole | the part draws whole; the texture's alpha is ignored there (it still marks lit texels on a self-illuminating material) | the engine's built-in `default` and `opaque` texture materials are created without alpha test, and its bump-map path turns the test off on every pass; only `alphathreshold` (and a pre-1.7 table entry that tests) cuts |
