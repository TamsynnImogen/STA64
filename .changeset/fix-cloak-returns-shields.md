---
"sta64": patch
---

When a Fleet Operations or Roots cloak with `disableShield` lifts, the ship gets the shield points back that it had before, instead of recharging from zero. `decloakShieldDelay` already runs under the cloak, so normally the shields are back at most that long after it lifts; a hit on the empty shields makes the ship wait its own `shieldDelay`.
