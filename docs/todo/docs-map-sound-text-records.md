# Map, sound and text records

In the order a player notices them.

- [ ] [A2 FO3 FO4 Roots] Placed craft have no name: the map stores an index into the name list of the class (`m_nameIndex`), a random name is drawn when the index is outside the list, and -1 means the own name stored in the map. STA64 reads only the own name.
- [ ] [A2 FO3 FO4 Roots] Health, special energy, crew, shield delay, race and the invincibility flag a map stores for a placed craft are not applied; the original applies all of them. Check first which installed maps differ from the defaults.
- [ ] [A2 FO3 FO4 Roots] No sound while a repair yard holds a ship or a craft transports (`docs/data/sounds/ambient.attached.toml`).
- [ ] [A2 FO3 FO4 Roots] A repeated key of the string table shows its first text; the original shows the last one and compares only the first 40 characters of a key (`crates/sta_content/src/strings.rs`).
- [ ] [A2 FO3 FO4 Roots] The reasons a lobby refuses a start (`LFR`), why a player left (`DEPARTURE`) and the sync and multiplayer save messages (`MULTIPLAYER`) are STA64's own texts instead of those of the string table; of the `MP` family only a part is used.
- [ ] [A2 FO3 FO4 Roots] The minimap colour of a team (`MapColor`), the starting crew capacity, the map's officer limit (missions only) and the name and race of a computer team in a mission are not read.
- [ ] [FO3 FO4 Roots] The time the defenders hold out in Assault (`MPDDefTime`) is applied for stock Armada II only.
- [ ] [A2 FO3 FO4 Roots] Map lights of binary maps are white: the maps store a light colour after the light's transform, and `parse_binary` in `crates/sta_bzn/src/lib.rs` does not read it (`docs/data/maps/object.lightcolorred.toml`).
- [ ] [FO3 FO4] The few maps saved as text load without their paths, team table and object names (`parse_text`).
- [ ] [A1 FO3 FO4 Roots] STA64 shows tooltips on the resource readouts in every game. Compare them with the originals; the Fleet Operations hooks change them.
- [ ] Compare on the originals: which volume setting the button sounds and the effects follow, the limit on simultaneous sounds, the distance fade of the Fleet Operations sound system, and what Armada I does with a missing or repeated text key.
