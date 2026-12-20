# PR #2332: Combat: advance numbered point defence delays per mount

Evidence grade: read from the A2FOPointDefenseCycles specification and exercised with synthetic weapons and a mounted testbed child. No original-engine measurements.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shotDelay0 through shotDelay63 on PD | A2, FO3, FleetOps4, Roots and Native | no per-interception cycle | apply contiguous delays after committed attempts, fall back to the plain value for invalid policies | honour authored bursts without interference from rejected candidates |
| saveFireCyclePoint and shotCycleResetTime | same | ignored by PD | repeat at the configured index and reset after ready idle time | continue each mount independently across saves |
