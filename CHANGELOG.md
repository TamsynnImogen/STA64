# Changelog

What changed in each STA64 release, for players and modders. The entries come
from the [changesets](.changeset/README.md) of the pull requests in it.

## 1.0.3-alpha (2026-12-25)

"The Armada II games" below means Armada II, Fleet Operations and Roots.

### Major changes

- **Saves and replays:** files made with 1.0.2-alpha do not load in this version. Keep the old build if you want to finish a saved game or watch a replay. In multiplayer, everyone needs the same version.

### Minor changes

- **Computer players:** in the Armada II games, idle ships at red alert go after enemies they scan or that just hit them, and damaged ships break off for repairs in missions too. In Fleet Operations and Roots, damaged ships without a repair yard fall back to the base their side is building at, and reinforcements arrive there. Computer players plan with their free officers, no longer repeat refused build orders and use temporal weapons against threatening enemy groups. Marauders fly in from outside the map, tow derelicts away and come back for more (#2525, #2533, #2544, #2547, #2548, #2554, #2555, #2556, #2632, #2692, #2733, #2753).
- **Economy and match end:** an orbital station can be built at any free planet, also inside a nebula or beside another station. In Fleet Operations 4 and Roots, recycling pays back a share of the price you really paid. A tractor beam no longer lets go when its ordnance's `lifeSpan` runs out. In the Armada II games, a player left with only abandoned ships loses once the remaining players are all allied, and nobody wins while only such players are left (#2554, #2560, #2647, #2734).
- **Movement and pathfinding:** many cases where ships stopped for good are fixed: in front of narrow gaps, beside asteroid fields and stations, at the map edge, inside wormholes and at crowded destinations. Groups pass a narrow gap in single file instead of splitting up (not in Armada I), stragglers catch up, and a stop order reaches the whole formation. Ships sent into a wormhole as a group each fly in, then travel on separately. An order that makes no headway ends after a while. Freighters unload even when another station covers their place at the dock (#2659, #2677, #2678, #2688, #2689, #2691, #2714, #2719, #2729, #2732, #2736, #2741, #2747, #2768, #2769, #2770, #2788, #2793, #2802).
- **Combat:** in the Armada II games, a ship whose target is gone turns on the next enemy in reach, except at green alert. Your ships stop firing at a target that has lost its crew and leave derelicts alone unless ordered. Weapons, docks, guards, warp and wormholes now measure ships by the shield ellipsoid (`shieldPad` included), so distances shift a little. Attack runs and torpedo flight follow the originals. Mines in Fleet Operations and Roots go off only at enemies, and idle Roots fighters hold fire while their carrier is at green alert or scouting. Blasts from self-destructs and mines take height into account and no longer count as an attack (#2514, #2516, #2518, #2530, #2652, #2653, #2665, #2680, #2687, #2716, #2721, #2725, #2748, #2796).
- **Special weapons, orders:** in the Armada II games, a button press orders every selected ship that has the weapon, even one that is not ready. That ship drops its old order, and if it is still recharging or short of energy on arrival, the order ends without a shot. New ships wait out part of `shotDelay` before their first special. Special weapons that only do damage are now used automatically by computer players, and by your ships on medium or high special-weapon autonomy; so are point defence and hologram emitters (#2520, #2528, #2538, #2539, #2541, #2559, #2634, #2679, #2700, #2715, #2720, #2759).
- **Special weapons, effects:** in the Armada II games, a temporal weapon stops everything about the ships it holds, neutral and cloaked ones included, and the computer warns you of it. A plain cloak can be dropped the moment it is full and raised again the moment the ship is visible. Reflectors and point defence can be switched on while a ship is still cloaking. Micro drain shots lead their target and fly straight on if they lose it (#2517, #2546, #2661, #2662, #2712, #2800).
- **Hotkeys:** the Armada II games now take the stop, cancel, build and special-weapon keys from the install's or mod's `Input.map`. **Space no longer stops ships there**; bind it to Stop under Controls to get it back. Build keys work with the build page closed. Stop and cancel end one build at a time instead of emptying the queue. In Roots, the damaged-ship key picks ships as the original does (#2513, #2524, #2536, #2553, #2557, #2560, #2562, #2642).
- **HUD:** Fleet Operations and Roots show shield and hull bars on selected units, on the unit under the pointer and on your own damaged units, but no longer on damaged enemies. The race's bracket marks the unit under the pointer, and selected units show their control-group number. Pointing at a weapon draws its range. In all Armada II games, freighters show their cargo in the resource's colour, tooltips list missing technology, and build prices follow the unit cost option (#2523, #2558, #2638, #2647, #2651, #2654, #2668, #2790).
- **Ship names and the Admiral's Log:** in the Armada II games, ships keep their name when they rise in rank or separate, and names given by a map are used. The log lists each ship by name and follows it when it changes class. In Fleet Operations and Roots, the tactical view stays with a ship that is promoted or, with `replacementKeepName = 1`, replaced (#2620, #2643, #2658, #2663, #2755).
- **Graphics:** Fleet Operations 4 and Roots no longer show player colours on ships and stations by default, as in the originals. To turn them on, tick **Team Colors** under Options, Graphics. Shield hits and the shields-down effect have the original's brightness and movement, bump maps are lit from the right side, and hull parts that were missing are drawn. Engine glows, planets, ion storms and landing colony ships also look closer to the originals (#2527, #2532, #2545, #2621, #2622, #2623, #2629, #2633, #2635, #2773, #2777, #2779, #2791).
- **Sound:** menus play music in Roots again, and each game follows its own menu music list. In the Armada II games, every weapon's `hitSound` plays when it hits, and the sounds of a unit move with it and are heard only while you can see it. In Fleet Operations 4 and Roots, sounds fade out completely at `maximumDistance3D` (#2534, #2537, #2558, #2627, #2640, #2755).
- **Set-up and menus:** one press of Escape always opens the in-game menu, and an armed command stays armed when you return. Selection lists show all their entries. The loading picture in Fleet Operations and Roots has its original size and place, with sky beside it in wide windows (#2624, #2625, #2630, #2639).
- **For modders, area weapons and effect objects:** in the Armada II games, `areacannon` and `areamissile` hit everyone in range, your own side included, unless `hitCondition` says otherwise. **Set `hitCondition = 2` to spare your side.** Effect objects (`u_ball_obj`) now fire their own area weapons, and in Fleet Operations and Roots also each `cannonimp` with `usePrimaryTarget = 0`. `damageValue` and `effectRadius` no longer do damage around an ultritium burst; the object's own weapon does (#2671, #2717, #2735, #2761).
- **For modders, weapon keys:** in the Armada II games, a gun whose ordnance sets `specialEnergyCost` needs and takes that energy, and a special that fires an ordnance costs what the ordnance says. In Fleet Operations and Roots, `validTargets` works on every weapon, `cannonimp` picks targets by `hitMode`, `hitInvalid`, `hitCloaked` and `autoTargetClosest`, `damageMode = 2` harms only shields, and weapons given by `extraWeapon` heal, fire and replace as they should (#2561, #2649, #2683, #2685, #2718, #2743, #2746, #2763).
- **For modders, other ODF keys:** in Fleet Operations and Roots, `clearsFog = 0` works on every object, `replacementMaintainOrders` hands on more kinds of order, and `warpIn` and `replacementFindOpenSpot` choose their places as the originals do. A replacement weapon in Fleet Operations 4 and Roots may name a class the tech tree does not list. `aiName` decides more of what an idle unit does, so check it if a repair ship or mine array stops acting on its own. The log names the file, line and key when a closing quote is missing (#2509, #2515, #2521, #2529, #2540, #2550, #2628, #2657, #2690, #2742, #2774).
- **Missions and maps:** in the Armada II games, protecting a ship, switching its systems and marking a team as computer-controlled work as in the originals, and freighters of computer sides choose what to mine by themselves. Units a script hides are no longer drawn, and mission objects have their race's colour. A map's start-location kinds must now be written in the exact letter case (#2522, #2526, #2542, #2543, #2549, #2650, #2667).

### Patch changes

- **Saves:** several cases are fixed in which a save did not load or lost something, for example a cloak that was just engaging, a special weapon given for a time, or a ship that was changing sides (#2699, #2726, #2731).
- **Speed:** matches with many ships, large groups or many ship sizes run more smoothly on large maps. Giving an order to hundreds of ships at once can still cause a short hitch (#2672, #2739, #2744, #2749, #2754, #2780, #2797).
- **Fixes:** the map editor keeps and shows the pitch and roll of objects. The sky no longer trails a scripted camera in matches started from the command line (#2631, #2727).
- **Documentation:** a new page, `docs/DIFFERENCES.md`, lists where STA64 deliberately plays differently from the original games, and why (#2564).

### Known issues

- In Roots, some effect objects that should replace themselves with the next one do nothing yet, among them ship arrival effects.
- Ships can still get stuck in dense crowds.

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
