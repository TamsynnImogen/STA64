# Start helpers: hidden pods and faction objects

Status: the hiding and the lifecycle are implemented. Hidden units are not
selectable and not in any player's visible set (`EntityKind::hidden`, sim
view); `invalidAsTarget` units are skipped by automatic targeting
(`sta_sim/src/combat/targeting.rs`, `weapons.rs`); the start-helper lifecycle
(expiry, instant replacement) is SIM-28, `crates/sta_sim/src/start_effects.rs`.
Still open: the unit-cap pods with `requiredOfficers` are not run, and what the
originals do with these objects at run time is not measured.

Playtest report (2026-11-12, Roots with the Fleet Ops HUD): grey squares round
the start that could be selected, named after the engine's helper pods and the
race's faction object.

## Where they come from

Evidence grade: read from data (Roots, FO 4.0, FO 3.x, Dominion War, stock A2,
STA2 Classic and Armada I race ODFs; the per-ODF survey is kept outside the
repository).

Roots' race ODFs list engine helpers among their `standardUnits` (an AI pod,
a generic or race-specific start pod, and a per-race faction object). FO 4.0,
FO 3.x and Dominion War list at least the faction object. Stock A2, STA2
Classic and Armada I list none. The generic start pod is every race's, although
it keeps one race's display name.

Before #375 (UI-18 follow-up, merged 2026-11-12: "honour authored craft
names, HUD colours and standard starts") `Races::loadout` kept only craft and
station classes, so `classLabel = "pod"` entries were dropped. #375 made the
start the authored list exactly (docs/UNIT_INFO_STARTS.md), which placed the
pods as ordinary props: drawn (no model, so a placeholder), on the minimap,
selectable.

## What the data says

Every helper, and everything its weapons spawn, carries `hidden = 1`,
`basename = "effect_empty"`, `mapicon = "mapicon_empty"`, `invincible = 1`,
`invalidAsTarget = 1`, `perceivedNeutral = 1`, `clearsFog = 0`,
`officerCost = 0`, `iAmGameToTheDeathCondition = 0`: no model, no minimap icon,
not a target, never counts for victory. Their lifecycle is driven by
`autoExpireTime` and instant replace/spawn weapons (`replacementInstantPlayer`,
`replacementInstantAI`, `replacementInstantDelay`, `replacementMode`,
`requiredOfficers`).

Grades: the keys above are **read from data**. That `hidden = 1` means "not
shown to or selectable by the player" is **data by convergence** (every helper
and every object they spawn has it, together with an empty model and minimap
icon; STA64's map loader already treats `hidden = 1` map objects as editor
markers), not a documented engine rule. Hidden objects with real models exist,
so `hidden` does not by itself prove the engine skips drawing; for start
helpers the empty model makes that moot. The timings, which AI conversion
wins, `replacementMode` 0 vs 2 and the officer test of the unit-cap pods are
**not measured**.

## What STA64 does now

The sim's view hides every unit whose ODF has `hidden = 1`
(`EntityKind::hidden`): it is not `SELECTABLE` and is in no player's visible
set. In a seated match the client draws, radars, hovers and picks only what
`visible_to` returns, so the helpers are gone from the screen. A view with no
local seat (the `--map` viewer, the menu scene) or with no visibility data
still draws everything. The helpers stay in `WorldView::units` and in the sim:
missions find them by id (though `canPlayerSee` / `A2.IsVisibleToTeam` now
answer false for them; what the original answers is unmeasured), the sim's
tech tree counts them, and the skirmish AI takes its own units from `units`
so their tech-tree role (a starbase that requires the faction object)
holds for it too. Sim state, digest and snapshot are unchanged; AI decisions
on installed FO/Roots/DW content can change, because enemy helpers left the
AI's visible set (an AI could target an invincible enemy pod before).

`hidden = 1` is not "never drawn" in general: some FO/DW effect objects are
hidden and clearly visual. Drawing should follow the object's model and class,
and `hidden` keep meaning "not selectable, not on the minimap".

`invalidAsTarget` is read: units that have it are never picked by automatic
targeting. An explicit attack order on one is not refused (unmeasured).

## SIM-28: what is and is not done

Done (`start_effects.rs`): `autoExpireTime` / `lifeTimer` expiry of hidden
objects and instant replace weapons (`replacementInstantPlayer/AI/Derelict`,
`replacementInstantDelay`, `replacementMode`, conditions, random weights).

Not done: weapons with `requiredOfficers` (listed as unsupported; removing the
faction object would drop a tech-tree requirement and what the original does
is not measured), the moon reveal, and the extra starting ships some races
spawn through a start helper (such a seat starts without them today).

What the originals do with these objects at run time is not measured; the
measurement plan is kept outside the repository.
