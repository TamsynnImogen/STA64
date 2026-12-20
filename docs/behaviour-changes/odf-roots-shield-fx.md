# PR #2322: ODF: shield and hit effects per game

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shieldDelay` absent from the class chain | A2, FO 3.x, FO 4, Roots | STA64's fixed waits: 3 s after an emptying hit or a transporter pulse, 4 s in all after a nebula or stock cloak | no wait: regeneration on the next tick, the recorded value back on the first tick outside | the root craft class starts the key at zero. Every shipped craft sets the key, so only mods and helper objects without it are affected |
| `shieldDelay` wait while the shields cannot regenerate | A2, FO 3.x, FO 4, Roots | the wait ran on in game time | it stands still while the generator is off, the craft is derelict or may not repair, or its `shieldRate` is zero | one countdown, run only by the shield regeneration |
| Hit at zero, or a transporter pulse, during a nebula or cloak return | A2, FO 3.x, FO 4, Roots | the return came at its own end | it waits for the craft's `shieldDelay` from that hit or pulse | the same countdown |
| Nebula or cloak return of a derelict, or with the generator off when the wait ends | A2, FO 3.x, FO 4, Roots | the recorded value was dropped | a derelict keeps it until it may take it back; the return needs no working generator once the wait is over | the return is gated by the derelict flag only |
| Yard repair, repair beam that repairs shields | A2, FO 3.x, FO 4, Roots | regenerated at the repair's faster pace at once, whatever wait was running | the wait runs at that pace first; only the rest regenerates, and a finished nebula or cloak wait returns the recorded value | the repair runs the regeneration routine with the countdown in it |
| `explosionShieldHit` on beams | FO 3.x, FO 4, Roots | a beam with shields up at its end showed it | never | only the torpedoes' hit builds it |
| `explosionHit` on beams | FO 3.x, FO 4, Roots | at the beam's end, by the shields after its damage, Roots' shield buffer counted | once, on the first moment after it arrives with the target's shields down (or `ignoreShield`), its sound with it; never on a planet | the hooks build it in the beam's update |
| Hit of a beam whose ordnance has `explosionHit` | FO 3.x, FO 4, Roots | its end drew the explosion and played its sound in place of the hull spark and the hull-hit sound | its end draws and plays them as any beam's hit | the hooks replace only the impact particle |
| `explosionHit`, `explosionShieldHit` on `utribeam`, `pdlbeam`, holding and tractor beams | FO 3.x, FO 4, Roots | raised | not raised | these beams do not run the engine's beam update |
| Torpedo impact explosion, several hits in one tick | FO 3.x, FO 4, Roots | every hit read the shields at the end of the tick | each reads them right after its own damage | the hook decides right after each hit |
| Torpedo shield explosion place | FO 3.x, FO 4, Roots | the hull hit point | where the torpedo struck, facing its flight | the hook builds it at the torpedo |
| `explosionSizeFactor` default | FO 3.x, FO 4, Roots | 1 | the engine's beam impact factor | the hooks default to the engine's beam impact factor |
| Impact explosion size without `Radius` | FO 3.x, FO 4, Roots | 8, and at least 1 | the root class's small default, no lower bound | the ordnance class default |
| Beam impact particle with `explosionSizeFactor` set | FO 3.x, FO 4, Roots | the factor times twice `Radius` | the factor times `Radius` | the factor replaces the engine's |
| Impact explosion of class `rumbleexplode` | FO 3.x, FO 4, Roots | stayed where it was built | moves with the struck unit | the hooks attach it |

Native, stock Armada II's explosions and Armada I keep everything else as it was.
