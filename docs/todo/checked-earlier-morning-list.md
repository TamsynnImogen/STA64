# Checked earlier (morning list)

- [x] Construction live-feedback fixes accepted (2026-11-11, `construction-a1666d0`): the user confirmed visible beams, later chunk reveal and the constructor staying fixed under normal/queued movement. Automated Stop/cancellation and snapshot checks pass. FPS was not reported; this does not complete broader native/Android checks above.

Run with `--mod "STA2 Classic Mod" --map a2_borg01` and a couple of FO4 maps.

- [?] Nebulae no longer blown out (ScaleSOD no longer scales puff size) — `270c675`
- [?] Skybox shows for prefix skies like `mbgkl` (six faces); seams / orientation right? — `270c675`
- [?] Starfield visible; star size/brightness plausible (size is an estimate) — `270c675`
- [?] Planets textured (`<ground>1`/`<ground>2` + cloud shell); texture not mirrored/rotated — `270c675`
- [?] Ships' running lights / engine particles still sit on the hull after the ScaleSOD change (e.g. `fgalaxy`, ScaleSOD 2.78) — `270c675`
- [?] Asteroid fields show rocks, slowly orbiting/tumbling; size and spread look like the game (spread is an estimate) — aa70e99
- [?] Ships: click / drag-box select, right-click move, Space stop; they turn and arrive smoothly; speeds feel like the game (accel/turn-at-rest interpretation is ours) — a3f2076
- [?] Map camera now: middle-drag orbit, WASD/edge pan, wheel zoom (left/right are select/order); edge scroll not annoying? — a3f2076
- [?] FO4 maps now show Dominion/other ships, defence platforms, corvettes and yards that were missing (models found via ODF `basename`) — bed098d
- [?] The editor's `dlight` arrow gizmo no longer shows; lighting direction matches the game on a map with dlights — aa70e99

- [?] Android / Waydroid first APK (TOOL-10, #253): manually install the ARM64 debug APK and open STA64; record its hash, Android version/active ABI, first-screen result and any native-loader/renderer errors. The current APK contains no original game data and has no SAF importer yet; an empty catalogue is expected. A translated x86_64 Waydroid run is separate from physical ARM64 evidence ([steps and limits](docs/ANDROID_SUPPORT.md#waydroid-smoke-testing)).
- [?] Android lifecycle (TOOL-10, #253): background and resume the app; the frontend should recover without stale clicks or a crash. With staged user-owned content, also check that a running match does not catch up background time or lose the player's existing pause state. Record audio/surface-recreation failures separately; audio focus remains a follow-up.

- [?] Loaded freighters (SIM-19, #256; updated builds only): interrupt mining with Stop or a new Move, then order mining again; the carried resource should be delivered before the next load. When changing resource types, watch that the old resource credits its own counter rather than disappearing or becoming the new resource. The older pinned rally build predates this change.
