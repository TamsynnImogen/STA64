# PR #TBD: Relief on hulls: DDS bump textures are normal maps, lit from the right side

Evidence grade: measured on the Roots engine with our own textures; for Fleet Operations 3.x and 4 read from the executables, static. Armada II itself reads no DDS; its height maps and missing ambient are read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD bump texture, DDS (bump slot or `A2FO_BUMP_SUFFIX`) | all that show relief, Stock and Refit | read as a height map: weak relief in the wrong places | read as a Direct3D normal map: red towards +u, green towards +v; a grey one is black in Stock | the file type decides, not the content |
| SOD bump texture, TGA | same | height map | unchanged: height map | same rule |
| Side the relief is lit from | every bump-mapped hull, M3D and the Refit look included | slopes facing the light were dark, slopes facing away bright | slopes facing the light are bright, on mirrored UVs too | the tangent frame was turned by half a circle |
| Strength of the relief | same | weaker along the axis in which the texture is stretched more | the same slope along u and v | the engine's axes are of length 1 |
| Ambient light on hulls with relief | Stock, Armada II family | scene ambient times material ambient added | none | the bump path has no ambient |
| Generated smaller levels of normal maps | all | averaged, so the relief darkened with distance | averaged and brought back to the vectors' length | keeps the brightness of the surface |
| Highlight of a specular map on hulls with relief | all | on the slopes facing away from the highlight direction | on the slopes facing it | follows the corrected normal; the highlight rule is unchanged |
