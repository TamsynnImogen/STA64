# Ordnance with an effect of its own works whatever launched it

## Follow-ups

- [x] The effects (`crates/sta_sim/src/specials/ordnance_effects.rs`) are launched by the effect objects' area launchers and searching cannons and by a ship's regular weapons. (done: specials/effect-object-launch)
- [x] The button and the cost of a ship's `special` Fleet Operations cannon with an object-making ordnance (an ion storm) (#2573). (done: specials/effect-object-launch)
- [x] A pause ordnance also gives its team a message; in Roots the launcher's `hitChanceMod` chooses which. (done: crates/sta64/src/audio/pause_warning.rs)
- [x] Armada II family, a paused craft (`Specials::update_skipped`): the other timed effects on it (a chant, a disabled system, a shared view, a drain) also stand still in the engine (read from the executables, static). In STA64 they run on: they store the tick they end at in many places, and each needs its own change. (done: `Sim::step_a2_specials` puts them off, specials/effect-object-launch)
- [x] Armada II family: a paused mining station stops unloading its freighters in the engine (read from the executables, static); in STA64 only a paused freighter stops. The unloading is part of the freighter's step here. (done: `Economy::step`, specials/effect-object-launch)
- [ ] Armada II family: a mining beam fired before the pause still brings its load in the engine (read from the executables, static); in STA64 a paused freighter takes nothing in.
- [x] Armada II family: a paused craft that is dying stays in its dying phase in the engine (read from the executables, static); in STA64 the phase runs on. (done: `Sim::remove_dead`, specials/effect-object-launch)
- [ ] Armada I: a held craft's whole update is skipped there too, and the weapon holds every living craft in its radius but the firing ship and its allies (read from the executable, static). In STA64 the held craft only stops, and only enemies that are not cloaked are held (`specials::rules::pause_skips_update`, the target choice of the temporal weapon).
- [ ] Armada II family: a held colony ship in reach of its planet still launches its pods (`Sim::step_colony_ships`). Not read whether the engine stops that.
- [ ] Armada II family: a held chasing mine still moves (`Sim::step_mine_arrays`). Not read whether the engine can hold a mine at all.
- [ ] Armada II family: a direct order to use its replacement weapon still works on a held craft; the engine carries it out in the weapon's own update (inferred from the skip, the order's path not read).
- [ ] Whether a craft still under construction can be paused is not read; STA64 leaves it out.
- [?] Bench: two ships of which one is held by a temporal weapon at full speed. Expected: it flies on at that speed, its special energy has not risen, and its line of ships at a yard waited if the held craft is the yard.
