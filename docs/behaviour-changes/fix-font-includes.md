# PR #2974: Font files that include another size are read

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `@include` in a font file (`Sprites/font*.spr`) | all; seen in Fo3, FleetOps4, Fo4 | The file counted as no font. The font rule of these games then found none of its sizes, and the text kept STA64's older rule: at small windows other letters, up to 2 pixels off their place. | The file has the glyphs of the one it includes, under its own name. | Those installs give most sizes this way (read from data); the originals read an included table with settings of its own (read from the executable, static). What they do with a missing file or a loop is not read: STA64 passes over the first and stops the second. |
