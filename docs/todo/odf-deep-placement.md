# Follow-ups from deep-map placement and separation

- [ ] [A2 FO3 FO4 Roots] The misc-object push counts height for planets only. The original's push also covers other misc objects (type flags, black holes); asteroid fields and similar region solids keep the flat push on the deep depth. Measure which STA64 solids correspond.
- [ ] [A2 FO3 FO4 Roots] STA64's push off a planet uses three quarters of the radius for the planet and the ship, as before; the original tests bounding spheres. The 3D test inherits that approximation.
- [?] [A2 FO3 FO4 Roots] The Roots up margin comes from the `shieldScale` slot, default 0, read from the research notes of the placement routine; a bench placement above a ship on the deep depth would confirm the slot and the default (#1772).
- [ ] [A2 FO3 FO4 Roots] Stations under construction and replacement sites reserve their place with the object's own position height; whether the original registers a reserved site's height the same way is not traced.
- [ ] [A2 FO3 FO4 Roots] Region obstacles (nebulae) carry no height, so on the deep depth they block as before; the original tests the nebula object's own height.
