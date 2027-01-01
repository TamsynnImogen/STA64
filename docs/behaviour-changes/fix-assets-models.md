# PR #2984: Assimilated look, resting model tracks and the originals' model reading rules

Evidence grade: read from the executable, static (Armada I and Armada II; the Fleet Operations games and Roots run Armada II's routines here, Roots with a version of its own for the second picture, read as well). Measured in Armada II and Roots: the look follows the unit's own race and never the team alone. Measured in Armada I, Armada II and Roots: repeating tracks without the `animation` key stand still, with the key at 2 they move.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Parts under a model's `borg` node | all | Never drawn in a match | Drawn on a ship or station whose own race is the Borg race (its class's race, the race of the craft that captured it, a script's); the model is drawn anew when that changes | The originals ask the unit's race at every draw |
| Second picture of a mesh (the file's own name, else the first name with `_b`) | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Never used in a match; the file's own name was not read | Used on an assimilated unit; the file's own name comes first and `_b` is tried only without one | The same test as the `borg` node; Armada I has no second picture |
| `animation` | all but Native | A unit's repeating tracks looped unless it was a drop-off station or the key was 1 | They rest on the first key when the key is 0, 3 or absent, except on the rocks of an asteroid field; a starbase or trading station loops them while a freighter is docked; a repair yard with the key off rests them while no craft plays them | Every object is made with its animation off unless the key says otherwise |
| `animation` with a value other than 0 to 3 | all | Off | Loops | The engine leaves the model as it was made, which is looping |
| `Rotation` on a background planet (`planet_obj`) | Sta1Classic | Not read; the planet turned at the speed of its model's track | The whole planet turns about its own up axis at `Rotation` radians a second, 0.01 without the key, counter-clockwise seen from above; the track rests | The planet class turns the object in code (read from the executable, static; measured) |
| `Rotation` on a `background_obj` | Sta1Classic | Turned at `-Rotation` (0.01 without the key), and its model's track looped | Stands still | The class has no turn of its own (read from the executable, static; measured on a moon of that class) |
| Several nodes with one name: which is a child's parent | all | The first of the name in the file | The last one read before the child (a later one only when there is none before) | The reader finds the newest node of the name |
| Several nodes with one name: which takes an animation track or a texture animation | all | Every node of the name | The last in the file | As above |
| A node whose axes are not of length one | all | Drawn with the size | Drawn with all three axes set to length one when one is more than a hundredth off; the attachment points the rules read keep the file's numbers | The reader does so, in Armada I as well |
| Animation tracks on nodes under `hardpoints` | all | Played | Dropped | The reader deletes them |
| Bytes after the last record of a model file | all | The file was refused | Ignored | The reader never looks at them |
| Texture-animation reference with another type number than the usual one | all | Skipped | Used | The type is read and never tested |
| Texture coordinates outside 0 to 1 | Sta1Classic | The texture repeated | Cut to 0 and 1 on units and map models | Armada I's reader cuts them |
