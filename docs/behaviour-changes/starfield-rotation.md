# PR #1888: Starfield layers and background spin follow each game's rule

Evidence grade: read from the executable, static (all five profiles unless the row says otherwise). The
Remaster look keeps its own starfield (a lattice about the camera, sheets drawn larger); it is not changed.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| starfield layers | Stock look, all profiles | every star sized and placed by the background layer's row; the medium and close layers' rows were not read | each layer (`bstar`, `mstar`, `cstar`) uses its own size and distance rows of `ART_CFG.h` | the engine's per-layer rows |
| starfield placement | Stock look, all profiles | a lattice of directions on a sphere about the camera: no parallax | a random shell about the map centre, fixed in the world (rejection sampling, thickness from the layer's variation, quads facing the centre with a random roll): stars show parallax as the camera moves | the engine builds the sky as world-space quads about the map |
| starfield count | Stock look, Sta2Classic, Fo3, FleetOps4, Fo4 | the ODF's counts as written | the counts cut or raised by the detail row's minimum, maximum and scale, each entry rounded to nearest | the engine's count rule (detail row 2 stands in for the detail setting) |
| starfield sheets | Stock look, all profiles | sheet sprites drawn at twice the ODF's size | the ODF's size; the doubling stays in the Remaster look only | the doubling was STA64's own |
| starfield, Armada I | Sta1Classic, Stock look | the layer counts, `.0` sprite, scale 1 | same, now sized per layer and placed in the world-fixed shell | the engine reads no starfield ODF there |
| star camera follow | Stock look | the sky followed the camera | the star shell stays where the map put it; the backdrop faces still follow | parallax |
| starfield fallbacks | all profiles, a mod whose `ART_CFG.h` lacks a starfield entry | a missing index limit was the stock configs' value; missing size and distance entries took the background layer's stock values | a missing index limit takes another layer's, else STA64's own; a missing size or distance entry takes the same layer's nearest other detail row, else STA64's own values | no stock values in code (ADR 0003); stock installs have every entry and are unchanged |
| `Rotation` | all profiles, background planet (`background_obj`) | stood still | turns about its up axis at `Rotation` rad/s; without the key at the engine's small default | the engine's spin |
| `Rotation` | all profiles, black hole | stood still | likewise, with its own default | the engine's spin |
| `Rotation` | all profiles, ion storm | stood still | turns at `Rotation`; without the key it stands still | the engine has no default there |
| `Rotation` | all profiles, wormhole and utritium ball | not read | still not read: the key is stored and never used | the engine never reads it there |
