# PR #2964: Objectives window and pause box follow the games

Evidence grade: read from the executables, static, unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A match of one player while the briefing, objectives or a message window shows | all | The match ran on behind the window. | It stands still, mission timers included, until the window is closed. A networked match runs on. | The Armada II window stops the game (seen on the bench). |
| Clicks and keys while that window shows | all | Clicks beside the panel and most keys still reached the game. | The window takes them. The in-game menu can still be opened. | As the Armada II window. |
| When a mission opens the objectives window | Sta1Classic | With the first objective, and again whenever the script added one or loaded text. | Only when the script asks to show it; its call to hide it closes it. | The original's rule. |
| `MessageDisplay_Set_Text_From_File(name)` | Sta2Classic, Fo3, FleetOps4, Fo4 | No effect. | Shows the file's first line as title and the rest as text in the objectives window. | The original's rule. |
| Objectives art wider than the screen layout | all classic looks | Cut at the layout's edge, with most of the OK button. | The whole window is moved in and, if need be, made smaller. | STA64's own rule: the button can be reached. The original draws past the edge (seen in one frame). |
| Text longer than its rectangle in the objectives window | Sta2Classic, Fo3, FleetOps4, Fo4 | Cut above the OK button. | Wraps and runs on. | The original neither clips nor scrolls it. |
| Pieces of the objectives art | all classic looks | Could overlap by a pixel, which showed as a thin dark line. | Meet at the same pixel. | STA64's own drawing fault. |
| `objectivesOkayButtonImage`, `objectivesOkayBorderImage` left out | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own button, no border. | The engine's standard picture and border. | The engine's defaults. |
| `pauseGameBlackArea` | all | Not drawn. | Opaque black under the frame. | The original's rule. |
| `pauseGameUnpauseButtonImage` left out | all classic looks | STA64's own button. | The engine's standard picture. | The engine's default. |
| Labels of the OK and Continue buttons | Sta2Classic, Fo4 | STA64's own size and place. | The game's normal font, centred in the button. | As the original (also measured on its frames). |
