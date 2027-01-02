# PR #3013: Space, fog, lights, effects, nebulae and storms

## Space, planets, fog and moons follow the originals

Evidence grade: read from the executable, static (the Fleet Operations grid colour: read from the hooks, static).
Nothing here is measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| resource moon (`classLabel = scrap`) while it is mined | Sta2Classic, Fo3, FleetOps4, Fo4 | full size and full glow until it is gone | drawn down to half its size, and its glow shell darker, by the share that is left; a script's scale does not apply to it | the engine sets both from the share every update |
| large nebulae, asteroid fields and planets in the fog | Sta1Classic | in sight by any part of their circle | in sight by their middle | that game asks the middle of every object |
| `cfgSTRATEGIC_GRID_RENDER`, `cfgTACTICAL_GRID_RENDER` missing | all but Native | no map grid | the map grid shows | the mode stays at its zero start, the grid (Armada I: its one grid switch starts shown) |
| `cfgSTRATEGIC_GRID_RENDER`, `cfgTACTICAL_GRID_RENDER` present; the grid key | Sta1Classic | the entries set each view's mode; the key steps through grid, bars, none | the entries are ignored and the grid starts shown; the key shows or hides it in every view | that game has one switch and reads no entry for it |
| colour of the map grid | Fo3, FleetOps4, Fo4 | stock Armada II's yellow | dark blue | the hooks set their own colour |
| mission call `GridVisible` | Sta1Classic | no effect | shows or hides the map grid | the call sets the flag the grid is drawn by |
| a detail-row entry of `ART_CFG.h` the file lacks (`DETAIL_<n>_STARFIELD_*`) | Sta2Classic, Fo3, FleetOps4, Fo4 | taken from a near row or STA64's own values; no count limit | minus one: no stars without the count entries or without a distance | the config reader's answer for a missing key |
| star size below zero | all | no star | a star of the absolute size | the quad's corners only swap |
| star layer with a distance below zero | all | all its stars at the map's centre | no stars | the engine could never place one |
| `DETAIL_<n>_STARFIELD_*` row | Sta1Classic | always the middle row | the row of the `graphics_detail` setting | the engine reads the current detail level's row |
| `STARFIELD_*_STAR_NUM_REPRESENTATIONS` | Sta1Classic | ignored, every star the `.0` sprite | each star one of that many sprites, at random | as the engine picks them |
| tumble and pulse of nebulae while a mission script pauses the game | all | went on | stand still | the engine runs no game cycle then |
| first frame of a new ion storm | Sta2Classic, Fo3, FleetOps4, Fo4 | its parts in the model file's pose | already turned | one-frame flicker removed |

## Special weapons light the hulls, and lights hold still when the camera moves

Read from the executables, static. Stock look only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| point lights lighting the hulls at once | all | the sixteen nearest the camera, so lights switched on and off as it moved | every light that reaches a hull; a buffer of 512 in view and 32 at one place, the last shots left out beyond that | the engine walks all its lights, without a limit; both bounds are STA64's |
| `lightColor` of a psionic disruption or clairvoyant link | Sta2Classic, Fo3, FleetOps4, Fo4 | gone with the ribbon | stands at the firing hardpoint until the special ends | the ordnance stays there while the special runs |
| `lightColor` of a shot whose class has no stock drawing | all | no light | lights along the flight, a beam from its start | every live ordnance carries its light |
| `lightColor` of a repulsion wave | all | no light | stands where it was fired for the ordnance's `lifeSpan` | the ordnance itself does not move (taken for Armada I) |
| `lightColor` of a nebula creator | Sta2Classic, Fo3, FleetOps4, Fo4 | no light | lights from the cloud's centre while the cloud stands | as above; the exact place is INTERIM |
| wave lights' clock | Sta2Classic, Fo3, FleetOps4, Fo4, Native | game time: stood while paused, followed the game speed | real time | the engine's wave reads the wall clock |
| speed boost, psionic insanity, enhanced cloak | Sta2Classic, Fo3, FleetOps4, Fo4, Native | no light on the hull | a wave light each, of a fixed shape and colour | the engine puts one on each |
| nebula out of sight | all | lit hulls and went on pulsing | lights nothing, its phase stands | what is drawn is a last-seen copy, which has no light (Armada I not read, takes the same rule) |

## Weapon, warp and repair effects by the originals' rules

Evidence grade: read from the executables, static, unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| repair sparks (`<system>SparkTime`), who raises them | all but Native | every damaged system that nothing holds off, on a craft with crew | the systems the crew, a yard or a repair ship mends: none after a script's `CraftCanRepair(false)`, none on a destroyed system a timed effect holds; a damaged shield generator sparks under a Fleet Operations cloak, and a class without crew places sparks too | one routine mends the system and raises the spark |
| repair sparks | Native | every damaged system | only at a yard or in a repair ship's beam | STA64's own rule: the same question, and Native's crew repairs nothing |
| the hull's stretch at warp, with its selection bubble and shield hits | FO3, FO4, Roots | the hull kept its length | stretches as in stock Armada II | one warp effect in the whole family, which no hook changes |
| a shot in flight under the fog of war | Armada II, FO3, FO4, Roots | shown when its shooter was in sight at the fire, else only over ground in sight | shown while its shooter or its target is in sight, asked every frame; failing both, over ground in sight within the object culling distance | the original's rule; a target a nebula hides does not count for a shooter outside one |
| a model beam (mining, tractor, holding) of a shooter the player cannot see | all | the model was drawn all the same | hidden like every other shot | the rule for shots did not reach beams drawn as a model |
| a model beam whose model names no material | Armada II, FO3, FO4, Roots | added to the scene (glowing) | drawn opaque, the file's own default | nothing in the original makes a beam additive |
| `opaque` and unknown `@tmaterial` names on sprites and particles | all | blended by the picture's alpha | solid, whatever the alpha | the originals draw them solid (measured, Armada II and Roots) |
| `default` as the `@tmaterial` of a sprite or particle | all | blended by the picture's alpha | cut out at half alpha; solid where the picture has no alpha channel | the originals cut such a picture at one half (measured, Armada I and II); no sprite of the scene in the games' own data uses the name |
| sprite animations on models (blinking, colour cycles, flipbooks, scrolling textures) | Armada II, FO3, FO4, Roots | real time: ran on in a pause, ignored the game speed | the game's clock; real time while a movie plays in the cinematic window | the original's clock |
| `BEAM_MISS_LIFETIME` missing from `RTS_CFG.h` | Armada II, FO3, FO4, Roots | a beam that lost its target ended at once | drawn on for the engine's own short time, counted from the shot | the executables carry a default |
| `particleArt` of a micro-organism drain and a psionic disruption beam | Armada II, FO3, FO4, Roots | drawn nowhere | the model stands on the target while the drain or the disruption lasts | the original's rule; an ordnance without the key still draws nothing |
| a ship copier's shot that misses | Armada II, FO3, FO4, Roots | not seen | flies past its target | every special that misses does |

## Nebulae hold systems off longer, and ion storms end each other

Evidence grade for the Armada II family (A2, FO3, FO4, Roots) in every row: read from the executable, static. Native
follows it by STA64's own choice where it is named.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `disableWeapons`, `disableCrew` | A2, FO3, FO4, Roots | off only while the craft is inside | off for a second longer, as the sensors already were; the craft's special weapons are off for that time too, and the system icons show it | the engine's disable timer |
| `disableWeapons`, `disableCrew`, `disableSensors` on a damaged system | A2, FO3, FO4, Roots | on again on leaving, or when the sensors' second was over | on again once it is repaired in full, so damaged life support goes on costing crew until then | the engine brings a system back only when it is whole |
| `disableWeapons` | A1, A2, FO3, FO4, Roots, Native | held the fire of every craft | spares freighters, and colony ships in every game but Armada I (no such class) | the nebula routine asks for the class |
| `repairValue` | A2, FO3, FO4, Roots | damaged systems only | also destroyed ones, which work again once whole | the nebula routine repairs all systems below their maximum |
| Nebula built by a script or a replacement | A2, FO3, FO4, Roots, Native | drawn, no effect | acts on the craft inside it; routes do not reckon with it yet | a nebula takes its cells when it is built, whoever builds it |
| Overlapping ion storms | A2, FO3, FO4, Roots, Native | each ran its own time | a new one makes every storm whose centre it covers shrink at once | the engine closes them when it makes the new one |
| Ion storm that no weapon made (map, script, replacement) | A2, FO3, FO4, Roots, Native | stood for ever, unchanged and harmless | grows, harms, holds for its `lifeTimer`, shrinks and goes; with no `lifeTimer` right after growing | the storm runs its life itself |
