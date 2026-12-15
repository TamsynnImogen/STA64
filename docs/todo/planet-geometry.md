# Planet geometry: layers, cloud turn, wobble and tint (#1740 R3)

## Needs your check

- [?] Stock look, Armada II, Fleet Operations and Roots: a planet with ground and clouds shows its clouds running ahead of the turning ground; the pace and sense against the original (Bench, #1772).
- [?] Stock look: the cloud wobble's look against the original (amplitude, pace, the still polar caps; Bench, #1772).
- [?] A race with a non-white `atmosphereTint` owning a planet: the clouds take the tint as the population fills (Bench).

## Follow-ups

- [ ] Stock look: the engine gives every planet layer (ground hemispheres and cloud shell) a lit material whose ambient and diffuse colours are fixed shares of white, and the tint replaces that white on the shell; STA64 lights both layers at full material colour and multiplies the shell's clamped light by the tint. Model the two shares (and tint before the clamp) once a bench frame confirms the brightness (Bench, #1772).
- [x] `atmosphereTint` on a planet without ground (no cities): it takes the sim's race and population at once instead of the drawn, eased ones (interim). (accepted: Interim without ground layer)
- [x] The race's own `atmosphereTextureName` (read by the race, not traced) is not used. (matches: The race's own `atmosphereTextureName` is read into the race record and nothing else reads it; planets draw the planet class's key. In Armada I the race has no such key. STA64 ignoring the race's key matches; read from the executable, static)
- [x] Roots draws the planet with a finer tessellation (render detail only); not applied. (accepted: Render detail only)
- [x] The wobble runs on the CPU for the shells in view; a shader version would save the upload. (accepted: Performance nit)
- [x] The Remaster look keeps its own cloud drift; `relativeAtmosphereSpeed`, `turbulence` and `atmosphereTint` do not reach it (placeholder look, no new Remaster features). (accepted: Remaster look is placeholder)
- [x] `groundDistance` at or above the radius: the ground is held at a small share of the radius instead of the engine's inverted sphere (defensive, nit). (accepted: Defensive nit)
