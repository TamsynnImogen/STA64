# aiName (Roots): damaged-ship key by the read rule; mission computer seats and the marker freighter (PR #NNNN)

## Needs your check

- [?] Roots: the damaged-ship key now clears the selection even when nothing is damaged, takes damaged own turrets and sensors, and takes the newest objects first up to a fixed cap; confirm in a Roots skirmish (#1772).

## Follow-ups

- [ ] Roots damaged-ship key: the original also asks that the object was drawn this frame; STA64 stands in with "the origin is in front of the camera", so a large object whose origin is behind the camera while its model shows is passed over, and an object drawn nowhere (hidden) is not.
- [ ] Roots damaged-ship key: the view rectangle is the whole window in STA64; the original projects into its overview rectangle, whose relation to the HUD frame is not compared.
- [ ] Roots marker freighter rule: a mission script's switch of a seat's AI flag (`SetIsAITeam` on a seat a script made human, Roots' `Player.isAI`) is kept by the computer player (`sta_ai`) and not seen by the sim, so the rule still follows the setup's seats there. Needs a seam from the AI hub into the sim.
- [ ] The stock stop handler's computer-player test for freighters with no node (`node_choice::keeps_looking`) still asks only skirmish computer seats; whether it asks the same AI team flag (so a mission's computer seats count) is not read.
