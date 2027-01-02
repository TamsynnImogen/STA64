# PR #3068: glows add up as stored colour numbers

Evidence grade: measured (Armada II and Roots; on model parts also Armada I and Fleet Operations 4). Fleet Operations 3: not measured, same engine family.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Additive and blended pictures that overlap (shots, explosions, sprites on models, particles, see-through model parts, planet clouds, the map grid, fog and shroud) | all, Stock look | added and blended as light: overlaps dimmer, soft edges brighter | added and blended as the frame's stored numbers, each channel clipped at full | the original engines blend the numbers as they are in the frame |
| Blended and additive sprites of a ship that cloaks or is built | all, every look | their animation stands still during the fade | it goes on; in the Stock look they also keep the blending they had | otherwise a glow would change its look when the fade begins (not measured) |
| Order of see-through drawings that still blend as light (placement ghosts, decals) against glows | all, Stock look | by depth | before the glows | the two kinds are drawn in two passes |
