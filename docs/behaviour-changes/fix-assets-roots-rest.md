# PR #3054: The last small rules for models, textures and sprites

Presentation only; simulation behaviour and replay digests are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Interface picture from a `.dds` page | FO3, FO4, Roots | Drawn from its largest level, so a picture shown small was grainy. | Drawn from the smaller levels, the missing ones made. | The hooks leave the material's choice between levels as it is (read from the hooks, static). |
| Mouse cursor, size | FO3, FO4, Roots | One texel to an interface unit, smoothed, so it grew with the window. | One texel to a pixel of the window; the player's cursor size still scales it. | The hooks take out the engine's scaling of the cursor (read from the hooks, static; measured in Roots at two window sizes). |
| Mouse cursor, edge | A2 | Blended by its alpha. | Cut out at half alpha. | Read from the executable, static. |
| Mouse cursor, clock | All | Ran on in a pause. | Stands in a pause in the original games, as every sprite there does. | One clock for all sprites (read from the executables, static). |
| Pictures of a background model | A2, FO3, FO4, Roots | Repeated at their edges: a seam was possible. | Held at their edges. | Read from the executables, static. |
| Model of a craft with a wormhole generator | All original games | Stood still. | Loops while its wormholes are open, plays once and holds when they close. | Read from the executables, static. |
| Open-ended track in an effect's model | All original games | Played forward and back, then rested. | Loops. | Read from the executables, static. |
| Missing picture of a special weapon's bubble, a model for lost shields or a part of a shield hit's model | All original games | Not drawn. | Drawn plain in its colour, with a warning in the log. | The originals bind no picture (read from the executables, static). |
| Missing picture of the transporter glow | FO3, FO4 | Not drawn. | Drawn plain in its colour, as in Armada II and Roots. | Nothing in the hooks touches that drawing (static). |
| Assimilated look of what is being built and of a placement ghost | Roots | By the race of the class. | By the race of the builder, and of the player who places it. | Read from the executable, static. |
