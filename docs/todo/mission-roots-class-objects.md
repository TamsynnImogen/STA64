# Roots loader class objects for mods: read-only class fields (#2067, #2028 R7)

## Follow-ups

- [ ] Class-object setters (#2028, ruling Q12): `repairRate` and the eleven terrain class fields are accepted and counted with no effect. If class edits at run time are allowed, they become per-match class overrides in the sim (in the digest and saved), each with a static check of whether the engine reads the key live or only at construction.
- [?] The terrain class fields read nil because the Roots loader's `class` property never builds those class objects (read from the binary, static). Not checked on the bench; a loader build that calls the wrappers' own class getter would expose them, with values from the class constructors.
- [?] `repairRate` follows the stock class reader and default; the Roots hook re-creates the repair ship class with the same default, but whether its RTTI stays the stock repair ship class (which the loader's factory tests) is derived, not traced.
