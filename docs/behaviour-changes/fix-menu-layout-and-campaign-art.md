# PR #2982: Instant Action where Armada I has it, and the campaign pictures behind the mission list

Evidence grade: read from the executable, static (both games); the pictures' sizes read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Where Instant Action is entered | Sta1Classic | A text button at the top centre of the main menu, which the original does not have | No button on the main menu; the lowest big button of the Multiplayer screen opens the game set-up without a network step | The original's main menu creates no such control; its connection screen's last button is Instant Action |
| Main menu idle movies | Sta1Classic | Each quadrant showed the first frame of its idle movie and moved only under the pointer | Each idle movie loops for as long as the menu is up; the hover movie replaces it under the pointer | The original plays the four idle movies endlessly |
| Single Player: pictures of the campaign cards | Sta2Classic | The first two cards showed only what the backdrop has (an empty frame); the lower two showed one still frame | Every open card loops its movie; a locked third or fourth card shows its gray picture; each picture is drawn at its own size from the card's corner | The original plays every open card's movie all the time; the backdrop carries none of the card pictures |
| Single Player: pictures of the campaign cards | Sta1Classic | A card showed the first frame of its idle movie, and only when its campaign was open | The first four cards loop their idle movies whether open or not; the fifth is drawn only once it is open | The original plays the four always and creates the fifth only when unlocked |
| What stays behind the mission list | Sta1Classic, Sta2Classic | Only the Single Player backdrop: the campaign pictures (and Armada I's title picture) vanished while the list was open | Every card's picture stays, still; the chosen campaign's card shows its hover picture | The original opens the list as a window over the Single Player screen, which stays as it was |
| Place and size of the mission list window | Sta2Classic | Centred, drawn larger than its picture | The picture's own size at the original's fixed place (left of centre, nearer the top) | The original moves the window to a fixed place and does not scale it |
| Place of the mission list window | Sta1Classic | Vertically centred | Slightly lower, at the original's fixed place | As above |
| Main menu flare | Sta2Classic | Never drawn | The flare movie plays once across the logo shortly after the menu opens and again at the original's interval | The original runs it on a timer |
| Previous Menu of the game set-up | Sta1Classic | Led to the main menu | Leads to the Multiplayer screen, where Instant Action is entered | The set-up returns to the screen it was opened from |
