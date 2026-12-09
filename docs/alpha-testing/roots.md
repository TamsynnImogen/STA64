# Roots compatibility checklist

Record the exact Roots version and active mod, including whether it supplies its own UI, campaign or rules. Use [the result template](README.md#checklists-and-recording-results).

| ID | Exercise and expected outcome | Status |
|---|---|---|
| R-01 | Start each enabled faction. Check playable race/avatars, scripted starts and missing-avatar fallback. Watch a second launch for state from the prior match. | NT |
| R-02 | Build stations and ships with ordinary and faction-specific builders. Check workbee visibility and shipyard animation. Test Borg or Species 8472 where the mod exposes them. | NT |
| R-03 | Mine, trade where supported, and fill/cancel build queues. Check research, cap conditions and visible resource values. | NT |
| R-04 | Choose a formation and issue move, attack and enabled warp orders via the map and minimap. Record selected units, eligibility, mission warp setting and elapsed time to response. | NT |
| R-05 | Compare combat, shield hits, subsystem loss, crew, boarding, repair and recrew. Record the profile and exact unit matchup before reporting damage. | NT |
| R-06 | Test map-provided colony and gate transitions. Test a mission with active AI; time rally, group departure and arrival. Record if fresh ships join the group or approach alone. | NT |
| R-07 | Compare the loading screen, stock HUD palettes, command order, tint, tooltips and a selected ship's shield/selection effects to the same original release. | NT |
| R-08 | Trigger win/loss, save and reload a skirmish, return to the main menu, and start a different scenario. | NT |

For #1681, use a deferred-payment yard with the authored switch. A mixed queue should rotate completed entries in order. If the queue is full, the first completed item should leave it at one slot below capacity. Exhaust stock and let a repeated job reach the head, then restore stock and check the charge. Lose a lab or fill a capacity pool while a repeated job is waiting. The yard should discard the job before charging. Disable the toggle and verify that pending items remain cancellable and no new repeat is appended. Test save/load, capture and yard destruction with a waiting repeat.

For #1621, use Stock rendering on base Roots or Fleet Ops 4 with damage colouring disabled in the mounted header, then on Classic Enhanced with it enabled. Compare the same weapon and shield levels in both games. Record which cap model appears above and below 20 percent shield strength and whether the effect is a beam hit, projectile hit or shield-down band.