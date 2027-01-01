# PR #3035: Interface pictures: Armada I's cut-out, one list for the panel, the bridge and the marks, race cursors by game

Evidence grade: read from the executables and the hook libraries, static; the cut also seen in a frame of Armada I, the table order measured (see `table.gui`).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@tmaterial=interface` on a button, a panel picture, an atlas crop, a filled picture or a recharging button | Sta1Classic | blended by the picture's alpha, smoothed where its user asked for it | cut: alpha of one half or more is drawn at full strength, less not at all; never smoothed; an `@skip` colour stays clear | the material has no blending, an alpha test from half up and the point filter |
| the same, Armada I content under another HUD | Sta1Classic | blended | cut, as under the Armada I HUD | the rule belongs to the game's content, not to the HUD |
| pictures of the objectives panel | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha whatever the material | as buttons and panel pictures: solid under `default` or no material (in the Armada II family under `opaque` too), cut under Armada I's `interface`, blended otherwise | every interface draw uses the sprite's own material |
| frame pieces and not-added layers of the bridge scene | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | blended by the picture's alpha; the window colour keyed out | the same material rule; the window colour still keyed out | as above |
| sprite lookup of the objectives panel and the bridge scene | all | the common interface table only | the local race's table first, then the common one; read again when the race changes | the originals look them up in the interface's one list, where the race's definition is found first |
| sprite lookup of the marks over units: selection mark, bars, rank icons, system icons, group backing | all | the common interface table only | the local race's table first, then the common one; read again when the race changes | the same list |
| `<cursor>_<race>` in the cursor table | Sta1Classic, Sta2Classic | tried before the plain cursor | never tried: the plain cursor | only the Fleet Operations hook library looks for the suffixed name |
| the same | Fo3, FleetOps4, Fo4, Native | tried before the plain cursor | unchanged | |
