# A shield system a craft never had is not lost (fix/no-shield-system-is-not-lost)

- [ ] Armada II family: only an effect that also takes the shields down records the shield points the retreat test compares (`repair/downed_shields.rs`). A script's disable, and an effect that disables the generator alone, leave no record in the original, so the test always sends the craft home (read from the executables, static). STA64 records the points in all three cases.
- [ ] Armada I keeps the same record and its retreat test compares it while the generator is disabled (read from the executable, static); `DownedShieldRules::ARMADA_1` says it keeps none and STA64 compares the live shields.
