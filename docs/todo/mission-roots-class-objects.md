# Roots loader class objects for mods: read-only class fields (#2067, #2028 R7)

## Follow-ups

- [ ] Class-object setters (ruling Q12): `repairRate` and the eleven terrain class fields are accepted and counted with no effect. If class edits at run time are allowed, they become per-match class overrides in the sim (in the digest and saved), each with a static check of whether the engine reads the key live or only at construction.
