# Later: Follow-ups from test support for more than one crate (#2708, wp/INT-04-test-support, 2026-12-25)

- [ ] The test `the_menu_scene_has_no_grid_symbols_or_handoff` in `render/strategic.rs` starts the front end's menu scene, but uses the file's private test helpers. INT-05 moves it into the `frontend/` tests, or replaces the scene by what the strategic view reads of it.
- [ ] Two comments and one message in `frontend/screens/stock/tests.rs` still name the old general install variables, which the client no longer reads. Change them when #2469, which edits that file, is merged.
