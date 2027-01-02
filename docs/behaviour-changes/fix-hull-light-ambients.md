# PR #2897: hulls add the ambient light of the map and of their material

Evidence grade: measured for Armada I, stock Armada II, Fleet Operations 4 and Roots; read from the executable, static,
for Fleet Operations 3. The shared normals are read from the executables, static, for every game. Rows without an
original to follow say so. All rows but the normals apply to the Stock look.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| lighting material `ambient`, solid groups | all but Armada I | multiplied by the ambient light of the map, so nearly black on a dark map | added to it: the side of a ship or station away from the light shows the material's ambient colour | the original adds the two |
| team group (`team*` material) with team colours on | all but Armada I | the team colour lay over light and ambient alike, with a grey ambient taken from the material | the far side shows the map's ambient light untinted, the team colour colours the light only; neither colour of the material is used | same |
| lighting model 0, solid groups | Armada I | lit like any hull, darker away from the light | flat in its `diffuse` colour from every side; a team group flat in the team colour | same |
| vertex normals of a model that brings none of its own | all, both looks | summed per face group: a seam in the light where two groups of a mesh meet | summed over all groups of the mesh: smooth where they share vertices | same |
| scene without a map (menu, viewer) | all but Armada I | plain white counted as ambient light: additive and blended parts at full strength, far sides of team faces coloured | no ambient light of its own, as Armada I had it: such parts are lit; far sides of team faces are black; other hulls unchanged | with the sum the white would draw every hull flat (STA64's own scenes, no original rule) |
| copy of a station out of sight | all but Armada I | `ghostAmbient` multiplied by the map's ambient light | added to it; its team groups show the ambient light where the team factor is 0 | the copy goes through the same light sum (not measured) |
| ambient light of the map on an M3D model | all but Armada I | multiplied by the material | added, as for a SOD | STA64's own choice; what the original does with these models is not read |
| wave light of an aura on a team face | all | tinted by the team colour | added in its own colour | it is added to the lit colour whatever the diffuse colour (not measured) |

Unchanged: bump-mapped hulls drawn with relief (lights only, no ambient) and `team_Bglow*` materials, which keep their own
`ambient` and `diffuse` under the team colour (an exception of STA64, kept until compared with the original, #2218).
