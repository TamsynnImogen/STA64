# PR #3008: Black around the menu in a match where its picture fills the screen

Evidence grade: read from data (each of these pictures has the size of its game's shell screen, so the original's page fills its screen); what the originals show in a window wider than their screen is not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What shows around the picture of the menu opened in a match (its main page and both questions), when the install's menu picture is mounted | Armada I, Armada II, Fleet Operations 3 and 4, Roots | the match and the HUD, darkened but visible: beside the picture in a wide window, above and below it in a narrow one | black | the original's menu fills the screen, and a match seen beside it looks like a fault |
| The same for the Save and Load screens, opened in a match or from the main menu | Armada I, Armada II, Fleet Operations 3 and 4, Roots | the match or the main menu, darkened but visible | black | as above |
| The Options and Diagnostics pages of that menu, where they are a panel without a picture of their own | Armada II, Fleet Operations 3 and 4, Roots | the darkened match around the panel, in the whole window | black around the panel | the original's option pages fill the screen too; a match that comes back on a sub page would be stranger than the black |
| The network panel of a match ("waiting for" a player, the match stopped for good) while the Options or Diagnostics page is open | Armada II, Fleet Operations 3 and 4, Roots | faintly visible through the darkened window | hidden until the menu is closed | a side effect of the black, not wanted: the panel should stand above the menu (follow-up in the todo file) |
| The place of the frame rate counter, at all times | all | under everything drawn over the match, darkened or hidden by it | above the menu and its pages, the save and load screens, mission fades and titles, the bridge scene and the Admiral's Log; under notices and tooltips | it is the player's own setting, and the black would hide it |

Unchanged: STA64's own look, a stock look whose picture is not mounted, and every small window over the match (the pause box, the objectives and message windows) still show the match.
