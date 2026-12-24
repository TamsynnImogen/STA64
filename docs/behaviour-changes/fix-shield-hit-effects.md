# PR #2622: Shield hits as bright as the original's, starting at the hit, also for hull-only torpedoes

Evidence grade: the doubling is measured on Armada II's frames; the rest is read from the executables and the Fleet Operations hooks, static. Not measured in a running Fleet Operations or Roots; Armada I's brightness is not measured and stays as it was.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Brightness of a shield hit | Sta2Classic, Fo3, FleetOps4, Fo4 | The texture was doubled and tinted in linear light, which looks much dimmer. | The stored colour numbers are doubled and tinted, clamped at full. | The original multiplies stored numbers. |
| Brightness of the shields-down model and the special weapons' shield bubbles | the same | Doubled in linear light. | Stored numbers doubled. | The original draws them with the same routine. |
| Animation of a shield hit | Fo3, FleetOps4, Fo4 | All hits showed the cell of one running clock, so a hit began anywhere in the ripple. | Each hit's animation starts at its first cell. | The hooks start the animation with each effect. Armada I and Armada II keep the running clock. |
| Torpedo with `damageMode` 1 on raised shields | Fo3, FleetOps4, Fo4 | No shield hit, as the shield absorbs nothing. | Shows the shield hit, also with no damage; none with shields down or `ignoreShield`. Each such hit shows its own, so a pair of torpedoes, one of them invisible and without damage, flashes twice. | The original's torpedo asks for the shields, not for the damage. |
| Shield hit or shields-down model or texture that does not load | all | The default was drawn (or the part left out) without a word. | The same drawing; the log names it once. | A mod author could not see the cause. |
| `Profile:` line of the start-up log | all | The same with and without a mod that keeps its host's name and version. | Ends with the active mod and its parents, or `no mod active`. | Reports did not show what was running. |

The colours of Native content's and Armada I's shield hits, shields-down model and bubbles are as before.
