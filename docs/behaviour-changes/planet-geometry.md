# PR #1898: Planet atmosphere, ground and tint follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations builds and Roots run the same routines). Armada I's planets
are model objects; it reads none of these keys.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `groundDistance` | A2, FO, Roots | ground at the radius and the shell 1% above it whenever both textures exist | above zero: shell at the radius, ground that far inside; from -1 to zero: ground only, no clouds; below -1: shell only | the planet constructor's three cases |
| `groundTextureName` absent | A2, FO, Roots | no ground at all | the engine's default ground texture, read from the install | the planet class defaults |
| `relativeAtmosphereSpeed` | A2, FO, Roots (Stock look) | clouds fixed to the ground | relative to the ground, clouds turn on in its sense by the factor (spread per planet) times its angle | the planet instance's update |
| `turbulence` | A2, FO, Roots (Stock look) | no wobble | cloud texture coordinates wobble with polar angle, longitude and game time outside the polar caps while the value is above zero (absent: on) | the shell mesh's recompute |
| `atmosphereTint` (race) | A2, FO, Roots (Stock look) | not read | the tint of the race the cities are drawn for, blended with white by the drawn population's share of the cap, lights the clouds | the atmosphere setup |
