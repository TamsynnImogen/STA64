# PR #1711: unit voice events follow each game's rule

Evidence grade for every row: read from the executable, static (Armada I,
stock Armada II, both Fleet Operations hook builds; the Roots engine's own
order handler for the super-repair row).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `eventAcknowledge` on move orders | all | a move said the unit's `eventAcknowledge` line | a move-type order (move, warp, guard, patrol, scout, forming up) says `eventMove`; `eventAcknowledge` is for build, mine, search and destroy, autonomy, colonize and (interim) special-weapon orders | the engines' order handlers say the move topic for move-type orders |
| attack line fallback | all | an attack without `eventAttack` said `eventAcknowledge` | silent | no engine falls back |
| speaker fall-through | all | the first ordered or selected unit **that had a line** spoke | the first own unit speaks; when it has no line, nobody does | the engines say the line of the flagged unit only |
| stop, repair, transport, alert, decommission, recrew orders | all | silent | say `eventStop`, `eventRepair` (no shipyard: the fixed cannot-repair line), `eventTransport` (ships only), the alert keys (absent: the fixed alert line, not under Fo3), the fixed decommission and recrew lines | the engines' order handlers |
| priority repair | Fo4 | silent | the repair line (or the cannot-repair line) | Roots routes the super-repair order through the repair path |
| priority repair | other profiles | silent | `eventAcknowledge` | the engines acknowledge it |
| voice cooldowns | all | fixed gaps between select lines, between order lines, between any two unit lines, and between alerts of one kind | none of these; each event's `TriggerInterval` (engine default when absent) applies per event to every caller | the engines have no captain-voice cooldown (Armada II writes and never reads it) |
| same-topic suppression | Sta1Classic | the fixed gaps above | the same captain topic again in quick succession is silent | Armada I's captain voice |
| voice bus admission | all | a line asked for while a voice line played was dropped | an event line with `Voice` on (the default) waits by `SoundPriority` (0 dropped, 1 back of the queue, 2 front); `Voice 0` lines take a single effect slot and are dropped while it is busy; a plain file name keeps the old rule | the engines' event audio queue |
| event name case | all | event names matched in any case | exact case only; a mismatch is silent | the engines compare event names exactly |
| sound pick | all | rotated through the event's sounds | random | the engines pick at random |
| race fallback | all | no sound tagged for the race: untagged sounds, then any race's | with `Table`: the race's tagged lines plus the untagged ones, else silence; without `Table`: the last `Sound` line | the engines' event tables |
| FO combat variants | Fo3, FleetOps4, Fo4 | not read | select within a short time after the unit last fought says `eventSelectAfterCombat`; an unknown variant name says the base line; an absent one is silent (FleetOps4, Fo4) or the base line (Fo3) | the Fleet Operations hooks |
| 3D sound configuration absent keys | all | the stock file's values | the engine defaults | the engines' own defaults; only the maximum distance is applied today |
