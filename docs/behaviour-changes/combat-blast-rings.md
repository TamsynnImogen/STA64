# PR #2687: Only an artillery round's explosion ring counts as an attack; height, class rows and phase cloak count for rings

Evidence grade: read from the executables and the Fleet Operations hooks, static; not measured. Native follows the same rules by our own choice.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| The ring of a self-destruct, a latinum freighter or a mine array hits a craft | all six (latinum and mines: Sta2Classic, Fo3, FleetOps4, Fo4) | The craft took it as an attack by the ship that blew up: alert, answer, distress call, fleet timing, under-attack line | It takes the damage and nothing else happens | Such a ring carries no team, and only a ring with one registers its hits |
| `registerTargetHit = 0` on an artillery launcher | Fo3, FleetOps4, Fo4 | Its ring was not registered either | The ring registers; the shots stay silent | The ring names no ordnance, so the hooks do not find the key |
| Damage channels and the uni-ordnance shield bypass of the weapon that set a ring off | all six | Applied to the ring's damage | Not applied | The ring's damage names no weapon |
| Distance to a self-destruct, latinum or mine ring | all six | On the plane | In space, as for artillery | The engines measure in 3D |
| A ring reaches a phase-cloaked craft | Sta2Classic, Fo3, FleetOps4, Fo4, Native | No damage, but the hit was noted as an attack | Passed over | The engine skips it |
| Rows per target class of a shockwave's `damageBase`, `damageVariance`, `damageThreshold`, `shieldCrewModifier`, `hullCrewModifier` | all six | Ignored | The row for the target's class, else the plain value | The engines look the rows up |
| A hit that does no damage (zero damage, or a phase-cloaked or invincible unit) on a unit in its dying phase | Sta2Classic, Fo3, FleetOps4, Fo4 | Shortened the phase | Does not | The damage routine returns first. Armada I is not read and keeps the earlier rule, as does Native |
| A hit by an own, allied or neutral unit on a ship of a computer player's or a mission's fleet | Sta2Classic, Fo3, FleetOps4, Fo4 (Native: mission fleets) | Counted as an attack on the fleet | Only an enemy's hit counts, also one whose shooter is already gone | The fleets read the time of the last enemy hit |
| `registerTargetHit = 0` and a mission's fleets | Fo3, FleetOps4, Fo4 | The hit counted | It does not | The same time, which the key leaves alone |
| Sound of a ring's hits | all six | The plain hit sound on every tick a craft was in the ring | None | The explosion has its own sound |
| Battle music and the computer player's point defence near a ring without a shooter | all six | Counted as an attack | Not counted | Follows from the first row; STA64's own rules |
