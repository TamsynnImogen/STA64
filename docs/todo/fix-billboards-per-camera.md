# Camera-facing sprites face the camera that draws them (PR #3039)

## Needs your check

- [?] Armada I and Armada II stock HUD, cinematic window with a nebula, a fight and an explosion in it: turn and tilt the map camera; the puffs, glows, shots and fireballs in the window stay as they are and face the window's camera.

## Follow-ups

- [ ] A billboard sprite node that is fading (cloak, build, placement ghost) is drawn through a private standard material, which has no facing vertex stage: for that time it keeps the map camera's direction in the action window. Give the fade a material with `sprites::facing`'s vertex stage.
- [ ] The Refit look's quad effects (`render/fx/quad.rs`: weapon flares and beams, impacts, special weapons, build sparks, drones) and the warp flash are turned to the map camera on the CPU: in the action window they keep that direction. Their rule is "towards the eye", not screen-aligned; `sprites/facing.wesl` has no kind for it yet.
- [ ] A cut-out billboard sprite node in a depth prepass or a shadow view keeps the map camera's direction (the prepass keeps Bevy's own vertex stage).
- [ ] A nebula's puffs fade near the map camera's eye and behind other nebulae as seen from it (`nebula::fade_boards`); the action window shows that fade, not one of its own.
- [ ] A mirrored billboard (a negative size on both axes) is drawn turned by half a turn in a view other than the map's: the vertex stage reads a mirror from the instance's handedness only.
- [ ] A billboard under a parent scaled unevenly takes its size in another view from the lengths of its axes as the map camera turned them.
- [ ] The frame bench's action picture (`STA64_BENCH_ACTION_VIEW`) frames the ground point under the scene's camera; a scene key that names the window's subject would let a pair file hold such a frame.
- [ ] The action window's sky camera stands at the map camera's place, so the stars of the world-fixed shell shift in the window when the map camera orbits.
- [ ] The box that holds a board however it is turned is larger than the flat one, so more boards pass culling: in a nebula-heavy scene with the action window on, a frame takes slightly longer.
