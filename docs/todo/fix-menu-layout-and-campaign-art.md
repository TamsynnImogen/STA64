# Instant Action where Armada I has it, and the campaign pictures behind the mission list (#2982)

## Needs your check

- [?] Stock Armada II main menu: the report said Instant Action stands somewhere else than in the original. The executable's rectangles for the three picture buttons equal STA64's, and headless frames at 4:3, 16:9 and 1440p show the button on its artwork; nothing was changed. If it still looks wrong in play, say at which window size and what stands where.
- [?] Stock Armada II, Single Player: all four campaign cards show moving pictures (gray ones for the locked lower two), and with a mission list open the cards stay visible around the list, the chosen one lit.
- [?] Stock Armada I: no Instant Action on the main menu; it is the lowest big button under Multiplayer. The four main-menu movies and the campaign movies run without the pointer.
- [x] Stock Armada II mission list at its original, smaller size: the texts of STA64's extra parts (details, status, convert) are still readable. (No longer applies: the stock list has no extra parts.)

## Follow-ups

- [ ] Stock Armada II hover movies (main menu and campaign cards) play once and hold their last frame in the original; STA64 loops them. Needs a "hold the last frame" mode for panel movies in `media`.
- [ ] Stock Armada II campaign cards: the original keeps the glow movie in step with the normal one when the pointer enters; STA64 starts it from its first frame. The campaign symbol also plays once and holds.
- [ ] Stock Armada I never locks its first four campaigns: pointing at one whose predecessor is unfinished shows a notice text, and a click still opens it. STA64 keeps them locked.
- [x] Stock mission lists (both games) show only the reachable missions as rows of the list picture's own row buttons, with the game's row pitch and button pictures. (Done with the stock mission flow change: names only, no details, status or convert parts.)
- [ ] Stock Armada I main menu: the version label in the lower right corner is not drawn; a text button does not light its paired movie (and the reverse), as the original does.
- [ ] Stock Armada I Multiplayer screen: only the Instant Action entry was added; the screen's own layout and button pictures are not the original's.
- [ ] Fleet Operations 3.x Single Player and mission list: the install carries no picture for them, so STA64 clears to the theme's panel colour. Establish from the hook what the original shows there (it carries a plain black picture in that folder). In headless frames the bench scene shows through instead, which the real client does not do.
- [ ] Fleet Operations 4 (Evolution) Single Player and mission list were not compared with the original in this change.
- [ ] The idle movies of the stock shell are stopped and started again whenever the screen is rebuilt (each step of a window resize), and the mission list loads the first frame of every campaign's pointer movie though only the chosen one is drawn. Keep a movie across a rebuild; load only the drawn frame.
- [ ] With the mission list open, both stock games still show the Single Player screen's Previous Menu and Load Game buttons beside the window; STA64 drops them. Draw them (inactive) with the card layer.
- [ ] The chosen campaign's card behind the list shows the first frame of its pointer movie; the original freezes that movie where it was when the card was clicked.
