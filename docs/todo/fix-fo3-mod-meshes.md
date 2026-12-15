# SOD texture alpha cuts a hull only under an alpha-tested texture material (PR #2128)

## Needs your check

- [?] Fleet Operations 3.x based mods: start a skirmish with a mod whose starbase showed scattered fragments; the starbase and the other ships now draw whole, as their HUD portraits do. Also look at a few stock Armada II stations and yards with girder textures: they now draw solid where the texture's alpha is clear, as the original's `default` material draws them.

## Follow-ups

- [ ] `render::hulls::cutout_gpu` (`STA64_GPU_TESTS=1`): now builds its cut-out part from a mask material; not confirmed on a machine where the GPU tests capture a frame (on the machine this was written on, every GPU test stops before its first assertion).
