# Map, sound and text records

- [ ] [A2 FO3 FO4 Roots] Map lights of binary maps are white: the maps store a light colour after the light's transform, and `parse_binary` in `crates/sta_bzn/src/lib.rs` does not read it (`docs/data/maps/object.lightcolorred.toml`).
- [ ] [A2 FO3 FO4 Roots] Health, crew, special energy, shield delay and the invincibility flag a map stores for a placed craft are not read in the Armada II line. Check which installed maps differ from the defaults and what the originals do with them.
- [ ] [A2 FO3 FO4 Roots] Settings a multiplayer map stores for the lobby (`MPDLockedTeams`, `MPDLockedResources`, `MPDOffLimit`, `MPDMapUnits`) are not applied. Read what the originals do with them.
- [ ] [FO3 FO4] The few maps saved as text load without their paths, team table and object names (`parse_text`).
- [ ] [FO] `AUTOTOOLTIP` texts and the `GAME-HOTKEY` and `GAME-RESOURCES` families of the string table are not looked up. Read how the hooks build and show these keys.
- [ ] [A2 FO3 FO4 Roots] Multiplayer message families (`MP`, `MULTIPLAYER`, `DEPARTURE`, `LFR`) are mostly replaced by STA64's own texts.
- [ ] The grades of the sound and text records rest mostly on code and data. Compare on the originals: which volume setting each sound follows, the limit on simultaneous sounds, the distance fade of the Fleet Operations sound system, and what a missing text key shows.
