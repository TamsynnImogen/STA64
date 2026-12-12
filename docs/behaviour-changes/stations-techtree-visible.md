# PR #1817: Ship-upgrade pods and repair-yard choice per game

Evidence grade: read from the stock Armada II executable and the Fleet Operations hooks, static
(the Dominion War pod redirect is a hook patch of the engine's upgrade routine; the Evolution and
Roots hooks and the Roots engine leave that routine as stock). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shield-upgrade pod (`upgradeSystem` shields), level 2 | Fo3 | raised shield absorption | raises shield capacity | the Dominion War hook redirects shield pods of every level to capacity |
| weapon-upgrade pod (`upgradeSystem` weapons), level 3 and above | Fo3 | raised the reload rate | raises weapon damage | the Dominion War hook redirects weapon pods of every level to damage |
| shield-upgrade pod, level 2 | Fo4 | raised shield capacity when `SHIELD_DAMAGE_PROTECTION` was absent or at least 1 | raises shield absorption, as in stock Armada II | neither the Roots engine nor its hook changes the stock upgrade routine; the header switch had no engine basis |
| repair-yard choice without a named yard | Fo3, FleetOps4, Fo4 | travel time plus 5 seconds per ship queued at the yard | plus 2 seconds per queued ship | the hooks replace the stock routine and weigh the queue 2 (the Dominion War hook patches the call to it) |
| repair at a team mate's yard | Sta2Classic | a ship could repair at a yard of another player on its team | only at its own player's yards | the stock routine accepts the ship's own team object only |
| replay format | every profile | format 31 recordings replayed | format 32; earlier recordings are refused | the rules above change play where the content digest does not move |
