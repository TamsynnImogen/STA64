# Blast crew law, crew-status reloads (#2086, part of #2049)

## Needs your check

- [?] Crew-status reloads (#2049): in stock Armada II, a ship at red crew status should fire about as often as the race's `weaponRed` factor slows it, against the same ship at full crew. Bench (#1772).

## Follow-ups

- [ ] Blast crew law (#2049): per-target rows of the shockwave's crew keys are not read (the original reads rows; no shipped ODF of any install uses them).
- [x] `crewAffectsWeaponDelay` in Armada I (#2049): the original counts a ship with no crew capacity as fully crewed and has no capacity test; STA64 skips units without a crew maximum. Same result with the shipped thresholds. (accepted: same result with shipped thresholds)
- [ ] Target masks in Armada I (#2049): regular fire never reads them (STA64 keeps them off, as the original), but the special-weapon cursor and the AI's special pick do; STA64 applies no mask to Armada I specials.
- [ ] `crewRetreatRatio` (#2049): `crewRetreatRatio` in Armada I: the reader exists; its consumer was not traced. (fix: `crewRetreatRatio` is used by the Armada II family: while a computer-controlled craft attacks, it is sent to repair at a shipyard (only if its team has one) when it is under attack with shields below the race's `retreatStrength`, or otherwise when its crew share is below `crewRetreatRatio` and its class can be repaired that way. STA64 reads the key but has no AI retreat; the rule belongs with the AI and should use both race keys. Armada I has the reader; its consumer was not traced here; read from the executable, static)
- [ ] `beneficial` (#2049): the AI approach for a commanded special and the attack voice default are not applied.
- [x] `recrewRate` (#2049): Armada I station recrew hold after a hit (bench check open). (dup of odf-a1-leftovers-1765.md:5)
- [ ] Blast hits (#2049, review): Blast frames: apply no weapon damage channels and no uni-ordnance shield bypass (the hit carries no weapon); keep only the shockwave's own amount and crew law. (fix: Compared: the shockwave's damage record carries only its amount, the shockwave's own crew modifiers and the blamed source; it names no weapon or ordnance (it keeps the record's default kind). So a blast hit takes no weapon's damage channels and no uni-ordnance shield bypass; the Fleet Operations hooks leave the shockwave routine unchanged. STA64's blast frame still takes both from the weapon that started the blast; read from the executable, static)
