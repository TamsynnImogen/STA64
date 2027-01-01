# Missions convert behind the loading screen; stock mission lists and direct start

## Needs your check

- [?] Stock Armada I and II: starting a mission for the first time shows the loading screen with "Preparing the mission" (own look) or the stock bar moving, then the mission; no button or mark names the conversion anywhere.
- [?] Stock Armada I and II mission lists: names only on the list picture's own rows, only the missions reached so far, OK and Cancel where the original has them.
- [?] Stock Armada I, Armada II and Roots: a mission and an Instant Action game start by themselves when the loading screen is done; a mission's opening film follows directly.

## Follow-ups

- [ ] The stock mission lists preselect the furthest mission reached; the originals open with no row chosen and the confirmation does nothing until one is.
- [ ] A converted script the player edited can no longer be replaced from the game (delete the file, or use the converter's command line). Decide whether the options or "Report a problem" should offer it.
- [ ] Armada I has no stock loading picture in STA64 (its loading screen is STA64's own layout, without the mission's briefing text); what the original's loading screen shows was not established.
- [ ] Stock Armada II holds a finished loading screen for a fixed short time before the match starts (executable, static); STA64 applies the configured hold only where the install's configuration names one.
- [ ] The in-match objectives window that some stock missions open at their start, with the match paused until it is confirmed, is the one wait the originals have; STA64 does not pause there yet.
- [ ] Fleet Operations 3.x and 4 hide Single Player in the original unless their rules file switches it on (hook and install data); STA64 shows the screen whenever the install has campaigns. Their mission list, where a mod of theirs has missions, is drawn as the Roots window.
- [ ] A campaign with more missions than the stock list window has rows scrolls in STA64; what the originals do with more was not looked at.
- [ ] The conversion of one mission reads the engine's files each time (Armada II); measure a cached start on a slow disk and keep the engine data between starts if it is noticeable.
- [ ] The first conversion of a stock Armada II mission takes a few seconds behind a bar that moves in three steps; report finer steps from the converter if that reads as a stall.
- [ ] The deployment options are settings no stock-look screen shows; decide whether the options menu of STA64's own look should carry them once the deployment panel is not the only place.
- [ ] Planning a conversion (it mounts the install) and loading the campaigns again after it run on the main thread, behind the loading screen that is already drawn: the bar stands still for that moment. Move both to the conversion's thread.
- [ ] STA64's own debrief screen still comes after a mission under the stock looks. Armada II has none (measured): after a win the Admiral's Log comes up and its Done leads back to the campaign. Armada I was not measured. Done in the next change, on top of this one.
