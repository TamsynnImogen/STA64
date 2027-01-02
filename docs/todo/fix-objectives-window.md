# Objectives window and pause box follow the games (`fix/objectives-window`)

- [ ] Armada II family: a script's later `ObjectivesDisplay_Set_Visibility(true)` opens the objectives window again and `false` closes it. STA64 opens it by itself once for a mission and ignores later calls. (#2577)
- [?] Armada I: a script that shows the objectives window during a cutscene opens it at the cutscene's end in STA64, and one that shows it before it has added an objective or text opens it with the first one; what the original does then is not read. (#2577)
- [ ] A save loaded after a new start of the program opens the briefing again and holds the match until it is closed: the Armada II family always, Armada I when the script's last call was to show it. Keep with the save that the window was already shown (`open_objectives_panel` in `game/mission_host.rs`). (#2577)
- [?] Objectives window, Armada II family: a long briefing now runs on below its rectangle, and a window made smaller to fit keeps its text size, so the text may reach the OK button at 4:3 and 5:4. Look at one frame of each shape with a long briefing. (#2577)
