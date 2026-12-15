# Keys with no effect in a game are ignored there (re-audit must-stops, #1798)

## Follow-ups

- [x] `saucerFormation` (re-audit S06): STA64 gates the fusing weapon's integrate rule on it in the Armada II family, but no reader of the field was found in the original (moderate confidence). Check the remaining unnamed code sites of the stock executable first; then remove the gate, or keep it as a STA64 data flag with the original as default. (dup of odf-must-stops-1763.md:7 saucerFormation)
- [x] `healthRate` in Sta1Classic (re-audit S01a, a check, not a verdict): if the yard repair service runs under Armada I it scales hull repair by a key Armada I does not have. (dup of odf-must-stops-dec15.md:6 A1 yard repair healthRate)
- [x] `invalidAsTarget` consumers in `crates/sta_sim/src/combat/` (#883) still read the unit flag in every profile; the content gate makes them inert under Sta1Classic and Sta2Classic. Nothing in `combat/` was changed here. (accepted: Inert under classic profiles)
