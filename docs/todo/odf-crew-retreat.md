# Follow-ups from AI craft retreat-to-repair

- [ ] [?] Bench (#1772): in Armada I, confirm whether a player-owned craft in an attack auto-retreats to a shipyard when hit below `retreatStrength` or below `crewRetreatRatio` (static read found no AI-only gate; STA64 restricts this to AI-owned craft until measured).
- [ ] AI craft retreat-to-repair: when the shield generator is offline, compare the shield fraction recorded when the generator went down rather than the live shield pool.
- [ ] [?] Bench (#1772): Fleet Operations and Roots, no usable yard: which point does a retreating computer craft warp to (static read: a per-team point whose setter is not found; STA64 uses the team's most recently founded finished base, else its start position, as a stand-in).
- [ ] AI craft retreat-to-repair: the idle check runs every tick here; the original runs it once when a craft stops (and skips it in some game types). Match that, or bench whether it matters.
- [ ] AI craft retreat-to-repair: craft with a live scripted job are skipped (interim until statically confirmed whether the original's AI-controlled check admits mission-scripted craft).
- [ ] AI craft retreat-to-repair: a captured base keeps its old entity id, so picking the highest id can rank a captured base as the newest founded one (interim stand-in for the Fleet Operations fallback warp point).
- [x] AI craft retreat-to-repair: the skirmish AI does not know a craft is retreating and re-issues moves or attacks to it when its target moves, which takes it out of the repair queue. Let `sta_ai` leave craft in a repair queue or FO retreat warp alone, with a soak test. (done in #2420 via `WorldView::is_retreating` and skirmish-controller tests covering both yard repair and FO warp fallback)
