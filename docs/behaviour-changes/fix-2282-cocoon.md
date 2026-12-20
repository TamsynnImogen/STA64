# PR #2330: Render: select inherited Evolver cocoons with mounted fallback

Evidence grade: read from A2FOHybridBuild and checked with inherited synthetic ODFs and offscreen Vulkan frames. Original-engine comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Evolver cocoon | A2, FO3, FleetOps4, Roots | always 8472_cocoon | select the producer's inherited model, falling back to mounted 8472_cocoon | the extension registers the shell on the builder |
| concealment | construction shells | a successful model load was enough | require attached triangles | a missing or empty shell must not hide the embryo |
