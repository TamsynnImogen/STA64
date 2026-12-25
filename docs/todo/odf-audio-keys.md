# Doppler shift and hitSound by class

## Needs your check

- [?] Doppler shift, stock Armada II (DirectSound): how strong the pitch bend of a fast camera pan is, whether the system bounds it (STA64 keeps it within one octave, INTERIM) and whether the camera's velocity runs in game or real time (STA64: real time, INTERIM). Roots (FMOD) is measured.

## Follow-ups

- [x] Doppler, source velocity: the original moves a unit's sound with the unit and hands its sound system the unit's velocity (stock: a craft's own velocity, other objects their position change; hooks: the object's velocity while it moves). STA64's sounds stay where they started, so only the camera's motion shifts them (done: an Armada II family unit's weapon, cloak and gate sounds follow it with its velocity; what is left is in docs/todo/odf-roots-bench-sweep.md)
- [x] Doppler, looping ambient sounds (`ambientSound`): they are mixed by gain and pan in `crates/sta64/src/audio/ambient.rs` and not shifted; the original shifts them by the listener's motion like any 3D sound. (done; measured in Roots: the camera's motion shifts them, their object's does not)
- [x] Doppler, Evolution and Roots listener position: their hook lowers the listener's height for sound unless a preset view is active (read from the hooks, static); STA64 places the listener at the camera. (done: a running cineractive counts as the preset view)
- [x] Doppler, Evolution loose data keeps the stock Armada II factors, which under FMOD give a very low speed of sound; how FMOD handles a source faster than sound is a bench question (STA64 bounds the rate). (measured in Roots, the same system: the shift stays linear with no upper bound, and a source receding faster than sound stands still)
- [ ] Doppler, Armada I: the engine reads both keys; its listener and source velocities are not traced, so STA64 does not shift sounds in Sta1Classic.
- [ ] hitSound, Armada I: the class list of the engine's hit-sound routine is not traced; STA64 keeps the special-weapon rule in Sta1Classic.
- [ ] hitSound, Armada II family (every ordnance class plays it on its hit, measured on stock Armada II and Roots): two callers of the hit-sound routine are not a hit (the ion storm torpedo's update and the Manheim effect's clone step); STA64 plays the sound only at a hit event.
