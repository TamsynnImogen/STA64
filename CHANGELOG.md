# Changelog

What changed in each STA64 release, for players and modders. The entries come
from the [changesets](.changeset/README.md) of the pull requests in it.

## 1.0.2-alpha (2026-12-22)

### Major changes

- **Saves and replays:** files made with 1.0.1-alpha do not load in this version. Keep the old build if you want to finish a saved game or watch a replay. In multiplayer, everyone needs the same version. (#2510)

### Minor changes

- **Sound:** passing ships and shots have a Doppler shift where the game sets one, more weapons play their `hitSound`, and visible enemy ships and stations are heard exploding. Fleet Operations has more of its combat voice lines, menu and loading music follow the selected mod, and Armada I add-ons can bring their own WAV files (#2367, #2380, #2383, #2411, #2466, #2498).
- **Computer players (Armada II, Fleet Operations, Roots):** they now plan like the originals. They weigh threats, losses and the value of targets across the map, send fleets after goals, switch AI plans during a skirmish and answer distress calls from stations. Scouts roam and hide in nebulae, damaged ships retreat to repair, and special weapons follow each game's own rules. Difficulty now affects their build times and costs (#2420, #2451, #2455, #2456, #2464, #2465, #2470, #2472, #2481, #2486, #2496, #2502).
- **Fog and maps:** a station you have seen stays on the map as a last-seen copy once it is out of sight, and the drawn fog now matches what your ships can really see. On deep maps, movement, station placement and computer players use the full height. Fleet Operations wormhole gates carry ships as in stock Armada II (#2477, #2482, #2483, #2485, #2492, #2494).
- **Game setup:** new choices for map depth and for computer build time, computer resource cost and unit cost, where the game offers them. Fleet Operations and Roots get their Warp switch back, Evolution its technology levels, and Armada I its four start modes with separate dilithium, crew and officer amounts. You can load a saved game from the Armada II setup screen (#2426, #2443, #2445, #2461, #2480, #2493).
- **Graphics:** small ships are drawn larger in the normal camera view, as in Armada II. Glowing hull textures, beams, special-weapon shots and shield bubbles look closer to the originals. Planets and black holes turn at their `Rotation` rate, and the graphics detail setting has five steps that also set the number of stars. Bump-mapped hulls no longer lose parts of the model (#2412, #2413, #2414, #2453, #2458, #2460, #2467, #2495, #2501).
- **For modders, planets:** the new planet key `STA64_groundAlphaGlow = 1` makes the ground glow where its texture's alpha channel says so, for example for city lights. It is off by default (#2462).
- **HUD and controls:** Fleet Operations and Roots show a bar with the effects acting on the selected unit. Armada II, Fleet Operations and Roots read command hotkeys from the install's own input map, so the keys in a mod's `commandHotkeys` table work. Special-weapon buttons follow `buttonSlot` and the tech tree, Roots shows all ten of its places, and directional shields show their strength on hover (#2385, #2403, #2407, #2433, #2488, #2489, #2491, #2499, #2504).
- **For modders, ODF keys:** many more keys behave as in the original games, among them `aiName`, `attackPower`, `buildHardpoint`, `footprintBuffer`, `miningRate`, `shieldScale` (Roots), and `transferStats` and `warpIn` for replace weapons (Fleet Operations and Roots). A unit whose `aiName` gives it no controller now stays passive, so check yours if a unit stops firing on its own. The handbook's key table lists the support per game (#2388, #2402, #2404, #2448, #2449, #2450, #2473, #2474, #2475, #2476, #2490, #2506, #2507).
- **Pathfinding:** ships take the quickest sensible route instead of long detours around harmless nebulae. They anticipate moving asteroid fields and pass behind them, plan around stations by the shape they really collide with, and give up sooner when stuck. Formations keep clear of obstacles, and cloaked ships avoid nebulae that would decloak them unless ordered in or there is no other way (#2368, #2369, #2370, #2371, #2373, #2375, #2381, #2390, #2418, #2454).

### Patch changes

- Each release now comes with a changelog: `CHANGELOG.md` lists what changed for players and modders, and the same text appears on the download page. (#2510)
- **Fixes:** mods start when you select the Roots `Data` folder itself. Roots seats no longer get the wrong team colour from packed archives. Future Tense computer players can deliver their dilithium. A broken entry in a Fleet Operations 4 or Roots technology file no longer discards the rules before it. Ships leave the repair dock straight ahead instead of sliding sideways (#2374, #2416, #2427, #2437, #2447).

## 1.0.1-alpha (2026-12-20)

- **Mods and AI:** Armada I addon technology trees now load for Future Tense. AI plans and included headers preserve their first directives when saved with a UTF-8 signature. Inline technology-tree comments no longer add prerequisites.
- **Combat and HUD:** Directional shield damage, recharge and indicators follow the configured sectors. Inherited ammunition costs, point-defence timing and mixed-selection special weapon buttons have been updated.
- **Production:** Attached research yards, submenu targets and HybridBuild research pods have improved support. The other HybridBuild methods and their combined queue remain incomplete.
- **Rendering:** Planet surfaces support opt-in bump, light, emissive and specular maps. Hull sparks and beam impacts follow moving ships. Fleet Operations construction overlays appear on completion.
- **Map editor:** Create named maps, see newly placed planets, use the minimap while editing and see localised object names where available.

## Alpha 1.0 (2026-12-19)

- First closed alpha.
