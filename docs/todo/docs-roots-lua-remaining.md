# Roots mission Lua: the remaining calls made build-ready (#2121, part of #2028)

The Roots mission Lua calls that are not yet followed or ignored on purpose, outside batch R3 (#2097 and its part 2) and
batch R6 (script save data, waits for ADR 0010). Each line gives the rule STA64 should follow and its evidence grade.
Batches are build units; "new edit" marks a line that needs a new top-level simulation edit (tags are reserved in the
edit ledger before the batch starts). Lines say "add a test" unless a test on main already covers the rule.

## Batch B0: already followed (regrade only)

- [x] `Timer:hook(id, receiver, fn, arg)` passes the receiver first when it is truthy (`api/timer.rs`, test `timer::tests::hook_with_a_receiver_object_gets_it_first`). (#2028)
- [x] `Player:racePostLoad(race)` sets the seat's race without rebuilding the interface; nil does nothing (`api/player.rs`, test `loader_calls::race_post_load_sets_the_seat_race_and_nil_does_nothing`). (#2028)
- [x] `Order.SpecialWeaponNone`, `Order.MoveLow` and `Order.MoveHigh` set the autonomy level and then stop the unit (`api/entity_action.rs`, test `api::tests::autonomy_orders_set_the_level_then_stop`). The setup check for automatic special weapons stays open in `mission-script-commands.md`. (#2028)
- [x] `entity.accel` reads back what the script wrote and moves nothing (accepted interim; `api/roots_objects.rs`, test `loader_extras_2::accel_and_alpha_read_back_what_the_script_wrote_and_move_nothing`). (#2028)
- [x] `Race.instantActionSlot` reads the race ODF value, or minus one when absent (`api/race.rs`, test `loader_extras::race_fields_read_the_race_odf`; the absent case has no test yet, see L1). (#2028)

## Follow-ups

### Batch L1: loader rules on the Lua side (no new edit)

- [x] `EntityFinder:find(n)` with a number returns at most n matches; today the number is read as a player filter. Read from the loader source. Add a test. (#2028, L1)
- [x] Condition monitors follow the loader: repeated monitor ids make separate monitors, a non-nil condition table and a truthy hook table are passed first to their callbacks, a repeated hook id keeps the first hook silently, `unhook` answers whether it removed one, `hooks` is a table by id, and every `stop()` call runs the stop hooks. Read from the loader source. Add a test (and change the malformed-constructor test). (#2028, L1)
- [x] Entity handles of a unit the engine replaced follow its successor on Fleet Operations and Roots profiles, as the loader's shared reference does; entity hooks fire on the loader's update passes. Today only the hooks move. Read from the loader source and the executable, static. Add a test. (#2028, L1)
- [x] `entity.hooks` is a table by hook id. Bound on main, no test reads it: add a test. (#2028, L1)
- [x] `entity.name` of a craft answers its drawn display name (with the repeat suffix) until a script renames it; other classes but wormholes treat `name` as an unknown field. Today a craft reads "" and name finders miss it. Read from the loader source and the executable, static. Add a test. (#2028, L1)
- [ ] `entity.name` of a wormhole answers its own display name when no script has named it; today it answers a script-written name (saved, #2125) or empty. Where the engine takes a gate's display name from is not traced yet; read it from the executable, then from content or sim state. Add a test. (#2028, L1)
- [x] `entity:isType(Entity.Type.Craft)` follows the engine's craft classes by class label, planets, research pods, planet mining bases, mining stations and cargo ships included, and `Entity.Type.*` are the loader's numbers. Read from the executable and the loader, static. Add a test (the planet test that expects no craft fields changes). (#2028, L1)
- [x] `entity:isType(Entity.Type.Wormhole)` is true for wormhole gates by the engine's gate class label; today it is never true. Read from the executable and the loader, static. Add a test. (#2028, L1)
- [x] `Game.updateTime` also spaces entity hooks, event monitors and text input, delivering the events of the skipped ticks at the next pass. Read from the loader source. Add a test. (#2028, L1)
- [x] `Debug.commandLine` answers `mods/` on Roots, the same on every peer (the loader's `mods/<folder>/` names the player's own folder, which is not in the content digest), and script paths that start with it still resolve in STA64's mounted tree. Read from the loader source. Add a test. (#2028, L1)
- [x] `Race.instantActionSlot` of a race whose ODF has no slot answers minus one. Main follows it; add the absent case to the race fields test. Read from the loader source. (#2028, L1)
- [x] `Race.number` is the race's place in the races list counted from zero, and `Race.find(number)` returns that race. Main follows it; add a round-trip test. Read from the executable, static. (#2028, L1)
- [x] `Order.SpecialWeaponHigh` and `Order.MoveMedium` follow the same autonomy-then-stop rule in Roots (the Roots handler is the stock one). Bound on main; extend the autonomy order test with both. Read from the executable, static. (#2028, L1)
- [x] `Camera:center(path, index)` centres the camera on that path point, the loader's third form. Read from the loader source. Add a test. (#2028, L1)
- [x] `Camera.target = v` centres the camera on v, as the loader's property setter does. The getter keeps answering the last scripted centre: the live camera is per client and mission Lua stays deterministic (ruling Q9). Read from the loader source. Add a test. (#2028, L1)

### Batch L2: seats, orders and session values (no new edit; one AI hub request)

- [x] **High priority (determinism):** `player.slotType` answers the seat's lobby kind as the loader's number, the same on every peer (today it differs between clients) for human seats, the seats a lobby sets up and the seats a script made; a scripted mission's own computer seats answer an interim level (open line below); `player.isAI` is true only for an enabled AI seat, and setting it switches the seat's AI on or off together with its lobby kind. Read from the loader source and the executable, static. Add a test. (#2028, L2)
- [ ] `player.slotType` of a scripted mission's own computer seats: the kind the original gives them is not read; STA64 answers the normal computer level (interim; see `mission-roots-l2-seats.md`). (#2028, L2)
- [x] `giveOrder(Order.Go, nil)` gives no order and is counted, without a script error. Read from the executable, static. Add a test. (#2028, L2)
- [ ] `giveOrder(Order.Mine, nil)` leaves the node choice to the freighter; needs a mine order without a node (a change to the order's wire shape). Read from the executable, static. Add a test. (#2028, L2)
- [x] `player.maxOfficers = n` stores the integer as written, negative values included, and reads it back unchanged; the officer cap uses it as a non-negative value; NaN stays rejected. Behaviour-change row for the read-back. Read from the loader source. Add a test. (#2028, L2)
- [x] `Game.gameSpeed` answers the session speed in the original's setting units (speed factor divided by the profile's game-speed scaling, the default setting from the profile config) instead of the slowest setting. Roots reads both from `RTS_CFG.h` (`cfgDEFAULT_GAMESPEED`, `GAMESPEED_SCALING`), which the line below has STA64 read. Read from the loader source and the executable, static. Add a test. Done for the default setting only: the session speed does not reach scripts (open line below). (#2028, L2)
- [ ] `Game.gameSpeed` answers the session's speed setting once the session speed reaches mission Lua at a turn boundary and is recorded with the mission trace; until then only the profile's default setting reaches scripts (see `mission-roots-l2-seats.md`). (#2028, L2)
- [x] The Roots profile reads `cfgDEFAULT_GAMESPEED` (the default speed setting) and `GAMESPEED_SCALING` (the speed factor per setting) from `RTS_CFG.h`, with the compiled defaults where the file leaves a key out; other profiles keep the compiled defaults. Add `docs/data/cfg/rts_cfg.h/` entries for both. Read from the executable, static. Add a test. (#2028, L2)
- [ ] `Game.gameSpeed = n` waits for a session speed request from scripts (the speed is session state, not simulation state); values below one are ignored. Read from the loader source and the executable, static. (#2028, L2)
- [x] `Map.min` and `Map.max` answer the map corners with the match's combat floor and ceiling as y. Read from the executable, static. Add a test with distinct floor and ceiling. (#2028, L2)
- [x] Ignored on purpose: `entity.forward = v` ignores the vertical component. STA64 craft keep no pitch, and the original levels a pitched craft back by itself. Read from the executable, static. Add a test of the level write. (#2028, L2)
- [x] Ignored on purpose: `craft.shieldsValue = x` above the maximum fills the shields to the maximum; the loader writes the raw value. STA64 keeps shields within their maximum and no script use of an over-maximum write is known; behaviour-change row. Read from the loader source. Add a test of the clamp. (#2028, L2)
- [x] Ignored on purpose: `TextInput.text` answers "" and `TextInput.active` false. The line being typed and the open chat box are per-client state that lockstep mission Lua cannot read; finished lines reach scripts through `TextInput:hook`. Read from the executable, static. Add a test of the fixed answers. (#2028, L2)

### Batch S1: simulation read-backs, script replace and craft systems (two new edits)

- [ ] `entity.omega` reads back the unit's current turn rate as the setter writes it; the pitch and roll components are accepted and ignored (no pitch or roll in STA64; the original damps them back). Needs a view field. Read from the executable, static. Add a test. (#2028, S1)
- [ ] `wormhole.link` and `wormhole.expireOnClose` read the gate's partner and expiry switch from the simulation, not the value last written on this handle; an unpaired gate answers an invalid wormhole handle. Read from the loader source and the executable, static. Add a test. (#2028, S1)
- [ ] `player.useWormholes` reads the seat's wormhole-travel switch from the simulation; a computer seat whose AI flag the engine restores also gets travel switched on. Read from the loader source and the executable, static. Add a test. (#2028, S1)
- [ ] `entity.hide` reads the unit's hidden flag from the simulation, so a unit hidden by an Armada II call reads true too. Read from the loader source. Add a test. (#2028, S1)
- [ ] `wormhole.owner` and `wormhole.deleteOnTransport` read the gate's team and switch from the simulation, including values set by Armada II calls. Read from the loader source. Add a test. (#2028, S1)
- [ ] `wormhole.status` of a gate the simulation has not animated yet reads Closed, the sim's initial gate state, instead of Open. Derived from the simulation's gate model. Add a test. (#2028, S1)
- [ ] `Player:getAmountTraded` also tallies crew, dilithium and metal per seat pair (the build-ready rule in `mission-roots-loader-extras.md`). Add a test. (#2028, S1)
- [ ] `Race.repairStrength` defaults to one when the race ODF has no value (today zero). Read from the executable and the loader, static. Change the race fields test. (#2028, S1)
- [ ] Nebulae are found by `EntityFinder` and answer `isType(Entity.Type.Nebula)` as read-only handles over the map's nebula regions. Read from the loader source. Add a test. (#2028, S1)
- [ ] `UtritiumBall.owner` is the ship whose weapon made the ball (traced back through balls), nil for a ball no weapon made or when that ship is gone. Needs the firing ship on the ball's view row. Read from the executable and the loader, static. Add a test. (#2028, S1)
- [ ] New edit: `entity:replace(odf)` on Fleet Operations and Roots profiles uses the hook's replacement: the new craft takes the old one's place, owner, race, label and a replacement link, so other handles follow it with the replace callback; an unknown ODF keeps the old object and leaves the calling handle naming nothing. The same edit serves the Armada II `ReplaceObject` call on those profiles. Read from the executable and the hook, static. Add a test (the replace test that moves only one handle changes). (#2028, S1)
- [ ] New edit: `craft.systems.*.active` and `permanentDisable` are two separate flags; a system switched off by script comes back on the next step unless it is permanently disabled, under a timed disable, damaged or without hit points; `maxHitpoints = n` sets that system's maximum for this craft, used by health and the return to service. Read from the loader source and the executable, static. Add a test (the systems test changes). (#2028, S1)

### Batch P1: producers and build queues (no new top-level edit)

- [ ] `lastBuilt` is the unit the producer last finished, kept in the simulation and saved, builds before the script loaded included; nil before the first finish. Read from the executable, static (the Roots hook's own writers not read yet). Add a test with a save round trip. (#2028, P1)
- [ ] `buildObjectTime` is the current item's build time and 0 while nothing builds; `BuildQueue.timeRemaining` counts down from it and keeps its last value after the build ends. Read from the executable, static (a Roots build-speed scale on the countdown is not read yet). Add a test (idle, queued, building, finished). (#2028, P1)
- [ ] `rallyPoint` with none set reads the yard's geometry default (out along its flattened build direction by a multiple of its radius, kept on the map), recomputed on placement and owner change; a class with `alwaysRecomputeRallyPoint` recomputes it on every use, so a script write lasts until then; otherwise a write steers every later build. Read from the executable, static. Add a test. (#2028, P1)
- [ ] `BuildQueue:push(class)` appends while the queue is under the engine's cap, with none of the checks or charges of a player order (one new build-queue sub-edit for the unchecked push); evolvers accept it too, and what an evolver then does with a pushed class is still to be read. Read from the executable and the hook, static. Add a test. (#2028, P1)
- [ ] Ignored on purpose: after `BuildQueue:pop()` or `clear()` while a build runs, `items` lists the running item until it finishes, where the original drops it from the list at once; the outcome is the same. Read from the executable, static. Covered by `production::script_tests::pop_and_clear_keep_the_build_in_progress_and_refund_nothing`; add a test of the `items` read. (#2028, P1)
- [ ] Ignored on purpose: construction site `builder`, `buildClass` and the rig's `constructionObject` answer from the station being welded, which stands in for the separate site object of the original. Read from the executable, static. Covered by `producers::a_weld_links_the_rig_the_site_and_the_class_being_built`. (#2028, P1)

### Batch P2: docks, berth lines and repair (no new edit)

- [ ] `miningQueue` and `repairQueue` lines run from the dock node along the node's own forward axis in 3D, not flattened; `offset` is the node position after the step back, and `endOffset` keeps a departing craft's length until it leaves the list. Read from the executable, static. Change the queue vector test. (#2028, P2)
- [ ] `Queue.entries` lists the docked craft for the whole dock; a craft leaves the list on its next order once clear of the berth, or when it dies. Read from the executable, static. Add a test. (#2028, P2)
- [ ] `repairQueue` on a yard without repair berths answers nil. The original hands out an object whose members crash the game; behaviour-change row. Read from the loader source. Add a test. (#2028, P2)
- [ ] `transferRates` reads crew and officers from the class's own transfer-rate keys, like the other resources (today they read 0). Read from the executable and the loader, static. Add a test. (#2028, P2)
- [ ] `buildFreighter()`'s freighter joins the station's berth line and queues there, and gets the spawn-cloak step; its handle still resolves on the next update (kept). Read from the executable, static. Add a test. (#2028, P2)
- [ ] `dockingState` reads Exit for one update at the end of a visit and then 0, and the berth (`dockedShip`, `isShipDocked`, `dockedFerengi`) reads empty from then, while the trader still drives clear. Read from the executable, static. Add a test. (#2028, P2)
- [ ] Ignored on purpose: `repairTarget = craft` repairs without showing the repair weapon's shot; the shot needs shot handles, which mission Lua v1 does not have (#2124). Covered by `docks::a_repair_target_write_on_a_craft_is_a_one_shot_repair`. (#2028, P2)

### Batch H1: client presentation (two new edits, presentation sub-variants)

- [ ] New edit: `entity.scale` stores a per-entity scale that only drawing uses (model, selection marker, shield-hit shell), not collision, selection radius, sensors or weapons; classes that animate their own scale keep their animation (behaviour-change row); a replace starts unscaled; a dead handle answers the undefined vector. The value before any write is not read: unscaled interim. Read from the executable, static. Add a test. (#2028, H1)
- [ ] New edit: `player.color = Color(r, g, b)` sets the seat's team colour and its minimap colour as simulation state, and clients draw hulls, markers and the minimap from it; `player.color` reads it back. Read from the loader source. Add a test. (#2028, H1)
- [ ] `UI:addMessage(text, x, y, justify, colour, fade, seconds)` shows the text at that pixel position of the game view in the default font, not localised, until its time ends or it is faded or removed; it answers an id. Read from the loader source and the executable, static; whether the position scales with the resolution is not read. Add a test. (#2028, H1)
- [ ] `UI.teamText = s` shows one line in the HUD's team-text place until replaced, looked up in the string table first; an empty string hides it; the getter answers the last text set. The Armada II `SetTeamText` call uses the same consumer. Read from the executable, static. Add a test. (#2028, H1)
- [ ] `print` also shows its text as a line in the original's fixed list of script lines down the left of the screen; the lines stay until `clearPrint`, and a print past the last line clears them first. Read from the executable, static. Add a test. (#2028, H1)
- [ ] `TextInput.prompt` reads ""; setting it changes the chat prompt on a client whose chat box is open. Read from the executable, static. Add a test. (#2028, H1)
- [ ] Nebula spin weights (`deltaRoll`, `deltaYaw`, `deltaPitch`) set by script reach the renderer as a per-nebula spin; on other classes they are unknown fields. Read from the loader source and the executable, static. Add a test. (#2028, H1)
- [ ] `Map.loadStarfield(model, odf)` asks the client to load that background, and `Map_.Visibility` holds the three visibility constants while `Map.Visibility` stays nil as in the loader. Read from the executable and the loader, static. Add a test. (#2028, H1)

### Batch K1: class data (one new edit)

- [ ] New edit: `ProducerClass:setitem(i, class)` replaces the i-th build entry for every producer of that class, existing and later ones, from the next menu refresh, as a per-match class override (digest, saved); items already queued keep their class; an index out of range is counted and ignored. The same class-data edit carries `transferRates.<resource> = x`, which changes the rate for every station of the class. Read from the loader source and the executable, static. Add a test. (#2028, K1)

### Blocked

- [x] Shot handles (batch R5: `Ordnance`, `Explosion`, `Missile`, `Artillery`, `PhotonTorpedo` members, shot colours, `Ordnance.damage` and `DamageFlags`): ruled 2026-12-15, no shot handles in mission Lua v1 and read-only handles after alpha (#2124). The shot classes stay defined, every member reads nil and a write changes nothing, both counted; `OrdnanceDamage.DamageFlags.*` are bound with the loader's values (`api/shots.rs`, behaviour-change row in `mission-roots-l1-loader.md`). The read-only handles are tracked on #2124. (#2028, R5)
- [ ] `Map.getVisibility(pos, player)` waits for a simulation-side explored and visible grid (the fog package); until then it stays counted rather than answering a fixed value. Read from the executable, static. (#2028)
- [ ] `entity:addWeapon(name)` stays counted until the engine's add-weapon routine is read and a bench run shows the added weapon firing. Not read yet. (#2028)
