# A shield system a craft never had is not lost (fix/no-shield-system-is-not-lost)

- [x] Armada II family: which causes record the shield points the retreat test compares (`repair/downed_shields.rs`). (fix: a nebula, a cloak and a crew transfer record them; a timed weapon effect and a script's switch record nothing, also when they take the shields down, so the craft always goes home; read from the executables and the hooks, static)
- [ ] Armada I keeps the same record and its retreat test compares it while the generator is disabled (read from the executable, static); `DownedShieldRules::ARMADA_1` says it keeps none and STA64 compares the live shields.
