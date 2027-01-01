# Textures at a distance: levels of a DDS, pictures too large for the card (PR #3026)

## Needs your check

- [?] Roots: fly the camera away from planets with an atmosphere. Its fine detail fades evenly and no longer flickers; close up nothing has changed. Ships and stations look as before: their colour textures hold their levels already.

## Follow-ups

- [ ] Pictures of a hull near and far before and after, and the loading time and texture memory of a Roots match before and after. If loading grows visibly, make the levels on worker threads.
- [ ] Second reader for `texture.mip.dds-chain` and `texture.size.limits`; the grades stay `partial` until then.
- [ ] Waiting for the bench (#2946), left as they are: a TGA without level files and one whose level files stop early (`texture.mip.none-generated`, `texture.mip.files-a2`), the level files of bump maps (`texture.mip.files-a2`), and the edge of the sky (`texture.address.clamp-sky`).
- [ ] Interface pictures, fonts, hull markings and the pictures that say where a planet is colonised are loaded elsewhere and are not made smaller where the graphics card does not take them (`texture.size.limits`).
- [ ] Emissive maps declared in `ART_CFG.h` get all smaller levels from their largest, not the levels their `.dds` holds: six maps are brought to one size first (`texture.mip.dds-chain`).
- [ ] A layered KTX2 larger than the graphics card takes is left out with a warning, not made smaller: it stores its levels in another order (`texture.size.limits`).
- [ ] Cut-out parts far away: levels average the colour of clear texels in, which can draw a dark rim. Look for it in the pictures before deciding.
