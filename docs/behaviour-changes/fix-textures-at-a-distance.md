# PR #3026: textures: the smaller levels of a DDS, pictures too large for the card

Evidence grades: that the Fleet Operations hooks and Roots keep a DDS file's levels and make the missing ones is read from
the hooks (static). What the originals do with a picture their graphics card does not take was not followed; the rule is
STA64's.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a block-compressed `.dds` with one level, or fewer than its size allows; the pictures of the loading screen too | FO3, FO4, Roots | drawn from the levels it has at every distance: fine detail flickers far away | the file's levels, and smaller ones made below them | the hooks' loader makes them |
| an uncompressed `.dds` with levels of its own, the specular maps of `ART_CFG.h` included; a normal map in any `.dds`, block-compressed too | FO3, FO4, Roots | all smaller levels made from the largest | the file's levels; only missing ones are made | the hooks' loader keeps them |
| a texture larger than the graphics card takes | all | the program stopped | its largest levels are dropped, or it is halved; where neither is possible it is left out with a warning | the picture is shown, less fine |
