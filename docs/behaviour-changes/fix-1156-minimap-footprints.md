# PR #1699: Minimap footprints follow the original's size, shape and redraw rules

Evidence grade for every row: read from the executables, static (Armada I, stock Armada II, and the
Fleet Operations 3.x, Fleet Operations 4 and Roots engines and hooks, which change none of these
rules). Sizes of stock models were derived from install data with the static rule. No frame of the
original compared yet (#1772). Armada I: its sizes, shape, blend, edges and skip test were read;
its redraw triggers and its icon skip for a resolved map sprite were not, and follow the Armada II
rule (not measured). Map view only: the sim, saves and replays are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nebula footprint width | all but Sta1Classic | the collision radius at `scaleSOD` (mesh nodes only, so zero for sprite-only nebula models), else `effectRadius` | the engine's bounding sphere of the model at `scaleSOD`: every mesh vertex and the corners of every sprite node (sizes from the sprite tables' `@sprite_node` entries, not scaled); a model without points draws nothing; a missing model takes the engine's fallback model | the engine sizes the footprint by its own model sphere and never reads `effectRadius` for it |
| planet footprint width | all but Sta1Classic | `mapSize` texels when set, else the collision radius | twice the model sphere radius (`mapSize` only decides presence) | the planet class computes its map size from the model sphere |
| asteroid field footprint | all but Sta1Classic | twice `fieldRadius` | unchanged, but one texel when the definition has no `mapSize` key (also nebulae and planets) | the class rule applies only when the key is present |
| `mapSize` absent (other classes) | all but Sta1Classic | the footprint sized by the collision radius | craft 2 texels, stations 3, everything else 1 (as Sta1Classic already did) | the engine's default sizes, the same in both games |
| `mapSize` of zero or less | all (class-rule classes excepted) | taken as no key: the default size | no footprint, and still no icon or dot | the engine uses the value as it is; a resolved map sprite always replaces the icon and dot |
| map sprite with no visible size | all | an icon or dot drawn in its place | no icon or dot | the engine skips the icon whenever the map sprite resolves, whatever the size |
| footprint shape | all but Sta1Classic | the sprite stretched over a hard square | a soft ellipse in the square: full colour near the centre, a linear fade to the square's edge, corners cut; the sprite's texture read at the map picture's own texel, not stretched | the engine's Armada II blend |
| footprint shape | Sta1Classic | the sprite stretched over a hard square | the whole square, each channel halved per texel away from the nearer centre axis (a cross); the texture read from one row | the engine's Armada I blend |
| overlapping footprints | all | added, capped at full | combined by a bitwise OR per channel (no brightening, order irrelevant) | both engines OR the channels |
| footprint edges | all | the last texel row and column drawn; objects off a non-square map but inside its square drawn | the last texel row and column never drawn; objects outside the map's own bounds on either axis skipped | the engine's clamp uses the last index as the end, and its skip test the map's bounds per axis |
| moved object or nebula (#1693) | all | its footprint moved at once | it stays where it was until the picture is rebuilt (an object with a map sprite or warp-suppression radius created, destroyed or removed, a new map, a display size change); the rebuild draws everything where it is then | the engine rebuilds its map picture only on those events; a move sets no flag |
