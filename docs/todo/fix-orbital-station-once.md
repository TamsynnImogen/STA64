# An orbital station of a map is drawn once (fix/orbital-station-once)

- [ ] Map editor, Armada II family: for an orbital station the inspector shows the place the map file has, not the place on the ring (`editor/inspector.rs`). Changing one coordinate there moves the station to the file's place until the map is loaded again, which puts it back on the ring. Show the ring's place, or say that the planet decides it.
