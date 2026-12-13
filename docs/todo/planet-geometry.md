# Planet geometry: layers, cloud turn, wobble and tint (#1740 R3)

## Needs your check

- [?] Stock look, Armada II, Fleet Operations and Roots: a planet with ground and clouds shows its clouds sliding against the ground; the pace against the original (Bench, #1772).
- [?] Stock look: the cloud wobble's look against the original (amplitude and pace). The frequencies and rates are read from the executable; how they combine per vertex is STA64's reading.
- [?] A race with a non-white `atmosphereTint` owning a planet: the clouds take the tint as the population fills (Bench).

## Follow-ups

- [ ] `atmosphereTint`: the engine also scales the shell's material colours by fixed factors when it sets the tint; their role is not established, so only the blend is applied (interim).
- [ ] The race's own `atmosphereTextureName` (read by the race, not traced) is not used.
- [ ] Roots draws the planet with a finer tessellation (render detail only); not applied.
- [ ] The wobble runs on the CPU for the shells in view; a shader version would save the upload.
- [ ] The Remaster look keeps its own cloud drift; `relativeAtmosphereSpeed`, `turbulence` and `atmosphereTint` do not reach it (placeholder look, no new Remaster features).
