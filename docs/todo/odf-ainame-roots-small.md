# aiName (Roots): damaged-ship key by the read rule (origin on screen, non-producer objects, newest first); mission computer seats for the marker freighter (PR #2536)

## Needs your check

- [?] Roots: the damaged-ship key now clears the selection even when nothing is damaged, takes damaged own turrets and sensors, and takes the newest objects first up to a fixed cap; confirm in a Roots skirmish (#1772).

## Follow-ups

- [ ] Roots damaged-ship key: the original also asks that the object was drawn this frame; STA64 stands in with "the origin is in front of the camera", so a large object whose origin is behind the camera while its model shows is passed over, and an object drawn nowhere (hidden) is not.
- [ ] Roots damaged-ship key: the view rectangle is the whole window in STA64; the original projects into its overview rectangle, whose relation to the HUD frame is not compared.
- [x] Roots marker freighter rule: a mission script's switch of a seat's AI flag (`SetIsAITeam` on a seat a script made human, Roots' `Player.isAI`) is kept by the computer player (`sta_ai`) and not seen by the sim, so the rule still follows the setup's seats there. Needs a seam from the AI hub into the sim. (done in odf/ainame-mission-ai-flag: the mission sends `Edit::AiTeam`, saved and hashed in `sta_sim::ai_team`; `computer_seat` and the pursuit seats follow it; tests `freight_rules_tests::a_roots_marker_freighter_follows_the_ai_team_flag_a_mission_script_writes`, `a2_tests::the_ai_team_flag_a_mission_script_writes_decides_the_pursuit`)
- [ ] The stock stop handler's computer-player test for freighters with no node (`node_choice::keeps_looking`) still asks only skirmish computer seats; whether it asks the same AI team flag (so a mission's computer seats count) is not read.
- [ ] Roots marker freighter rule: the MCP seat is `Control::Idle` in the sim, so an agent-played MCP seat counts as a computer seat and its marker freighters no longer go back to mining on their own (an idle skirmish seat's neither). If an MCP seat should count as a player, the sim needs to tell it from an idle seat (review of #2536).
- [x] `Sim::idle_seats` doc comment (`lib.rs`) and `hash_idle_seats` (`alert/a1.rs`) still say only the Armada I idle rule reads the idle seats; the Roots marker freighter rule (and the weapons step) read them too, while the digest hashes them under Armada I only. Setup-fixed, so no desync, but reword the comments or hash them in every profile once any exists (review of #2536). Comments reworded in `odf-ainame-red-alert-pursuit.md`'s PR (the Armada II pursuit reads them too); the digest still hashes them under Armada I only, as they are fixed by the setup.
