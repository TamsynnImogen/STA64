# PR #0000: The last rules for models, textures and sprites in all five games

Presentation only; simulation behaviour and replay digests are unchanged. The view gains a derived list of the craft at each berth.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A starbase that takes a craft in for repairs | A2, FO3, FO4, Roots | Moved as for a freighter. | Moves by `repairAnimation`, as a repair yard. | Two movements in the original (read from the executables, static). |
| A craft destroyed on the dock | A2, FO3, FO4, Roots | The station's model ended its movement. | It loops on until the next event. | Nothing tells the station (read from the executables, static). |
| An officer upgrade at a starbase with `buildAnimation` | A1 | The model stood still. | It shuts at the start and stays shut at the end; a cancelled one opens it. | Read from the executable, static. |
| A half-built site after a load | All original games | No workers, but sparks at the site. | No workers, in every case; the construction ship stands shut. | The originals save nothing of it (read from the executables, static). |
| A sprite without `@tmaterial` | All | Added its light. | Drawn as under `default`: solid (STA64's own profile: cut out). | Read from the executables, static. |
| `default` on particles and shots, and on every sprite in Armada I | All original games | Cut out at half alpha. | Solid. | Measured on sprite nodes in Armada II and Roots, read from the executables for the rest (static). |
| `default` on a DDS under `@skip` | FO4, Roots | Keyed texels and those under half alpha left out. | Nothing left out; keyed texels are black. | Read from the hooks, static. |
| `translucent` on a sprite | All | A fixed half. | Half the picture's alpha. | Read from the executables, static. |
| A ship or station close to the camera | A2, FO3, FO4, Roots | Stayed opaque. | Turns see-through where `cfgFADE_OUT_ENABLED` is on (stock Armada II). | Measured in Armada II; the rule read from the executable, static. |
| Glowing team materials (`team_Bglow*`) | All | Kept their own colours under the team colour. | Take the team colour like any team material. | Measured in Armada II. |
| Second picture of an assimilated craft on a mesh with a bump map | FO3 | Drawn as painted. | A TGA is drawn as the relief map made from it. | Read from the executable, static. |
| `interface` on a part of a model | A1 | Blended. | Cut out at half alpha. | Read from the executable, static. |
| Race ODF without `interfaceSprites` or `interfaceConfiguration` | A1 | No table of its own, no layout. | The engine's default table and layout. | Read from the executable, static. |
| Mouse cursor | A1 | One texel to an interface unit, smoothed and blended. | Grows with the window over 640x480, hard pixels, `@skip` colour left out. | Read from the executable, static. |
| Tooltips, chat lines, captions | A1 | STA64's own text size. | The game's text font at its own size. | The original has one text font (read from the executable, static). |
| Place of a tooltip | A1 | Right of and below the pointer, by STA64's rule. | Under the cursor, from the pointer's column; above it near the bottom. | Read from the executable, static. |
| Advance from letter to letter | A1 | Rounded up to a whole pixel. | Not rounded. | Read from the executable, static. |
| Ring or star whose picture is missing | A1 | Not drawn. | Drawn plain in its colour. | The original binds no picture (read from the executable, static). |
