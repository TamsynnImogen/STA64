# ODF: station buffers, special-weapon autonomy flag and crew cost per game (PR #2316)

## Follow-ups

- [ ] [FO Roots] `crewCost` on the Fleet Operations cannon class (`cannonimp`, Fo3, FleetOps4, Fo4): the hooks read it with the other use costs and charge them only when the class has costs; STA64 charges no use cost on that class yet. The fire path is `crates/sta_sim/src/combat/weapons.rs`; it goes with the `alwaysDeductValues` line of #1958. No shipped Roots weapon sets it. (build-ready: FO 3.x, FO 4, Roots: same five-cost check and debit as the other hook classes, crew unscaled (hook, static))
