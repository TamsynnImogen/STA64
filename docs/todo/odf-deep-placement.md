# Follow-ups from deep-map placement and separation

- [ ] [A2 FO3 FO4 Roots] The misc-object push counts height for planets only. The original's push also covers other misc objects (type flags, black holes); asteroid fields and similar region solids keep the flat push on the deep depth. Measure which STA64 solids correspond.
- [ ] [A2 FO3 FO4 Roots] Region obstacles (nebulae) carry no height, so on the deep depth they block as before; the original tests the nebula object's own height.
- [ ] [A2 FO3 FO4 Roots] A craft lifted by the 3D push is not clamped to the combat floor and ceiling by this code (it shares the existing lift path); check that a push near the ceiling cannot leave the band.
