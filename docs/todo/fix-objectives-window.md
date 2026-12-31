# Objectives window and pause box follow the games (`fix/objectives-window`)

- [ ] Armada II family: a script's later `ObjectivesDisplay_Set_Visibility(true)` opens the objectives window again and `false` closes it. STA64 opens it by itself once for a mission and ignores later calls. (#2577)
- [?] Armada I: a script that shows the objectives window during a cutscene opens it at the cutscene's end in STA64; what the original does then is not read. (#2577)
