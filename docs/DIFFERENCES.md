# Differences from the originals

STA64 follows the original games, their bugs included. This page lists the
places where it knowingly plays, looks or sounds different, and somebody with a
say in it accepted that. If you know the originals well and something seems off,
look here first: a listed difference is meant to stay.

What this page is not:

- **Not the gap list.** What STA64 does not do yet, or does in an interim way,
  is in [docs/todo/](todo/) and in the notes of the key files
  ([docs/data/odf/](data/odf/), [docs/data/cfg/](data/cfg/)).
- **Not a change log.** What a pull request changed in STA64 itself is in
  [docs/behaviour-changes/](behaviour-changes/)
  ([what those records are](BEHAVIOUR_CHANGES.md)).
- **Not a list of extras.** Keys, formats and options that STA64 adds change
  nothing until a mod or a player uses them.

## Adding a row

- A row needs an acceptance: a decision in an accepted ADR, or a named decider
  and a date. Without one the difference is an open point and belongs in
  `docs/todo/<branch>.md`.
- Add it in the pull request that makes or accepts the difference, under the
  topic a player or modder would look under. Remove the TODO line it settles.
- If an ODF key or config entry is involved, say in its key file that the
  difference is accepted and point here. The key's status is `yes` when nothing
  else is left open.
- Write what a veteran of the originals would notice, in plain sentences. The
  content rules apply (AGENTS.md, "Research and game files"): key names are
  fine; stock names, values and counts are not.
- When STA64 is changed to follow the original after all, delete the row.

"Armada II family" means stock Armada II, Fleet Operations 3.x and 4 and Roots.
"All" adds Armada I. ADR numbers refer to [docs/adr/](adr/README.md).

## Movement and routes

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| Plans routes with its own search on a coarse map, without the size of the ship. Ships get planned into gaps they cannot pass. | All | Uses its own planner. It knows the ship's size, plans round a station's collision outline as well as its footprint, and takes a walled-in destination to the nearest place the ship can reach. | Fewer stuck ships. Copying the search would copy its defects. | ADR 0011 G11 (a station's collision outline: Cedric, 2026-12-20) |
| Pushes a ship off a station along the line between the two, with a share upwards (downwards for a ship lower than the station). Ships slide over and under stations, so a ring of stations holds nobody, inside or outside. | Armada II family (read from the executable, static), Armada I (measured on one flight over a base) | Pushes ships off stations sideways only. A ship that stations alone shut in, with no way out on the ground that the planner finds, flies out over or under them. A ship outside a closed ring stays outside, at the nearest place it can reach. | No ship may be shut in for good. That ships outside stay out is still an open difference. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| Steers a ship clear of obstacles by its full radius: the shield ellipsoid fitted to the model, plus `shieldPad`. | Armada II family | Plans and steers with a narrower body: three quarters of the model's bounding circle, without the pad. Ships take narrower gaps and may pass closer to stations, planets and asteroid fields. | We expect groups to take more detours and break up at gaps with the full radius (not measured). A group that stays together matters more. | ADR 0011 G11 |
| When one order goes to ships that stand in several bunches, each bunch gets its own place beside the ordered point. The distance between those places does not grow with the ships (read from the executable, static), so the places of large ships in two bunches can overlap, seen from above (how the ships end there was not measured). | Armada II family | Bunches whose ships would overlap at the goal are placed further apart, on the map and clear of obstacles and hazards. A bunch is moved at most 3.5 times the reach of the widest bunch (from its centre to the edge of its outermost place) from the ordered point; with no room there it keeps its place. | Large ships whose places overlap hold each other off, and in STA64 some then never finish the move. | Coordinator, 2026-12-25; Cedric leaves movement details to the coordinator |
| Spaces a formation by its largest member's full radius: the shield ellipsoid fitted to the model, plus `shieldPad` (read from the executable, static). | Armada II family | Spaces it by the largest member's model circle seen from above, without the pad. Most groups fly a little closer together, groups led by very large ships often a little wider. | With the original's radius our group moves came apart more often in Fleet Operations 4, and a few more orders ended in groups of up to nine ships. Staying together matters more than exact spacing. | Coordinator, 2026-12-25 |
| Two craft touch when their shield ellipsoids, fitted to the model and grown by `shieldPad`, meet on the line between their middles (read from the executable, static). | Armada II family | Every craft is a sphere of its model's radius, without the pad. Long ships keep more distance side by side and less nose to nose. | With the original's shape, more very large ships got stuck at crowds parked in a gap about their own size. Stock Armada II decides this, where it was clearly worse. Fleet Operations 4 was mixed, and in Roots our sample showed no difference. No ship getting stuck matters more than exact spacing. | Coordinator, 2026-12-25 |
| A guard whose ward was swapped for another ship goes on with the new one, but only if its order named the first ship of the line. A guard ordered onto a ship that had already been swapped once stops at the next swap (`replacementRegisterAsNew = 0`; read from the hooks, static). | Fleet Operations 3.x and 4, Roots | The guard follows every swap that goes on under the old log entry, whichever ship of the line its order named. An order that names a ship already swapped takes its place beside the new one; the original stores no offset then. | A guard that stops for no visible reason helps nobody, and the guards of a ship that is promoted already go on with it. | Coordinator, 2026-12-25; Cedric leaves movement details to the coordinator |
| A group's leader plans without regard to size. | All | The leader plans a route that the group's largest ship can fly; in Armada I only in a formation move. | No large ship is led into a gap it cannot pass. | ADR 0011 G5 |
| A ship whose place in the formation runs into an asteroid field, a station or a planet is left to its steering. It can be held there or pass on the other side. | All | In a formation move such ships file through behind the leader and take their places again afterwards. In a group move (not in Armada I), such ships fly past the obstacle in single file on the leader's track and then return to their own lines. A ship close behind another slows there, but never below a fifth of the slower one's speed. One that stands without getting on for 10 s, or crawls for 20 s, leaves the file and plans its own way. Ships on a warp move order are not slowed for this, and a move queued behind another is not covered. In Armada I, points that would put a ship into an obstacle are left out, and it plans its own way past. | A group that stays together matters more than each ship's own way. | ADR 0011 G5 (formation move: Cedric, 2026-12-20; group move and its details: coordinator, 2026-12-25) |
| A group member whose place leads through a dangerous nebula can graze its edge. | All (measured on Armada I only) | Points on the way that lie in such a nebula are left out, or the ship plans round it. A destination inside it is still flown to. | No member is damaged on the way. | ADR 0011 G5 |
| No fallback was found for a ship that cannot reach its place in the formation. | Armada I | The ship plans its own way to its place, as in the Armada II family. | It would be left behind. | ADR 0011 G6 |
| A ship following in formation at warp is paced by the group's warp speed alone. | Armada II family | In groups the player or the computer player orders, it is also paced by how far ahead of its place it is. Fleets of a mission script follow the original. | Keeps the group together. | ADR 0011 G13 (Cedric, 2026-12-15) |
| A nebula costs the planner what its `pathing_cost` says. | All | Routes are costed by the time they take. A nebula that only slows a ship, or only switches things off while it is inside, costs the time it adds. One that leaves damage or kills crew is avoided unless the destination is inside or there is no way round. `pathing_cost` still counts where it blocks, and where a class has no known effects. `pathingCostAuthoritative = 1` in the nebula's ODF brings the declared cost back. | A ship goes where it is sent in the most straightforward way. | ADR 0011 G15 (Cedric, 2026-12-21) |
| The planner does not care whether a ship is cloaked. | All | A cloaked or cloaking ship plans round nebulae that would decloak it, unless its destination is inside or there is no other way. Its group goes with it. | A cloaked ship should not lose its cloak on a route it chose itself. | ADR 0011 G15 (Cedric, 2026-12-21) |
| Routes keep going round a nebula after it was removed. | All | Routes ignore it as soon as its effect is gone. Where a moved nebula leaves its effect behind unseen, routes still go round that place. | Ships should not avoid something that is not there. | ADR 0011 G15 (Cedric, 2026-12-20) |
| The track of a moving asteroid belt costs the planner `ASTEROID_BELT_PATHING_COST`. | Armada I | The track costs nothing unless that entry makes it impassable. Ships judge the moving fields where they are, pass behind them or wait. | The track is only dangerous where a field is. | ADR 0011 G15 (Cedric, 2026-12-20) |
| A move order to a point inside the ship's turning circle stays open, with the ship stopped beside the point. | Armada I | The order ends. | Only a mod with a very small `tooCloseToTurn` can show it. | Cedric, 2026-12-24 |
| Ships that come out of a wormhole one after the other, with no free place in front of it, all stop on the same point, one above the other. | Armada II family | Each after the first takes the place round the exit that is furthest from the other ships. | No two ships may stop on one spot. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| A ship at rest close to the last point of a route (within its `tooCloseToTurn`) ignores the order: it ends at once. Measured on Roots with moves along several points; the same code in stock Armada II (read from the executable, static), Fleet Operations derived. | Armada II family | The ship flies the route. | A player who lays waypoints wants them flown, and a ship that ignores them looks stuck. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| Several ships ordered to a point right beside a wormhole, instead of onto the wormhole itself, fly there in formation; only an order onto the wormhole goes to each ship on its own. | All (read from the executables, static) | A point that close counts as the wormhole: every ship flies to it on its own and goes in. | A move order carries only the point; the ships are meant to go through either way. | ADR 0011 G1 |
| A ship that follows its group's leader through a wormhole takes up its leader again on the far side. | Armada II (read from the executable, static; whether a whole group flies on together was not measured) | A group ordered to a goal beyond a wormhole does not travel together after it: each ship flies on to the goal on its own. | Forming up again put ships on top of each other at the goal; it is not worth a mechanism of its own for the few ships a player sends at once. | Cedric, 2026-12-25 |
| Plans a ship's route again whenever it has gained no ground for a while, as often as that happens (stock Armada II, read from the executable, static). | Armada II | At most twice per order, each time round the place where the ship is held up. Without headway after that, the order ends. A builder on its way to a site gives the station up the same way and gets back what was paid. | A ship that cannot get through stops trying, instead of standing under its order without end. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| Moves the goal of a ship off a craft parked on it. No rule was found for a goal that is still taken after that (not measured). | Armada II family | The goal is moved the same way. A ship that has made no real headway for five seconds has arrived when it touches the craft on its goal, or another parked one within three of its own lengths of the goal. | The ship is as near as it can get. Otherwise it would press against the parked craft until its order is dropped. | Coordinator, 2026-12-25; Cedric leaves movement details to the coordinator |
| A ship at rest is not moved by one that flies into it; the flying one is pushed over, under or round it (measured). What happens to a ship wedged among several is not known. | Armada II family | The same, until the flying ship has made no real headway for five seconds. Then the push is shared, and it shoulders the ships at rest aside until it gets on. A ship that still moves gives way to it. | It would otherwise press against them until its order is dropped. No ship should be stuck for good. | Coordinator, 2026-12-26; Cedric leaves movement details to the coordinator |
| Slows a ship that follows in formation when it has no farther to go to its place at the point its leader steers for than the leader has to that point, or is already close to its place (read from the executable, static). | Armada II family | Slows it by how far it is ahead of its place, measured along the leader's heading. Ships behind a leader that flies with another side ahead can be much slower than in the original. | With the original's rule more ships lost their orders in our group moves, and large ships did worse. | Coordinator, 2026-12-25; Cedric leaves movement details to the coordinator |

## Combat, specials and sight

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| Works in floating point; the order in which things happen follows its internal lists. | All | Works in fixed point at a fixed tick rate, goes through objects in order of age and draws from one seeded random stream. Results can differ in the last digit, by a tick, or in who wins a tie. | Network play, replays and saves need the same result on every machine. | ADR 0002 |
| Decides what a side sees by map square. | All | Decides it point by point, for the rules and for the drawn fog. The edge of sight can differ by up to one square. | Finer than the original, and what is drawn matches what counts. | Cedric, 2026-12-24 |
| A ship whose attack has lost its target keeps after the next enemy for as long as that one is in reach, also when it cannot get at it (measured in stock Armada II for an enemy behind obstacles). | Armada II family | The attack ends when the ship gets no nearer to that enemy for a minute, and so does one on an enemy the idle ship picked itself; an enemy that gets away starts the minute again, three times at most. The ship then does not pick that enemy itself until its guns reach it, the enemy moves farther off its place than they reach or hits the ship, or the ship gets another order. An enemy that keeps hitting the ship from a place the ship cannot get at, or moves about there by more than that, is tried again each time. An attack ordered on that very enemy goes on. What the originals do after giving up is unknown: they were not seen to give up. | No ship presses on of its own accord, without a break, against an obstacle or after an enemy as fast as itself. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| When several units have equal shields, the automatic pick of the unit with the most shields takes the first one its map scan meets. | Armada II family | Takes the oldest unit. | A tie; the scan order is not worth copying. | Cedric, 2026-12-24 |
| The explosion ring of an artillery round carries the team that fired it, so a ship hit after the shooter is gone still knows whether an enemy hit it. | Armada II family | The ship does not note such a hit: on yellow alert it does not start to fire because of it, and its player does not hear the under-attack line. The fleets of a computer player or a mission, and a computer player's point defence, take any such ring for an enemy's. | It would need the team in every save, for a shooter that died within the ring's short life. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| Spends a special weapon's energy before it looks for a firing point, and keeps it when no point is usable. | Armada II family | Looks for the firing point first. Without one nothing is spent. | No shipped data is known to reach it. | Cedric, 2026-12-24 |
| A transwarp drive launched at a unit that is gone before the jump falls back to the weapon's target. | Fleet Operations, Roots | The ship stays where it is. | No shipped launcher fires the drive at a unit. | Cedric, 2026-12-24 |
| A craft under several sensor scramblers, or several weapon enhancers (`affectorType` 2 and 1), keeps the effect of the one that reached it first, even after that one has left, for as long as another still reaches it (read from the executables, static). | Armada II family | Counts the one switched on first among those that reach the craft now. | It takes two sources of different strength over one craft, such as allied players of different races. An exact copy costs saved state for each craft. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| How far down a weapon aura's `rangeFactor` may go was not read. | Armada II family | Uses a lower bound of its own, the mirror of the upper one. | A mod would need a very large negative factor to notice. | Cedric, 2026-12-24 |
| A unit replaced by another hands on a record of which sides have seen it. | Fleet Operations, Roots | Does not; sight is worked out afresh every tick. | Nothing in STA64 reads such a record. | Cedric, 2026-12-24 |

## Economy and construction

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| A speed boost with `speedModifier = -0` stalls the builds of the producer that carries it. | Roots | Reads minus zero as zero: no stall. | A slip in mod data; STA64's numbers have no minus zero. | Cedric, 2026-12-24 |
| Reads `freighterSize` as a whole number of any size. On a `footprintAligned` station its lowest byte decides whether the site snaps to the corner or the centre of a grid square. | Roots | Cuts off fractions and bounds the value, so a value far out of range can choose the other place. | Only an absurd value shows it. | Cedric, 2026-12-24 |
| A missile reflector with `reflectionRatio = 0` also repeats finished builds of a producer whose race pays on queueing (without charge), of a construction rig and of an evolving unit. | Roots | Repeats only for producers that pay when the build starts. | No Roots data reaches the other cases. | Cedric, 2026-12-24 |
| A mining station whose weapon has no `lifeSpan` adds up its endless shots from the moment the station is finished. | Armada II family | Counts them from the start of the match, up to a limit. | No shipped station lacks the key. | Cedric, 2026-12-24 |
| A cargo ship with an `m_maxResource` of zero or less makes empty runs. | Armada II family | Treats it as a ship that does not trade. | No shipped data does this. | Cedric, 2026-12-24 |

## Computer players

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| A computer ship too damaged or too short of crew (`retreatStrength`, `crewRetreatRatio`), with no yard to go to, flies to a free spot at its base. By the code it then keeps moving from one free spot to the next, and ships that search at the same moment fly to the same spot (read, not measured). | Fleet Operations, Roots | Each ship gets a spot of its own and stays there until its side's base moves or it is sent elsewhere. A ship looks for a spot once a second. One that is stopped on its way tries again as long as each flight brings it nearer, then stays where it is. | Ships that keep changing places for no reason would look like a fault. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| A freighter reaches its place in front of a dock also when another station stands there: ships slide over stations (Armada II family: read from the executable, static; Armada I: not measured). | All | It stops at that station, on whichever side it meets it, and waits its turn there; the guided last leg then takes it to the dock. | Ships go round stations in STA64, so nobody could reach such a spot. | Coordinator, 2026-12-25, on Cedric's standing go of 2026-12-24 for reversible choices |
| A loaded freighter circles its moon until its dock lies on the outer side, also past a station on the circle: ships slide over stations (Armada II family; read from the executable, static). | All with a mining beam | With a station on the rest of the circle it leaves at once and flies to its dock on the planned way. | Ships go round stations in STA64, so the freighter would stand at that station for ever. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| A freighter waiting for its turn at a moon circles a little outside the working circle, also past a station: ships slide over stations (Armada II family; read from the executable, static). | All with a mining beam | With a station over the next point of the circle it flies nearer to the moon, waits where it can start to work and takes its turn there. | Ships go round stations in STA64, so the freighter would stand beside that station while the others took every turn. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| Craft are kept apart by their shield ellipsoids, `shieldPad` included (Armada II family; read from the executable, static). | All with a craft that turns into its station | Craft are kept apart by their whole circles; one that turns into its station is not held off by other craft close to its site, and stands fast while it turns. A site whose middle its size keeps it out of is refused. | A site is free by the class radius. With the circles alone the craft could hang before its site for ever. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| Scores a temporal weapon that is aimed at points but lacks `AItargetLocation` against units, and casts it at the unit it picked. | Armada II family | The computer player does not cast it. | No data combines the two. | Cedric, 2026-12-24 |
| Without a positive `collisionRadius`, tests one byte of the model's own radius to decide whether a ship may join a computer player's fleets. | Roots | Lets every such ship join. | STA64's radius is not the same to the last bit, so the test would be chance. | Cedric, 2026-12-24 |
| A computer player's first stance is whatever was in memory. | Armada II family | Starts without a stance, so the first step always loads one. | Garbage cannot be copied. | Cedric, 2026-12-24 |
| Asked about a place outside the computer player's map grid, reads memory past the grid's end. | Armada II family | Answers "empty". | Garbage cannot be copied. | Cedric, 2026-12-24 |
| Rounds a goal's priority after each term of the sum. | Armada II family | Adds the terms without that rounding. Two nearly equal goals may swap. | The effect is one step of priority at most. | Cedric, 2026-12-24 |

## Drawing

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| Works out a nebula's light on a hull at the corners of the model and blends between them. | All | Works it out for every pixel: slightly smoother on simple models. | Finer than the original. | Cedric, 2026-12-24 |
| Works out the ripple of a cloaking ship at the corners of the model. | Armada II family | Works it out for every pixel. | Finer than the original. | Cedric, 2026-12-24 |
| Works out the light on a hull at the corners of the model and blends between them. | All | Works it out for every pixel: smoother on simple models. | Finer than the original. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| Draws a model that has levels of detail coarser when it is farther away or small on screen, and at a low detail setting. The Armada II family draws a building site from its coarsest level. | All | Always draws the finest level. | It never looks worse than the original, and today's graphics cards do not need the coarser levels. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| The "Team Colors" setting changes a model's textures (`_ntc`) only when the game next reads the model. | Fleet Operations 4, Roots | All models change at once. | A player sees what the setting does. | Coordinator, 2026-12-26, on Cedric's standing go of 2026-12-24 for reversible choices |
| The axis a resource rock turns about, and the direction a planet turns in, are drawn at random. | Armada II family (Armada I's draw was not read) | Each object has an axis and a direction of its own that never change and are the same for every player, in every game. | Every player, and a loaded game, sees the same picture. | Cedric, 2026-12-24 |
| The colour of the light on ships a weapon enhancer reaches is fixed by the first such ship it draws, until the game is closed. | Armada II family | Fixed by the first such ship the player's side can see, until the game is closed. | Only a mix of enhancers with different `cycleColor` keys can show it. | Cedric, 2026-12-24 |

## Sound

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| A fusing weapon's `offSound` plays only when a fusion is completed. | Armada II family | It also plays when a mission script replaces one of the fusing ships with the fused ship. | STA64 cannot tell the two apart; only a script can cause it. | Cedric, 2026-12-24 |

## Menus and HUD

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| A player who picks a random side gets the HUD and button sounds of one fixed race. | Armada II family | The player gets the HUD and button sounds of the race that was drawn. | The wrong race's HUD would look like a bug. | Cedric, 2026-12-24 |
| Stretches the HUD across a window that is wider or narrower than its layout. | All | Scales the HUD evenly, centres it and fills the rest of the window with the 3D view. The graphics options can bring the stretched HUD back. | Nobody drew the panels to be seen stretched. | Cedric, 2026-11-14 (ADR 0008 H1 to H3; the ADR itself is still proposed) |
| Has a "Team Colors" setting, off by default, but hides its check box, so a player can turn it on only by editing a file. | Fleet Operations 4 | Shows the check box on the graphics page, as Roots does. It is off by default, as in the original. | Players who want to see team colours on ships can find the option. | Cedric, 2026-12-24 |
| The blinking of icons in the effect bar starts counting when the display is built. | Fleet Operations, Roots | Counts from the start of the match, so the icons blink at the same pace but not at the same moment. | Not visible without a side-by-side comparison. | Cedric, 2026-12-24 |
| A special weapon for which neither its own ODF nor a file it includes sets `buttonBorder` gets a border picked by whatever was in memory. | Armada I | Draws no border. | Garbage cannot be copied. | Cedric, 2026-12-24 |

## Multiplayer and saved games

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| When two players' games drift apart, the match goes on at their own risk. | Armada II | The match pauses, the host's state is sent to the player who drifted, every player is told, and play goes on. | Nobody plays on in a different game. | ADR 0005 N2, N3 |
| A loaded mission starts from what the game and its script wrote into the save. | All | A mission save is replayed from the start without drawing until the saved moment, and refused if anything differs. | The script comes back exactly as it was and needs no save code. | Cedric, 2026-11-27 (ADR 0010 V4; the ADR itself is still proposed) |

## Mission scripts

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| `Camera:project` answers where a point is on the local player's screen. | Roots | Always answers the zero vector, the original's answer when there is no camera. | A script runs on every machine and in replays, so nothing that differs per player may reach it. | Cedric, 2026-12-15 |
| `MonitorInputControls` and `GetInputControlPointer` pass the local player's controls to a script. | Armada II family | The callback is never called and every control reads 0. | As above. | Cedric, 2026-12-15 |
| `station:buildFreighter()` hands over the new freighter at once. | Roots | The freighter can be used from the script's next update. | New objects enter the game between updates, as with every other script call that creates one. | Cedric, 2026-12-24 |
| Missions are program libraries that may do anything on the player's machine. | Armada I, Armada II | A mission script gets a fixed set of Lua libraries, without file or system access, and limits on memory and work. | A downloaded mission must not be able to harm the player's machine. | ADR 0004 D13 |

## Mod data and loading

| The original | Games | STA64 | Why | Accepted |
|---|---|---|---|---|
| Loads the code a mod brings: changed executables, hooks, `.asi` files. | Armada II family | Never runs it. What mods need from it is rebuilt as rules of STA64. | Safety, and the code fits only the original program. | ADR 0004 D2 |
| Compares a checksum of the players' models, among other things, before a match. | Armada II, Roots | Compares the rules that come out of the files, collision shapes included. Players may differ in textures, sounds and models of the same shape. | Art should not keep players apart; rules must. | ADR 0004 D10 |
| Stops loading when `requiredAlliedRace` names a race that does not exist. | Fleet Operations 3.x | Warns and drops the requirement. | One slip should not take the whole mod down. | Cedric, 2026-12-24 |
| Matches race names letter case included, and gives a race file without a `name` a placeholder race. | All | Ignores letter case and skips the nameless race, with a warning. | No shipped data depends on it. | Cedric, 2026-12-24 |
| Misreads the rest of a malformed `Input.map`: a closing brace must stand at the start of its line, and the lines of a broken block count as new blocks. | Armada II family | Accepts an indented brace and skips a broken block with a warning. | No valid map reads differently. | Cedric, 2026-12-24 |
