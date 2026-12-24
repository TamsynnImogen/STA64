# PR #2629: Relief on hulls: DDS bump textures are normal maps, lit from the right side

Evidence grade: measured with our own textures on the Roots engine (DDS and TGA) and on Armada II (TGA heights along u and v, no ambient; it reads no DDS); for Fleet Operations 3.x and 4 read from the executables, static. The Native profile has no original to compare with: it follows the same rule, without evidence. M3D: not measured, see its row.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD bump texture, DDS (bump slot or `A2FO_BUMP_SUFFIX`) | all that show relief, Stock and Refit | read as a height map: weak relief in the wrong places | read as a Direct3D normal map: red towards +u, green towards +v; a grey one is black in Stock | the file type decides, not the content |
| SOD bump texture, TGA | same | height map | unchanged: height map | same rule |
| Side the relief is lit from | every bump-mapped SOD hull, the Refit look included | slopes facing the light were dark, slopes facing away bright | slopes facing the light are bright, on mirrored UVs too | the tangent frame was turned by half a circle |
| Side the relief is lit from, M3D | Refit look | as above, on both axes | red towards +u, green towards +v | red towards +u holds in every normal map convention; green towards +v is inferred from the format's Direct3D origin and was already how STA64 reads M3D maps, no file or game at hand confirms it |
| Strength of the relief | same | weaker along the axis in which the texture is stretched more | the same slope along u and v | the engine's axes are of length 1 |
| Greyscale (luminance) DDS, any use | all | decoded black, so an additive sprite with such a texture was invisible | decoded as its grey; such sprites appear, for example a bright spot where a shot meets a shield and larger flares among the stars | decoder fault, found by this PR's test |
| Ambient light on hulls with relief | Stock, Armada II family | scene ambient times material ambient added | none | the bump path has no ambient |
| Generated smaller levels of normal maps | all | averaged, so the relief darkened with distance | averaged and brought back to the vectors' length | keeps the brightness of the surface |
| Highlight of a specular map on hulls with relief | all | on the slopes facing away from the highlight direction | on the slopes facing it | follows the corrected normal; the highlight rule is unchanged |
