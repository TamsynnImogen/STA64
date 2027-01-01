# Whole models move by each game's events (PR #3029)

## Follow-ups

- [ ] [A1 A2 FO3 FO4 Roots] A craft with a wormhole generator loops its model while its wormholes are open, and plays it forward and holds when they close (read from the executables, static). The view does not say that a generator's wormholes are open; add the two cues to `render/anim/rules.rs` once it does. This is what keeps `sod.anim.trigger` at partial.
- [ ] [A2 FO3 FO4 Roots] A starbase takes freighters and, with a repair dock, craft for repairs, and the two move it differently. The view's docked flag does not say which it is; STA64 takes it to be a freighter.
- [ ] [A1] An officer upgrade at a starbase with `buildAnimation` shuts the model at its start and does not open it at its end (read from the executable, static). STA64 moves the model with its builds only.
- [ ] [A1 A2 FO3 FO4 Roots] An effect (a shot, an explosion, a worker bee with `animateBees`) loops every track of its model in the original (read from the executables, static). STA64 loops the repeating ones, but plays an open-ended track forward and back and then rests it for a period.
- [ ] [A1 A2 FO3 FO4 Roots] The order of an ion storm's turn and a track that plays is not read: a node whose track plays does not turn (`render/spin.rs`).
- [ ] [A1 A2 FO3 FO4 Roots] What moved a unit before a save is not kept: after a load a unit stands as its class, its key and what it does at that moment make it. An Armada I yard that stood open after a build is shut, a unit that held its last key after a shot shows its first. The saves hold nothing of the presentation.
- [ ] [A2 FO3 FO4 Roots] A craft that is destroyed while it is docked tells the station nothing in the original, so a station a freighter was docked at loops on (read from the executable, static). STA64 follows the docked flag and ends the movement.
- [ ] [A1 A2 FO3 FO4 Roots] A construction ship loaded in the middle of a build stands shut and sends out no workers: the worker effect (`render/fx/specials.rs`) learns the builder of a site from the `BuildStarted` event alone. The save keeps the builder and `SimLink::production` names it with the site's id; take it from there when no event came.
- [?] [A1 A2 Roots] Second reading of the movement table in `render/anim/rules.rs`, before a grade rises: the Armada I sensor station that never loops, Armada I starbases with `buildAnimation`, and a model under construction on its last key. None of the three was seen on the bench.
