# PR #2987: textures: the file the original shows, level files, folder names

Evidence grades: the search order of Fleet Operations 3, Fleet Operations 4 and Roots is read from the hooks (static)
and measured in Fleet Operations 4 and Roots; level file names are read from the executables (static); the wrong-size
level is measured in Armada II.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a texture name that is a loose `.dds` in one layer and a `.tga` in a nearer one | FO3, FO4, Roots | the nearer layer's TGA | the DDS, from the nearest layer that has one as a file | the hooks ask every layer for the DDS before any for the TGA |
| a texture name in `Textures` of one layer and in `Textures/RGB` (or `Index8`, `Compressed`) of a nearer one | FO3, FO4, Roots | the nearer layer's file | the file in `Textures`; the other folders only when `Textures` has the name in no layer | the hooks read `Textures` only |
| a texture name with a folder (`sub\name`) | all | the folder was dropped: `name` in the texture folders | `sub/name` below each texture folder first, then `name` | the engines use the name as written |
| level file `<name><n>.tga` (no underscore) | all | taken as level `n` of `<name>` when it had half the size | never a level | no game reads that spelling; it is another picture |
| level file `<name>.<n>.tga` | A1 | not read | level `n`, at half the size of the level before | Armada I's spelling |
| level file `<name>_<n>.tga` | A1 | level `n` | not read | Armada I reads the dotted spelling only |
| level file `<name>_<n>.tga` of the wrong size | A2, FO3, FO4, Roots | the authored levels ended there, the rest was generated | used, stretched to the size of its place | Armada II draws it; the hooks leave that reader as it is |
