# Roots loader class objects for mods: read-only class fields (#2067, #2028 R7)

## Follow-ups

- [ ] Class-object setters (#2028, ruling Q12): `repairRate` and the eleven terrain class fields are accepted and counted with no effect. If class edits at run time are allowed, they become per-match class overrides in the sim (in the digest and saved), each with a static check of whether the engine reads the key live or only at construction.
- [?] Roots class objects (bench): in a Roots mission read a terrain object's `class` fields (a nebula's, a black hole's) and confirm they are nil. (settled: The loader's `class` property builds only the generic, craft, producer, repair ship and colony class objects, so terrain class fields read nil (read from the binary, static); read from the executable, static)
- [?] Roots `repairRate` (bench): read `class.repairRate` of a repair ship in a Roots mission and check it answers the ODF value, not nil. (settled: `repairRate` follows the stock repair ship class reader and its default; read from the executable, static)
