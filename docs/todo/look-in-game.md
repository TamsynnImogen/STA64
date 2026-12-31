# Look in the game

Things nobody can settle by reading or testing: somebody has to look or listen.
One line, one look, with what to expect. Tick it when it is right; when it is
not, write down what you saw and open an issue. "Beside the original" means the
original game running next to STA64. Collected on 2026-12-31 from the
per-change files, whose older lines are in the git history.

## Any game

- [?] Cloak and decloak an own ship close to the camera, then capture a cloaked one. Hull, lights and glows fade together and smoothly, without dark squares; only the owner sees the cloaked ship.
- [?] Menu, Options, Graphics in a match: open the window size list and press Escape. The list closes and the page stays; a second Escape goes back to the menu.
- [?] Let enemies fight at the edge of your sight, in the grey fog. No smoke, sparks or debris show over ground you do not see at that moment.
- [?] On the setup screen change the technology level, save a preset, leave and load it. The level is back, and the match offers only the matching buildings. Start a match: the settings on the briefing card are separated by a dash. Open Load Game: the times are your local ones.
- [?] During a match with music, unplug the headphones or switch the output device. Sound comes back within a few seconds.
- [?] On a 21:9 screen open a campaign, start a mission and win or lose it. Mission list, briefing and debriefing sit inside their frames, with no text cut off. A mod with its own setup picture: every column of the setup screen has a readable heading.
- [?] A mod whose planet textures carry city lights in the alpha channel: the lights glow on the night side only, and only where they are painted.
- [?] Map editor: make a new map that is not square, check the two starts in Map Properties, place a station and a planet, undo and redo, right-click a palette row, a menu and Exit, drag in the minimap. Each click reacts only to its own button and places nothing by accident. Save a copy, play it, open it again: everything is still there, and the planet has one body.
- [?] Map editor with a mod in another language: names in the palette and the inspector match the HUD, and your own object names stay as typed after saving and loading.

## Roots

- [?] Fly a small escort with a forward cannon against a target well above it and one well below. It turns its nose up or down and only then fires; its torpedoes are small models that point along their flight, with glow and trail.
- [?] Circle one of your ships and one of a race with see-through parts. Engine glows and running lights are bright from every side without dark edges; the see-through parts get darker on the side away from the light.
- [?] Shoot at a large ship whose class sets `shieldScale`. The flash sits well outside the hull and does not cut through it.
- [?] Build a ship in a yard whose bay sits above or below its middle, and repair one there. Both leave the bay straight, without a sideways step, then climb or dive to the rally point.
- [?] Send ships of all sizes through the gaps between the stations of a crowded base. None stands at a station for more than about ten seconds.
- [?] Order a ramming ship at an enemy and watch the last second. It vanishes in the explosion as the hulls meet, not visibly short of the target. Use an ability that pauses or changes the ships around the caster, and a dismantler on a wreck. A wave shows around the ship, and the wreck is taken apart.
- [?] Decloak a ship with the cloak that has to recharge and watch its button. A clock sweep runs until it can cloak again; a plain cloak shows none.
- [?] Put a ship and a station in control groups and select both: each shows its number at the top right, pointing alone shows none. Then select a ship under a boost or a weakening effect: small icons stand in the panel and blink before the effect ends.
- [?] Point at a beam's picture in the unit panel, at a special weapon's button with several ships selected, at the sensor system, and place a building. A ring of the right reach shows each time.
- [?] Rest the pointer on a build button and on a special weapon's button until the long text opens. The special's text ends with its key, and no line starts with "?".
- [?] The game's own keys: a ship's key at a yard with the build page closed queues one, with two yards of one kind each queues one; the keys for alert, special weapons and trade act like a click; the key for damaged ships selects them, and clears the selection when there is none.
- [?] Stop and cancel: with ships and a building yard selected the stop key stops the ships with one answer and cancels one build. After Stop is rebound only the new key works. The cancel key takes back the newest research, then an evolving ship, and pays the cost back.
- [?] Select a cargo ship and point at the empty place between the transport and the formations button. The trade menu's tooltip shows, and a click opens the menu. Fill a yard's build queue to the end. The race icon beside it disappears; at a builder with `percentNebulaWarn = 0` it stays.
- [?] Beside the original at 16:9 and in a 4:3 window: open the objectives of a mission with a long briefing. The panel is whole, its text and the numbers on the HUD have the original's height, and the OK button can be read.
- [?] Finish a match and open the Admiral's Log, then the same in Armada II. Background, tabs, player buttons with race icons and the three tables sit where the original has them.
- [?] A campaign mission: from the first moment each side has the colour the map gives it. The tutorial that opens black fades in on a fleet, a voice speaks, then the game view comes with HUD and objectives.
- [?] A mod of many sides: every entry of the Side and Team lists can be reached, also in a small window. A mod that states `AssetVersion = 40000` has the menus and the HUD of Roots.
- [?] Beside the original, with a mod that ships specular and emissive maps through A2FOExtensions: highlight and glow sit in the same places (#2217).

## Fleet Operations 3.x and 4

- [?] Start a match in a 16:9 window. No lines between the tiles of the loading picture; the bar and the tip sit inside their painted frames. Evolution, Instant Action: play the standard technology list and one other. The shipyard offers different ships.
- [?] Switch a system of an own ship off, or have one shot out, and move the pointer away. A small icon stays under the ship, half see-through.
- [?] Build a station of a type that already stands on the map. The finished one looks the same: same extra parts, same size and place. A yard with a choice of modules, at 1024x768 and 1920x1080: every choice shows once, Build and Back can be clicked.
- [?] Call in a ship that warps in, with a base in the east or west. It may turn first, then arrives at its place without circling.
- [?] Fleet Operations 3.x: let a few warships fight. Cannons fire in bursts with a pause after them.

## Armada II

- [?] Shoot a ship's shields down, save and load. The shields-down effect is there at once, and goes when the crew dies. Hit a shielded ship with the torpedo that switches systems off: the shield flashes although nothing is damaged. A hit on a ship inside a wormhole, or on a colony ship as it lands, is stretched or shrunk with the ship.
- [?] Fire a black hole, a flux wave, a computer override and a commando team at a moving ship. The first two grow, hold and shrink away; the override shows its model on the firing ship, then on the target; the team flies there nose first and stays on it.
- [?] Watch a station being built. After a short while the hull appears piece by piece with sparks at the new pieces, and is whole at completion.
- [?] Look at a planet with clouds for a minute. The clouds drift slowly ahead of the turning ground, shimmer a little and stay still at the poles.
- [?] Attack with fly-by, circle and cloverleaf, by attack order and by Search and Destroy. Passes go by on changing sides, circles are round, and the ship never stops moving.
- [?] Warp to a point far above: the ship climbs along its nose. Order one to a point just above it: it stops close by and levels its nose.
- [?] Send a very large ship through a gap between an asteroid belt and a station that is narrower than its shield: it goes round. Send one just outside the map border: it stops there and does not circle.
- [?] Fly a scout past an enemy base (also in Roots). The computer's parked ships go after it. Destroy a neutral scavenger that has towed a wreck over the map's edge. The wreck stays out there and is not on the minimap.
- [?] Fly into two kinds of nebula and stay in the harmful one for a minute. One computer line for each entry, then the low-crew or low-shields line with pauses between; an ally's ships say nothing. Use a temporal weapon and watch a heavy impact. A sound, a line at the top and a ring on the minimap come with the first, a short shake of the camera with the second.
- [?] Rest the pointer on a ship with a destroyed system, with other damaged ships selected. The icons come and go with the bars.
- [?] A mission with named ships: the card shows the name the mission gives, also after saving and loading. Capture the Flag starts with the same ships as a normal match, and a flag can be picked up.
- [?] Beside the original at 800x600 and on a wide screen: the buttons at the bottom of the setup screen, the empty part of the shield, construction and group bars, the colours of the resource numbers, the gap between an orbital station and its planet, and how far zooming out goes (the original also tilts the view; is that missed?).
- [?] Turn a Borg ship in the light and watch the lattice between its plates, beside the original. Does it get darker away from the light, or keep its brightness?

## Armada I

- [?] A map with drifting asteroid belts: send one ship, then a group, across a belt and along it. They pass ahead when there is time, else behind, fly past fields coming from behind, and never stop for long or turn back.
- [?] The first campaign mission, on a wide window: intro music and voices play, the running cutscene stands inside the bridge screen, the title fades out, the voice ends before the camera pulls back, and the game's music follows without a gap. At the end the closing scene shows the ship or station it is about. The mission in which a starbase is captured: the crew number is there from the start and climbs after the capture; the recrew button draws from it.
- [?] Send a ship into a wormhole, and let one open a transwarp gate. The wormhole grows with its sound and the ship stretches in and out; the gate stays open while there is special energy and closes at once when switched off.
- [?] Instant Action with changed start values, shuffled seats, and a mod that renames the sides and brings its own sounds. The start ships stand beside your base, crew and officers are as chosen, first and last side start with their own ships, and the mod's sounds are gone after it is switched off.

## Mods made for A2FOExtensions, beside the extension's own host

- [?] The shield panel with four facings, in both panel heights and while a facing runs empty: place, fonts, colours, tooltips and translated text; without the artwork two lines of text stand in. Ammunition counters down to the last shot, with their waiting text. Weapon pictures and recharge sweeps in the unit panel and on the special buttons: none missing, also those at the edge of the picture sheet, and the same one lights up for the same shot.
- [?] Launchers that cost several resources, with empty stores and resupply; point defence against many shots at once; muzzle flashes on a moving turret. Wrecks (chance, model, turning), swarms at a moving host (approach, wait, leave, host destroyed), cocoons (hiding, cancelling, completion), and clicks, capture and saving with attached yards.
- [?] Hull customisation: capture such a ship and shoot at it. Textures change to the new owner; damaged parts and scorch marks sit on the hull.
- [?] Menus and sound: own campaign titles, a converted mission that starts from there, menu and button sounds of the mod and of the played race, base Roots sound after switching back, and the sides and fleets the computer players get on the setup screen.

## Two computers

- [?] After both are ready the host changes the technology level: both see it and must press Ready again. A guest can go on choosing a side with the keyboard while the host changes something.
- [?] In a match press Escape on one: the other plays on. Choose Exit: the other is told that you left. The log at the end names the right map on both. Change one rule of a large mod on one side only. Both name the same rule and refuse the match.

## Windows, macOS, Linux and Android

- [?] A Windows PC that never had STA64: unzip a release, start it at a high UI scale, choose between two installed versions, start a mod from the game's own data folder and switch mods. Text and buttons can be read, and sound and voices play each time.
- [?] The same PC: open Report a problem with a short and a long log and save it; the file holds what the preview shows. End the game in the Task Manager: the next start offers recovery. Cut the network during an update: the old version starts again and asks once. Windows and Linux: delete the shader cache, start and close the first menu at once. A clean exit, no pipeline timeout in the log.
- [?] A Mac: F1 to F12 reach the game, at least with fn. On a high-density screen "3D scale: Automatic" is smoother than Native in a nebula, the HUD stays sharp, and clicks hit what is under the cursor.
- [?] Android: during a match switch to another app for a minute while dragging an order. The match stands where it was, a paused one is still paused, no order is given by itself, and picture and sound are back.
