# Textures at a distance: levels of a DDS, pictures too large for the card (PR #3026)

## Needs your check

- [?] Roots: watch a fight from far away. Explosions are smooth instead of grainy. Planets' atmospheres are slightly calmer and the faintest background stars slightly dimmer. Ships and stations look as before: their colour textures hold their levels already.

## Follow-ups

- [x] `texture.mip.dds-chain`: interface pictures are loaded elsewhere and get no made levels. Settle whether any is drawn small enough to need them before the grade rises. If a mod brings many one-level files and loading grows visibly, make the levels on worker threads. (done in fix/assets-roots-rest: Roots draws many such pictures smaller than they are)
- [ ] Second reader for `texture.size.limits`; its grade stays `partial` until then. (`texture.mip.dds-chain` has had its own.)
- [x] Waiting for the bench (#2946), left as they are: a TGA without level files and one whose level files stop early (`texture.mip.none-generated`, `texture.mip.files-a2`), the level files of bump maps (`texture.mip.files-a2`), and the edge of the sky (`texture.address.clamp-sky`). (the TGA and bump level files are settled; the edge of the sky stays open, texture.address.clamp-sky) (done in fix/asset-bench-rules)
- [ ] Interface pictures, fonts, hull markings and the pictures that say where a planet is colonised are loaded elsewhere and are not made smaller where the graphics card does not take them (`texture.size.limits`).
- [x] Emissive maps declared in `ART_CFG.h` get all smaller levels from their largest, not the levels their `.dds` holds: six maps are brought to one size first (`texture.mip.dds-chain`). (accepted, docs/DIFFERENCES.md)
- [ ] A layered KTX2 larger than the graphics card takes is left out with a warning, not made smaller: it stores its levels in another order (`texture.size.limits`).
