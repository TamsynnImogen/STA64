# PR #2093: Clear map hover text while the game or save menu is open

Evidence grade: reproduced in STA64 with a Linux Xvfb window and Native content. This is a client UI correction.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| World tooltips during menu input | All | The last unit name could follow the cursor across pause, save and load controls | Clear the unit target and its delay while either menu is open. Keep button tooltips available | The world behind a modal screen does not own the pointer |
