# SOD texture alpha cuts a hull only under an alpha-tested texture material (PR #0000)

## Needs your check

- [?] Fleet Operations 3.x based mods: start a skirmish with a mod whose starbase showed scattered fragments; the starbase and the other ships now draw whole, as their HUD portraits do. Also look at a few stock Armada II stations and yards with girder textures: they now draw solid where the texture's alpha is clear, as the original's `default` material draws them.
