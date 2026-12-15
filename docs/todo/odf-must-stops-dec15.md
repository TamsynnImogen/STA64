# Seven must-stops of the ODF sweep (PR #2035)

## Follow-ups

- [ ] `avoidMe` in Armada I: the game reads the key, but its consumer for non-craft objects is not traced; the prop rule stays STA64's there until it is. (fix: Armada I has one steering-avoidance routine for every object kind: a moving craft looks at nearby objects of any kind whose `avoidMe` is on (skipping itself, its target and objects flagged as not solid) and steers around those within reach by the two radii, with the same lower-class rule as for craft (`avoidanceClass`, a lower-class object is ignored unless nearly stopped). Moving objects that belong to the craft's own group or follow it are skipped; for other craft one extra pass-by test applies first. So props with `avoidMe` follow the craft rule, and STA64's own prop rule should give way to it under Armada I; read from the executable, static)
- [ ] Armada I yard repair: the facility regenerates the pool at a fixed multiple of `shieldRate` through the zero-pool delay timer; STA64 still applies the Armada II `healthRate` service (now at its default rate) to Armada I yards.
- [ ] Destroyed-unit cost: a unit whose dying phase started is charged at that moment in the original even when a script removes it in the same tick; STA64 charges in the end-of-tick pass and loses the charge then. Team elimination also charges in STA64, the original does not.
- [ ] Mission `giveOrder`: the alert orders are not supported, an attack order with a point is refused, and the order forms with no unit are not no-ops on non-craft yet. STA64 has no auto-special match option; when it gets one, the special-weapon autonomy orders apply only while it is on.
- [ ] XML tech trees (FO4, Roots): a producer that pays on queue accepts a build order for an unlisted item (the hooks' build check lets it through); STA64 refuses it.
- [x] Armada I: `miningMultiplier` is still read for class `p_mining` (no effect, the station handles no resource there). (accepted: No effect in A1)
