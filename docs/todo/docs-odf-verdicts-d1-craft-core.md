# ODF key verdicts per game: craft core (docs slice D1)

## Follow-ups

- [ ] healthRate: passive hull regeneration of every living, non-derelict craft (default a fifth of its shield rate, no combat gate) is missing in the Armada II family; STA64 states hulls never regenerate there. Behaviour-change row when done (#883).
- [ ] healthRate in Armada I: the key does not exist there; check that the yard and repair-ship service does not scale hull repair by it in that profile (possible must-stop, unverified).
- [ ] `<system>RepairTime` (engines, lifesupport, weapons, sensors): passive system repair, destroyed systems included, is missing; an absent key means one second per point; Armada I's value is the time for the whole system (#883).
- [ ] `<system>Hitpoints`: an absent key leaves a one-point subsystem in the original, STA64 has none; fractions truncate; cfg bonus not added (#883).
- [ ] `<system>HitPercent`, hullHitPercent, crewHitPercent: hit-location roll details (absent hull = 100 then scaled, whole-number truncation, timed-off systems keep weight, integer roll) differ (#883).
- [ ] lifesupportLoss: Armada I drains crew even at rate zero (moderate confidence); STA64 does not. (fix: Confirmed: while an Armada I craft's life support is down and it still has crew, each tick it loses `lifeSupportLoss` percent of its remaining crew per second plus a flat one crew per second (the flat part is capped at one per tick), so even a rate of zero drains one crew per second. STA64 should add the flat drain under Armada I; read from the executable, static)
- [ ] attackPower: Fleet Operations hooks score targets by attackPower over hull plus shields; STA64 uses the stock rule in every profile. Bench question: auto-target preference with two enemies in range.
- [ ] canAttack: STA64 hides the attack button for craft with it off; the original uses it only for idle and AI engagement. Bench check whether such an armed craft shows and accepts ATTACK.
- [ ] recrewRate: STA64 holds recrew after a hit in Armada I; the Armada I routine shows no hold. Bench check on a hit starbase.
- [ ] intrinsicValue: Armada II family AI valuation not modelled (AI lane, #916).
- [ ] isHero: info-bar marker and AI special-weapon preferences for heroes missing.
- [ ] distanceBelowGrid, moveBelowCombatArea: Armada I moons and black hole (and the Armada II black hole) sit below the combat floor; STA64 applies the depth to wormhole gates only. Check whether another rule places them first (#1785).
- [ ] scout: Armada II family AI scouting not modelled (#916).
- [ ] preferredSelect: Fleet Operations 3.x and 4.0 read it; STA64 applies it for Roots only. Roots stores it in a different field than 4.0; trace its consumers. (fix: Box selection in every Fleet Operations hook (3.x, 4.0 and Roots alike): once the selection holds a unit whose class has `preferredSelect` on, units with it off are not added; when the selection holds none and a unit with it on comes in, the selection is cleared first. So a box that catches any preferred units keeps only those. The key is inherited and on at the root, so only classes that set it to zero are passed over. STA64 applies this under Roots only and should apply it under the 3.x and 4.0 profiles too; read from the executable, static)
- [ ] ASSAULT: transport attack (capture) is not gated on it in stock Armada II, Fleet Operations 3.x and 4.0 (Roots drops the test); stock capture rule still to be measured.
- [ ] EVOLVE: game-setup build-time modifier for evolve classes not modelled.
- [ ] eastBuffer, westBuffer, northBuffer, southBuffer: Fleet Operations 3.x and 4.0 replace placement in the hook; what it does with the side buffers is not traced, so those cells stay unverified. Roots default for southBuffer differs from stock (to add).
- [ ] race: bench check whether a wrong-case race name fails in the stock engine.
- [ ] physicsFile: the alternative physics file chosen by a game-setup option is not modelled.
- [x] possibleCraftNames in Armada I: the name-assignment routine has the same shape but was not traced in detail, so the cell is left unverified. (dup of compat-craft-names: craft-names.md:13)
- [ ] hidden, resource, resourcesCanHandle: stock Armada II cells rest on earlier traces, not re-traced in this audit; Armada I `hidden` likewise.
- [x] physicsFile: status lowered to partial because the game-setup alternative physics file is not modelled (see the line above). (dup of docs-odf-verdicts-d1-craft-core.md:23)
