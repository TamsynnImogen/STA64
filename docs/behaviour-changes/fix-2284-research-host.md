# PR #2364: Production: activate HybridBuild research hosts and explicit pod lists

Evidence grade: Guide pp. 548–552 and A2FOExtensions 7eaa2c7, modules/A2FOHybridBuild and docs/hybrid-production.md. Verified with synthetic mounted content and Linux simulation. Original hybrid gameplay confirmation pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| hybridbuild | A2 family with HybridBuild and FeaturePack | generic class or skipped unnamed object | research host with original raw identity | load the station's pod and socket rules |
| researchItem0 through 56 | active hybrid host | buildItem fallback even when a separate research list was declared | sparse explicit pods replace both fallback lists, conflicting targets dropped | preserve research admission and unambiguous synchronized orders |
