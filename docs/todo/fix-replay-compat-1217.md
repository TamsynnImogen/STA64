# Replay compatibility follow-up

- [?] Compare large and small hulls entering a rotated freight dock and departing a yard against each original. Check boundary cases and interrupted launches (#1731, #2004).
- [x] Before a set-up control for marauders is exposed, check that the match permission agrees across lobby, network and replay. (done: the option travels in the lobby, the start message, the replay and the save, with a test for each, in the PR of `fix/setup-and-loading`)
- [ ] After alpha, unify the scripted, repair, launch and freight queue motion data and decouple shared sprite rendering from the explosion plugin.
- [?] Compare Armada I Standard and Map starts on maps with placed derelicts and inactive seats with the original.
