# The client's install-gated tests ask for the game they are made for (PR #2864)

## Follow-ups

- [ ] HUD checks that run on stock Armada II only and have no counterpart for Fleet Operations and Roots, whose sheets are laid out differently: the base's builder card, the construction ship's crew and officers, the meter while it builds, the price tooltip of a station button (`stock/gpu.rs`). Armada I has its own price tooltip test, the other three are missing there as well.
- [ ] Armada I: no test draws the build queue and the cargo bar from an install; `installed_status_queue_and_cargo_render_and_clear` is about the cards of the Armada II family.
- [ ] Roots and Fleet Operations: the drawn check that a moon shows no highlight (`moon_gpu.rs`) uses the original games' moon model and skips there; pick a resource moon of the install instead.
- [ ] Roots: the string table can lack the officer word of a build cost. STA64 then writes its own word; what the original draws there is not known.
- [ ] Armada II: `stock_smooth_craft_pitch_bank_and_arrive_at_height` (`crates/sta_sim/tests/smooth_attitude_install.rs`) fails for one craft whose physics file sets the pitch keys: it never pitches up on its way to a point above it. Whether the craft or the test is wrong is not known.
- [ ] Roots: `colony_lights_frames_on_a_stock_map` skips there, because the map it takes has no planet with two ground hemispheres; let it look for a map that has one.
- [x] Native in-game graphics options fit above Back at 800×600. Verified the GPU capture and the size matrix through UHD (#2904).
