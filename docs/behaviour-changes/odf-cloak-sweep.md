# PR #2131: Cloak keys from the per-game sweep follow each game (Roots first)

Evidence grade: read from the executables and the hook DLLs, static (Roots point defence: measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Fleet Operations cloak, press while engaging | Fo3, FleetOps4, Fo4 | ignored | kept; decloaks on the tick after the cloak completes | the hook clears a request only when it acts on it |
| Fleet Operations cloak, press while disengaging | Fo3, FleetOps4, Fo4 | ignored | dropped while the recloak wait runs, else kept and engages once visible | same |
| Immediate cloak with a pending Fleet Operations request | Fo3, FleetOps4, Fo4 | request cleared | request kept; decloaks on the next tick unless the recloak wait runs | the jump does not clear the request field |
| Recloak wait (`shotDelay` on `cloakingdeviceimp`) | Fo3, FleetOps4, Fo4 | `shotDelay` times the crew factor | also times the team's weapon reload modifier and the shot jitter; `ignoreShotDelayEffects` not read | the hook resets the shot timer through the engine's shot-delay routine |
| Fully cloaked Fleet Operations cloak, research lost | Fo3, FleetOps4, Fo4 | stays cloaked | decloaks on the next tick | the hook checks the research every tick |
| Research gate on engages | all (Sta1Classic included) | player orders only | every engage (scripts, computer players, team change, cloak mode switch, Roots spawn engage); the immediate cloak still skips it | one ability check behind every engage |
| Roots spawn engage (`stepSize = 0`) | Fo4 | always | only when the craft can cloak (researched, pool holds the cost, weapons on); also for `cloakingdeviceimp` | constructor runs the ability check; its device lookup matches the Fleet Operations class |
| `replacementResetSpecialEnergy` after a Roots spawn engage | Fo4 | the engage cost stayed paid | the pool ends full | the hook fills the pool after the constructor and the stat transfer |
| Energy runs out under `energyDrainRate` | all (Sta1Classic included) | drained to zero, disengage in the same tick | a pool short of one tick's drain gives nothing, the disengage starts next tick, the remainder stays | the device compares the pool with the drain before taking it |
| Nebula `disableCloak` on an engaging stock cloak | Sta2Classic | engage stopped at once | the engage finishes, the decloak follows on the next pass | the plain decloak acts only on a full cloak |
| Phased craft in a nebula | Sta2Classic, Fo3, FleetOps4, Fo4 | every nebula effect applied | no nebula effect while fully phase-cloaked | the nebula's effect routine returns for a phased craft |
| Specials during the engage and disengage | Sta2Classic, Fo3, FleetOps4, Fo4 | held | a human-ordered special is ordered as usual; from a full cloak only `cloakEnable` | the special order gate tests the full cloak only |
| Computer player's special choice under a cloak | Sta2Classic, Fo3, FleetOps4, Fo4 | full cloak only gated | only `cloakEnable` specials in every cloak state | the ability-to-fire check tests every cloak state |
| Toggled-on weapons at the engage | Sta2Classic, Fo3, FleetOps4, Fo4 | stayed on (held) | switched off: toggled point defence, auras, boosts, sustained beams (Fleet Operations cloak only with `disableWeapons = 1`) | the engage switches toggled weapons off |
| Point defence under a cloak | Sta2Classic, Fo3, FleetOps4, Fo4 | held by the cloak (Fo4: free only when fully cloaked) | not held by the cloak in any cloak state (engaging, cloaked, disengaging); the Fleet Operations ordnance defence fires, a toggled one fires once switched on again | point defence does not read the cloak hold; the full cloak measured on Roots, the engage and disengage halves interim |
| Cloak enhancer | Sta2Classic, Fo3, FleetOps4, Fo4 | cloaked craft in range only | every able craft in range, in every cloak state; ends when the craft leaves the range (the original keeps a short tail: interim) | the enhancer starts its timer on every able allied craft |
| Weapons system destroyed under a cloak | all but Sta1Classic legacy | the hold's lift cleared `WEAPONS_OFF` | stays off | a destroyed system does not fire in any game |
| Mines and a craft that engages or disengages | Sta2Classic, Fo3, FleetOps4, Fo4 | valid mine target | skipped | the mine's search tests every cloak state |
| `turnToFire` while fully cloaked by `cloakingdeviceimp` | Fo3, FleetOps4, Fo4 | turned to the target | holds its heading | the hooks skip the turn |
