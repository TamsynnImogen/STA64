# Armada I mission camera, fade and fleet-wide order calls follow the original

## Follow-ups

- [ ] A1 `AttackMainEnemyBase`: Armada I AttackMainEnemyBase: give the attack-move to the centre of the main-enemy-base cell on the team AI's strategic map whenever the craft passes the gate, also on a map where the enemy has no station (STA64 gives no order then); confirm on the bench. (settled: Armada I gives the order whenever the craft passes the gate (live craft, not dying, scripted-orders flag set): an attack-move (or tactical attack) to the centre of the main-enemy-base cell recorded on the team AI's strategic map; there is no separate case for a map without an enemy station; read from the executable, static)
- [ ] A1 `Add_Team_To_Group`: adds the team's rule-engine character to a rule-engine group whose callbacks may attach AI rules; STA64 keeps bookkeeping only (AI note on #916, closed; AI work now #2050).
