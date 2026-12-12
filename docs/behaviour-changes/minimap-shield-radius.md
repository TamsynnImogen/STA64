# PR #1812: Minimap footprints use the engine's shield-ellipsoid radius

Evidence grade: read from the executable, static (Armada II; the routines are unchanged in the Fleet
Operations 3.x and 4 engines and in Roots, and no hook touches them); a bench check of stock Armada II at
two window sizes gives the footprint width of every stock nebula measured, which the rule matches. Armada I
keeps `mapSize` texels and is not affected. Map view only: the sim, saves, replays and the content digest are
unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nebula and planet footprint radius (`mapSprite` definitions) | all but Sta1Classic | the model's bounding sphere: the largest 3D distance of a point from its box centre | the largest radius of the model's shield ellipsoid: the square root of three times each half extent of the points' box; with mesh vertices and a box with depth on every axis, scaled together to just hold them and grown by `shieldPad` (default 0.5); the largest radius | the shield set-up overwrites the model's sphere with that radius just before the class copies it; stock nebulae now draw at the original's width (they drew narrower) |
| planet footprint with a map sprite (mods; stock planets have none) | all but Sta1Classic | the bounding sphere | about the old radius plus `shieldPad` (half a unit by default): at most a texel wider at a boundary | same rule; a single centred mesh is already fitted |
