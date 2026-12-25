# Later: Follow-ups from test support for more than one crate (#2708, wp/INT-04-test-support, 2026-12-25)

- [x] The test `the_menu_scene_has_no_grid_symbols_or_handoff` in `render/strategic.rs` starts the front end's menu scene, but uses the file's private test helpers. Done with INT-05: it reads the shared facts only (`MenuSceneOpen`), so it stays in `render/`.
- [ ] Two comments and one message in `frontend/screens/stock/tests.rs` still name the old general install variables, which the client no longer reads. Change them when #2469, which edits that file, is merged.
