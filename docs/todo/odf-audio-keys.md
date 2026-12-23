# Doppler shift and hitSound by class

## Needs your check

- [?] Doppler shift, Armada II family: pan the camera fast across a battle and listen for the pitch bend of the effects, stock Armada II (DirectSound) and Roots (FMOD); compare with the original once a bench run answers how strong the bend is and whether either system bounds it (STA64 keeps it within one octave, INTERIM).

## Follow-ups

- [ ] Doppler, source velocity: the original moves a unit's sound with the unit and hands its sound system the unit's velocity (stock: a craft's own velocity, other objects their position change; hooks: the object's velocity while it moves). STA64's sounds stay where they started, so only the camera's motion shifts them (`crates/sta64/src/audio/mixer.rs` `KiraAudio::doppler_rate`).
- [ ] Doppler, looping ambient sounds (`ambientSound`): they are mixed by gain and pan in `crates/sta64/src/audio/ambient.rs` and not shifted; the original shifts them by the listener's motion like any 3D sound.
- [ ] Doppler, Evolution and Roots listener position: their hook lowers the listener's height for sound unless a preset view is active (read from the hooks, static); STA64 places the listener at the camera.
- [ ] Doppler, Evolution loose data keeps the stock Armada II factors, which under FMOD give a very low speed of sound; how FMOD handles a source faster than sound is a bench question (STA64 bounds the rate).
- [ ] Doppler, Armada I: the engine reads both keys; its listener and source velocities are not traced, so STA64 does not shift sounds in Sta1Classic.
- [ ] hitSound, Armada I: the class list of the engine's hit-sound routine is not traced; STA64 keeps the special-weapon rule in Sta1Classic.
- [ ] hitSound, Armada II family (every ordnance class plays it on its hit, measured on stock Armada II and Roots): two callers of the hit-sound routine are not a hit (the ion storm torpedo's update and the Manheim effect's clone step); STA64 plays the sound only at a hit event.
