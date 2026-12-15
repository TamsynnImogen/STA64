# ODF key verdicts per game: flight, physics, producers and research (slice D4)

Verdicts are from the static re-audit of flight/physics and of stations, construction and research. Evidence grade: read from the executable or hook, static; "derived" where the Armada II routine is unchanged in that engine. Code was not changed.

- [ ] `saucerFormation` (must-stop, dormant): no reader of the field found in the Armada II family executable (a few unnamed code sites unchecked); STA64 gates the fusing-weapon integrate rule on it. Remove the gate or keep it as an explicit STA64 data flag, after the unnamed-site check.
- [x] `impulseToHitModifier`, `toHitImpulseModifier` (Roots): the original rewrites the hit roll; STA64's Roots profile has no such roll (dormant, Roots data sets the keys to zero). Combat, #883. (accepted: Roots impulse hit roll absent; data sets zero)
- [x] `turnControlSquared`: the original parses the bool as true, false, else integer non-zero, so a fractional value reads as false; STA64 treats any non-zero number as true (size XS, dormant). (accepted: turnControlSquared fractional bool edge; dormant)
- [x] `impulseSpeed`, `tooCloseToTurn`, `pathLeadDistance`: when absent, the original inherits the parent class's value; STA64 uses its own defaults (mod-only, shipped data sets all of them). (accepted: absent inherit-from-parent defaults; mod-only edge)
- [x] `leftRightInertia` (Armada I): the play file's lateral skid lag is not modelled by the plain-move model (small). (accepted: A1 lateral skid lag small)
- [x] Hover parameter set (`maxPitch`, `maxReverseSpeed`, `pitchRotationSpeed`, `rollRotationSpeed`, `upDownInertia`, `turnRadius`, `velocCoeffStill`, `velocWhenCoeffHalf`, `sp_pitchAngleCoeff`, `sp_velocAngleCoeff`, `sy_yawAngleCoeff`, `sy_yawVelocCoeff`, `maxRoll`, plus the hover side of `frontBackInertia`, `brAccelControlStiffness`): not modelled in the Armada II family (no shipped hover unit); marked `partial`. (accepted: hover set not modelled in A2 family; no shipped hover unit)
- [x] `maxRotationSpeed`, `rotationAcceleration`, `rotationStiffness`: Armada II Borg pitch and roll righting not modelled (yaw only, dormant). (accepted: Borg pitch roll righting dormant)
- [ ] `sp_pitchAngleCoeff`, `sp_velocAngleCoeff`, `sp_pitchveloccoeff` (Armada I): the loader is read, whether the planar-play servo uses them was not traced.
- [ ] `omegaType` (Armada I), `omegaTurn` (Armada I missile copy), Armada I consumer of `shotAccel`: reader found, consumer not traced; static follow-up. `omegaType` STA64 tests == 1, the original any non-zero (dormant).
- [ ] `buildTime`: AI difficulty handicap and slider, and the game-setup modifier for facility and evolve classes, are not modelled (#916 for the AI part).
- [ ] `buildHardpoint` (Roots): the original forces the producer's ship class to a fixed value when the key is set; meaning not established, not modelled.
- [x] `upgradeLevel`: the original supports only a small fixed range of levels (higher overruns its team table); STA64 accepts a wider range (dormant, leave unless a mod needs it). (accepted: upgradeLevel range edge; dormant)
- [x] `SHOW_SW_AUTONOMY`: STA64 default threshold differs from the original only for small fractional maximum special energy (dormant). (accepted: SHOW_SW_AUTONOMY threshold edge; dormant)
