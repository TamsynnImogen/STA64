# Blast crew law, crew-status reloads (#2086, part of #2049)

## Needs your check

- [?] Crew-status reloads (#2049): in stock Armada II, a ship at red crew status should fire about as often as the race's `weaponRed` factor slows it, against the same ship at full crew. Bench (#1772).

## Follow-ups

- [ ] Blast crew law (#2049): per-target rows of the shockwave's crew keys are not read (the original reads rows; no shipped ODF of any install uses them).
- [x] `crewAffectsWeaponDelay` in Armada I (#2049): the original counts a ship with no crew capacity as fully crewed and has no capacity test; STA64 skips units without a crew maximum. Same result with the shipped thresholds. (accepted: same result with shipped thresholds)
- [ ] Target masks in Armada I (#2049): regular fire never reads them (STA64 keeps them off, as the original), but the special-weapon cursor and the AI's special pick do; STA64 applies no mask to Armada I specials.
- [ ] `crewRetreatRatio` (#2049): Armada I uses it as the Armada II family does: a computer-controlled craft (not a station) checks, in its attack routine, whether to break off for repair: when it was attacked within a short fixed time and its shields are below the race's `retreatStrength`, or otherwise when its crew share is below the race's `crewRetreatRatio` and its team's crew pool holds more than a fixed small reserve; in either case it is sent to repair only if its team owns a shipyard. STA64 reads the key but has no AI retreat; add the rule to the AI with both race keys in every profile (Armada I with the crew-pool condition, the Armada II family with its class repair condition). (build-ready: A1: as stated (executable, static). A2, FO 3.x, FO 4, Roots: shields below `retreatStrength` while under attack, else crew share below `crewRetreatRatio` when the class can be repaired that way, only with a team shipyard (executable, static; prior))
- [ ] `beneficial` (#2049): the AI approach for a commanded special and the attack voice default are not applied.
- [x] `recrewRate` (#2049): Armada I station recrew hold after a hit (bench check open). (dup of odf-a1-leftovers-1765.md:5)
- [ ] Blast hits (#2049, review): Blast frames: apply no weapon damage channels and no uni-ordnance shield bypass (the hit carries no weapon); keep only the shockwave's own amount and crew law. (fix: Compared: the shockwave's damage record carries only its amount, the shockwave's own crew modifiers and the blamed source; it names no weapon or ordnance (it keeps the record's default kind). So a blast hit takes no weapon's damage channels and no uni-ordnance shield bypass; the Fleet Operations hooks leave the shockwave routine unchanged. STA64's blast frame still takes both from the weapon that started the blast; read from the executable, static)
