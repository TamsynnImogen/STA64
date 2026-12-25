# ADR 0011: Group movement: formations, pace and one route per group

- **Status:** accepted
- **Date:** 2026-11-27
- **Deciders:** Cedric stated the guidelines in "Context" on 2026-11-27 and
  approves G1 to G14 (G15 added by amendment, see there). G3 and G12 read existing game and mod data under
  [ADR 0004](0004-modding-v1.md) D1, D9 and D10 and add no mod-facing file or
  key; if they are read as modding decisions, Tammy approves them too.
  Accepted when the approvers approve the PR that merges this file; not
  binding before. The file was merged in #1278 without an approving review;
  Cedric accepted G1 to G14 on 2026-11-27, recorded by the PR that set this
  status. If G3 and G12 are read as modding decisions, Tammy's approval of
  that PR confirms them.
- **Relates to:** [ADR 0002](0002-deterministic-simulation.md);
  [ADR 0003](0003-clean-room-content-policy.md); [ADR 0004](0004-modding-v1.md)
  D1, D2, D5, D9, D10; WORKPLAN SIM-02, SIM-15, SIM-21, SIM-23, SIM-32,
  SIM-50, SIM-67, UI-02, UI-13 and the packages added with this ADR: CON-59,
  SIM-76 to SIM-80, UI-54, TOOL-26, TOOL-27

## Context

Guidelines (Cedric, 2026-11-27):

- Movement feels like the original base game being played.
- Improvements are taken where they are guaranteed, that is, where no player
  of the originals loses behaviour they rely on.
- A group staying together outranks each ship's own best route: single ships
  get destroyed, groups do the destroying.
- Formations fly as in each original base game, not as in one of them.

The defect, seen in play (Cedric): a STA64 group ordered past an obstacle
splits, its ships taking different sides; he has not seen Armada II do this.
Read from the code, not yet seen in play: nothing gives a STA64 group a common
speed, so a group of mixed ships strings out, where the originals hold the
leader to a pace (G7; static, not measured).

What STA64 does today:

- SIM-02 has three hard-coded formation kinds (line, column, wedge) at a fixed
  spacing of 60. A plain group move sends every ship to the same point. Slots
  are laid out about the destination when the order is given, so a formation
  exists on arrival only, not during the trip.
- SIM-23 plans per ship: a cost-to-go field from each ship's own goal cell, on
  a grid per body radius, re-derived every tick. Ships of one group have
  different goals, positions and radii and so choose routes independently.
- Nothing couples the ships: no leader, no following, no common speed.
- No formation file and none of the keys named below is read.

What the originals do. Nothing here is measured yet; G14 says how that is
handled.

- **Armada II** (read from the executable, static): every move order to more
  than one craft is a formation move internally. Nearby craft form a cluster
  with a leader and one slot each. Only the leader plans a route. Followers
  either hold their slot relative to the leader for the whole trip or fly the
  leader's route shifted by their slot offset, depending on a move mode whose
  default is `cfgDEFAULT_TO_FORMATION_MOVE`. The leader is held to the slowest
  member's speed. The search is an A\* over quadtree cells per craft, without
  the mover's size.
- **Fleet Operations 3.2.7 and Roots** (read from the executables, static;
  partly inferred): the same engine code for clusters, slots, steering and
  pace, with their own formation files and key values, and patches that
  change what happens when a leader is lost and, in Roots, the formation
  scale and the end of a move.
- **Armada I** (read from the executable, static, without symbols; partly
  inferred): a simpler system. A square grid replaces the formation kinds,
  the slowest craft leads, offsets are not rotated, and the same two move
  modes exist under `DEFAULT_TO_FORMATION_MOVE`.
- The formation definitions of the Armada II family are data
  (`AI/formations/*.frm`), as are `FORMATION_SPACING`,
  `FORMATION_LEADER_SLOWDOWN` and the default-move key (`RTS_CFG.h`). Evidence:
  read from data.

## Decision

### The group

**G1. A move order to more than one craft creates groups in the simulation.**
A group records its members, its leader, its formation, each member's slot
offset, the destination, the move mode (G4), its pace speeds (G7) and, in a
group move, the stretches it flies in file past a solid (G5). Each craft's
points in a file are kept beside the group, as it may outlive it. It is
simulation state: in snapshots and in the digest (ADR 0002). Craft are
clustered as the originals do: a craft joins the nearest cluster whose centre
is within 1200 and which has the same formation, otherwise it starts one.
Clusters of one order get destinations side by side, shifted by
`FORMATION_SPACING` × ceil(√n) across the mean bearing from the craft to the
target. A craft ordered alone gets no group. Evidence: read from the
executable, static; 1200 is a constant of the executable, not a config key.

**G2. The leader is a real craft.**
There is no virtual anchor point. Armada II family: the leader is the craft in
the slot with the lowest rank. Armada I: the slowest member of the cluster
(inferred; interim until measured).

**G3. Formations come from the content, per game.**

- *Armada II family.* The install's or mod's `AI/formations/*.frm` files are
  read at run time through the content layer (never committed, ADR 0003),
  together with the formations the game builds in code from
  `FORMATION_SPACING`. Slots are taken in file order; each goes to the nearest
  unassigned craft whose `shipType` letter comes first in the slot's priority
  list. Offsets are scaled by the largest member radius over the file's
  `m_shipRadius` (the radius is SIM-32's). The layout is centred on the
  cluster's centroid and faces the mean of the members' headings. Evidence:
  read from data (format, keys) and from the executable, static (assignment,
  scale, facing).
- *Roots* takes its scale from another per-class value that is not
  identified. Interim: the Armada II rule.
- *Armada I.* A square grid of ceil(√n) cells a side, `FORMATION_SPACING`
  apart, aligned to the map axes; each cell goes to the nearest remaining
  craft. There are no formation kinds. Evidence: read from the executable,
  static.
- SIM-02's three hard-coded kinds remain only as the fallback for content
  that has no formation data (`fake::db()`, a mod that ships none).
- A formation format of STA64's own, for mods, is not decided here and stays
  open.

**G4. Two move modes, as the originals offer the player.**

- *Formation move:* followers hold their slot relative to the leader for the
  whole trip.
- *Group move:* followers fly the leader's route shifted by their slot
  offset, each at its own speed except in file past a solid (G5).

The default is the content's `cfgDEFAULT_TO_FORMATION_MOVE`
(`DEFAULT_TO_FORMATION_MOVE` in Armada I): 1 in stock Armada II and Roots, 0
in Armada I and Fleet Operations 3.2.7 (read from data). The originals'
modifier key gives the other mode. `Order::Move` carries the mode (a change to
seam S2).

Who chooses, and how:

- *The player, per order:* the modifier key.
- *A mod, for its default:* that one key in its own `RTS_CFG.h`, as in the
  originals. Nothing else is needed: no code and no further file (ADR 0004
  D9: rules come from the legacy files; v1 has no other rules file). If
  ADR 0004 later gives mods a rules format of STA64's own, the default move
  mode is one of its values.

### The route

**G5. One route per group: only the leader plans.**
The leader plans with SIM-23's planner (as G15 amends its costs), on the grid of the largest
body radius in the group, so the route is one every member can fly. That grid
choice is STA64's; the originals plan without the mover's size.

- *Formation move.* A follower steers at the leader's aim point plus its slot
  offset rotated by the formation heading (G8), pushed off solids by SIM-21.
  When the leader has no move order it steers at the leader's position plus
  the offset.
- *Group move.* When the order is given the leader's route is taken as a list
  of points. A follower's route is those points, each shifted by its offset
  rotated into that leg's direction; the follower's own planning only
  connects consecutive points.

In both modes every member passes an obstacle on the leader's side. This is
what removes the split.

Hazard nebulae (amended for #1543). The leader's route keeps out of the area
the planner draws round a hazard nebula, but a member's offset can put its
points inside it. Then:

- *Group move.* A shifted point on the way (not the last one) that lies in
  that area, while the leader's matching point is not in the nebula, is left
  out. The follower's own planning then goes round the nebula.
- *Formation move.* While the leader flies a planner's aim point, a slot point
  in that area falls back to the aim point. A follower whose leg to its slot
  point crosses a hazard nebula the slot is not in plans that leg itself.
- *The destination.* A slot at the destination is never moved, so a member
  whose slot lies in a nebula flies in.

Measured on stock Armada I's group move: the outer column passing a hazard
nebula at most grazes its edge, no follower plans a way of its own, and a
destination slot in a nebula is flown to and held. Keeping the points on the way
out is STA64's own, so that no member flies through. The formation move near a
nebula is not measured. The leader's own route stays as SIM-23 has it:
re-derived each tick from the cost field and not stored, so a station built
across the way is planned round at once.

Solids (amended; approved by Cedric, 2026-12-20). The leader's route is one
its largest member can fly, but a member's offset can put its body into a
solid the leader passes beside: an asteroid field, a station or a planet at
the side of a narrow gap. Then the member follows the leader's track past
the solid, in both modes:

- *Formation move.* While the leader has a move order, a follower whose slot
  beside the leader, carried a short way along the leader's leg, or whose way
  back to that slot comes within its body radius of a solid (the shape
  collision pushes it off: a station's shield outline where it has one)
  steers at a point
  on the leader's leg a little ahead of itself. Left to the leader are only
  its own berth and a solid it is inside (the station it is leaving); a
  solid the leader merely passes close to still counts. The follower is
  paced to its place in the file, on the leader's leg at its slot's
  distance: behind the leader, or ahead of it for a slot ahead of the
  leader. Level with or ahead of that place it is held to the leader's
  current speed times G7's factor; behind it, it is not capped. This pace
  replaces the follower's own for that tick in every profile, in Armada I in
  place of the follower cap of G7's Armada I rule. So the members file
  through behind the leader. A follower whose leg to its point crosses a
  solid plans the leg itself, as for a hazard nebula, so it reaches the
  leader's track instead of being held at the solid. Nothing is stored; the
  rule is judged each tick, and the follower returns to its slot as soon as
  the lane and its way back are clear.
- *Group move: points.* A shifted point on the way (not the last one) within
  a member's body radius of a solid that the leader's matching point is clear
  of is left out, as one in a hazard nebula is.
- *Group move: file* (amended, movement/group-follows-track; accepted by
  merging). Where a follower's shifted leg meets a solid that the leader's leg
  is clear of, the follower files past it on the leader's track, because its
  own planning from beside the track would take it round the outside and split
  the group. When the order is given it gets points on the track before, beside
  and after the solid, placed by slot so that no two members share one; its
  shifted route resumes after the solid; a shifted point between two such
  stretches is left out, so it stays on the track from one to the next. The
  file starts just far enough before the solid for every member to fall in
  behind the next. It ends where
  the solid ends. In it, a craft with another less than a file gap (two of the
  largest craft's radii) ahead of it slows, because two craft side by side do
  not fit. It never slows below a fifth of the cruise speed of the slower of
  the two. The craft behind gives way, so none waits for one behind it, and
  never for one that is dead, disabled, captured or under another order.
  Not getting stuck comes before keeping the group together. No craft waits
  for one that has come to a stand (under a tenth of the top speed of the
  group's slowest craft; a held craft keeps at least twice that). A craft that
  stands without progress for 10 s leaves the file and plans its own way to the
  point after it. One that still moves without getting on leaves it after 20 s,
  when the stuck-order watch replans it. Both hold as long as a craft has
  points in the file, also when it has become the leader or its group has
  dissolved. Being held does not excuse a craft from the watch, but the watch
  measures its progress by the speed it is held to, so a slow craft is not
  taken out of a file that works. A craft that finds no other way ends its
  order as any other stuck craft does.
  Craft on a warp move order are not held. A move queued behind another gets
  no file: it has no shared route, each craft plans its own legs. The file is
  fixed when the order is given: round a station built later each craft plans
  its own way.
  Where no solid stands in a follower's way there is no file. The leader plans
  for the group's largest member in this mode too (the first sentence of G5).
- *The destination.* As for nebulae, a slot at the destination is not moved:
  a member whose destination slot touches a solid flies to it as before.

The rule applies in every profile, the native one included: it is a
guaranteed improvement (no player of the originals relies on followers being
held against a solid) and keeps the group together, which the guidelines
rank above each member's own best route. The leader's clearance is not
widened to the formation's width (open question 4). The originals plan
without the mover's size and leave followers to their steering (read from
the executables, static); the rule is STA64's own and not measured (G14).

**G15. Routes are costed by time; a nebula's danger by lasting damage.**
*Amendment (fix/path-time-cost; the intent approved by Cedric on 2026-12-21, the
wording on the PR).* "When I order a ship somewhere, it goes there in the most
straightforward manner." The planner's grid and its straightening weigh the time
a route takes, not its length or a cost written for the original's planner. In
every profile, by default:

- *Time.* A cell costs open space times the craft's cruise speed outside over
  the speed it flies inside: a nebula's slowdown as each profile applies it
  (Armada I's `craft_speed_coefficient` and `craft_speed_limit`, the Armada II
  family's `craft_max_speed_fraction`), at warp where the craft cruises at warp.
  A nebula that does not slow costs open space.
- *Bends.* Straightening keeps a bend only where it saves time. A straight leg
  is taken where it costs no more than the grid path to the same cell plus the
  time that path's bends lose: per 45 degrees, the turn at the craft's cruise
  turn rate times the share of its speed given up while turning (Armada I at
  warp: the share above impulse, as its flight model drops to impulse in a turn
  wider than `headingCloseEnoughForWarp`; the other models: half, STA64's
  estimate, interim).
- *Danger.* A nebula is dangerous when it leaves damage the craft does not get
  back on leaving: hull damage (`damageValue`) or crew loss (`disableCrew`).
  Its planned area (its radius times `NEBULAE_PATHING_SAFETY_COEFFICIENT`) costs
  far more than any way round, so a route enters it only when the goal is inside
  or no way round exists.
- *Harmless.* Weapons, sensors or cloak off, hiding, and a slowdown are back on
  leaving: such a nebula costs only the time it adds, and only where it acts
  (its own radius). Shields off is harmless in every profile: the shields come
  back at the strength they had on entering, without a recharge from zero
  (Armada I on the first tick outside, the Armada II family after the
  generator's short wait; read from the executables, static, and measured on
  Armada I and stock Armada II).
- *The data's own cost.* A class's `pathing_cost` no longer steers routes,
  except a cost of `IMPASSABLE_TERRAIN`, which still blocks, and a class
  without known effects, which keeps it. A mod that wants its declared cost
  sets `pathingCostAuthoritative = 1` in the nebula's ODF (STA64's own key,
  ignored by the originals, ADR 0004 D3).
- *Moving asteroid fields.* The planner no longer costs an Armada I belt's
  track (`ASTEROID_BELT_PATHING_COST`), except a cost of `IMPASSABLE_TERRAIN`,
  which still makes the track a wall: steering judges the moving fields where
  they are (pass behind or wait), and the track costs no time where no field
  is. Stationary fields keep their blocked square and its shoulder, and
  nebulae left behind where a mission moved and removed them stay planned
  round where their effect still acts.

Groups keep G5: the leader times the route for the group with its own speeds
and turn rate, not the slowest member's that G7 holds the group's pace to (the
route's shape, not its pace; interim), on the grid of the largest body, and G5's hazard-nebula rules apply to the nebulae this rule still
costs above open space. Like G5's planner, nothing is stored; the route is
re-derived each tick.

*Cloaked craft keep out of nebulae that decloak them.* *Amendment
(nav/cloak-nebula; approved by Cedric on 2026-12-21).* "A cloaked ship should
never automatically plan to go through a nebula that decloaks it, unless
ordered directly (or there is simply no other way)." For a craft that is
cloaked or engaging its cloak when its route is planned, a nebula costed by
time whose effects switch cloaks off (`disableCloak`) is costed as danger over
its radius times `NEBULAE_PATHING_SAFETY_COEFFICIENT`: a way round is taken
where one exists, otherwise the shortest crossing, and a goal inside it is
still reached (entered by the shortest stretch). Every other craft costs it by
time as above; a nebula whose declared cost applies keeps it. Groups keep one
way: while any member is cloaked or engaging, the group's route, its slot
points and every member's own planning follow the cloaked rule. As the route
is re-derived each tick, a cloak engaged, dropped or forced off on the way
changes it from the next tick. Every profile; STA64's own planner rule, not a
measurement of the originals. Interim: a `MoveMode::Group` follower's shifted
waypoints are captured when the order is given and are not captured again when
a member's cloak changes on the way.

**G6. A follower that cannot hold its slot plans for itself, then returns.**
Armada II family: a follower more than 1000 from its slot point with under 100
of progress in 8 s, or more than 500 from it with none in 16 s, plans its own
route to the slot point, and plans again when that point has moved more than
1500 since. Once the leader has nowhere left to go, a follower short of its slot
that makes no headway for 20 s leaves the group and plans its own way there; if
it then makes none for 40 s, its order ends. One already on a route of its own
replans it instead and leaves the group when its order ends (both STA64's own,
not measured). Times are counted in ticks and kept in the group record. Evidence:
read from the executable, static. Armada I shows no such fallback (weak
evidence: not found); STA64 applies the same rule there, marked as STA64's
own.

### Pace

**G7. The slowest member sets the pace.**

- *Armada II family.* The group keeps the minimum cruise speed over its
  members, updated when one joins or leaves (a warp minimum likewise, once
  warp is simulated). The leader is capped at that minimum ×
  `FORMATION_LEADER_SLOWDOWN` (1.0 in stock Armada II, Fleet Operations 3.2.7
  and Roots) in both move modes. In a formation move a follower behind its
  slot is not capped and catches up at its own speed; one level with or ahead
  of its slot flies at the leader's speed × (0.8·f + 0.2), where f falls from
  1 on the slot to 0 a full leader lead ahead of it, so never below a fifth.
  In a group move followers are not paced (inferred), except in file past a
  solid (G5): only the leader is held
  to the slowest member's speed, so faster followers arrive first. A player
  or a mod that wants the group to arrive together uses the formation move
  (G4).
- *Armada I.* There is no group minimum, because the slowest craft leads
  (G2). While a follower is in a formation move the leader's speed is
  multiplied by `FORMATION_LEADER_SLOWDOWN` (0.9). A follower nearer its
  target than the leader is to its aim point is capped at the leader's speed;
  otherwise it is not capped.

Evidence: read from the executable, static; key values read from data.

### Turning, leader loss, the end of a move

**G8. Turning and arrival.**
Armada II family: the formation heading is the leader's facing, taken each
tick, and the slots rotate rigidly with it, so outer slots swing wide in a
turn. Each slot's final point is the leader's last waypoint plus its rotated
offset. Armada I: offsets are not rotated (`FORMATIONS_RELATIVE_TO_SHIP` = 0,
its stock value). What the value 1 does is not established; content that sets
it gets a logged warning and the behaviour of 0 until it is measured.

**G9. Leader loss, per profile.**

- *Armada II:* the lowest-rank surviving member becomes leader, the others
  follow it, it takes over the stored destination, and offsets are not
  recomputed. Evidence: read from the executable, static.
- *Fleet Operations 3.2.7 and Roots:* the static reading is that a new leader
  is chosen but not given the order, so the group probably stops. This
  contradicts the Roots readme (followers continue), which SIM-50 follows
  today.
- *Armada I:* followers probably stop (inferred).

Interim for the last three: as Armada II, the group continues, marked interim.
The behaviour measured per profile replaces it (SIM-50's first step is that
measurement). Keeping "continues" for a profile whose original is measured to
stop would be a deliberate deviation and needs an amendment of this ADR (open
question 2).

**G10. End of a move.**
Armada II: the group is dissolved once 75% of its members are within 700 of
the destination (constants of the executable, not config keys). Roots appears
never to dissolve it (inferred); interim: the Armada II rule. A member given
another order leaves its group, and the pace minimum is recomputed.

### Limits

**G11. What STA64 keeps as its own, and what it does not copy.**
Kept: the exact cost field on a uniform grid, the body size in planning, the
nearest reachable cell for a walled-in goal, deterministic tie-breaks. Not
copied: the originals' search and its quadtree graph, its tie order, its
leaving queued nodes unimproved, its path walk without a length limit. Not
implemented until measured: behaviour read only in part (a follower that does
not steer for a slot behind it).

*Amendment (docs/adr-0011-steering-size; accepted by merging): the size a ship
flies by.* The Armada II family's engine steers a craft clear of obstacles by
one radius: the longest axis of the shield ellipsoid fitted to the model, plus
`shieldPad` (read from the executable, static). Contact is another matter: there
it tests the craft's own ellipsoid. Its route planner takes no size at all (G5).
STA64 plans and steers by a body of its own: three quarters of the model's
bounding circle, without the pad. For most ships that is clearly narrower. It is
one size for all of these, so that a craft can fly what was planned for it:

- the planner's clearance, for a group that of its largest member (G5);
- going round solids and moving asteroid fields;
- being pushed out of a solid, which is STA64's own rule and not the engine's
  contact test;
- G5's rule for followers whose place meets a solid.

Why: we expect that with the engine's radius a planner that knows sizes would
close gaps the group can take today, and that more followers would leave their
places to file, take the long way round or split off. This was not measured. A
group staying together outranks the exact clearance ("Context"). What a player sees: ships take narrower gaps between
obstacles than the engine's radius would allow, and may pass closer to stations,
planets and asteroid fields. How close the originals' ships pass was not
measured.

This settles only the size for planning and steering. Still open are formation
spacing, craft pushing each other apart, and the reach of weapons, docks,
boarding and gates. A station's outline, the minimap footprint and the size of
hit, death and repair sparks already follow the engine.

**G12. The rules are data.**
`FORMATION_SPACING`, `FORMATION_LEADER_SLOWDOWN`, the default-move key and
`FORMATIONS_RELATIVE_TO_SHIP` are read from `RTS_CFG.h` into one typed rules
struct in `sta_content`, beside `PathingRules` (ADR 0004 D9). The constants of
the executables named above are that struct's per-profile defaults, and the
differences the Fleet Operations and Roots engines patch in are profile rules
(D2, D5). Rules and formation data are in the content digest (D10). The
default move mode (G4) is one of these rules: a mod sets it, and peers must
agree on it. No new mod key is introduced.

**G13. Scope.**
Player, computer-player and mission orders use the same group record. Not
decided here: the computer player's fleet stages, warp pacing beyond "the same
rule with the warp minimum", a formation format of STA64's own, and formations
in combat (the Armada II manual says a formation is kept while attacking; not
researched).

*Amendment (B1b, #2028; approved by Cedric, 2026-12-15).* A mission script fleet's
move marks its groups as a script fleet's. In those groups a follower at warp is
paced by the group's warp minimum × `FORMATION_LEADER_SLOWDOWN` only, not by
G7's leader-relative factor, and each one leaves warp by its own distance to its
own end point (the sim's per-craft warp exit, unchanged). A leader lost during a
stay-in-formation fleet move halts the fleet: G9's takeover still runs in the
sim, and the mission host then orders one formation move to the new leader's
position. Both follow the Armada II fleet code (read from the executable,
static; the warp exit fits bench K1; the halt's result is inferred, not
measured). Groups the player or the computer player forms keep G7 and G9, the
cohesion decision: the engine runs the same warp code for the player's
formation groups, which STA64 deliberately does not copy.

**G14. Evidence.**
Every rule above is read statically or inferred, except G5's solids rule
(amended 2026-12-20 and 2026-12-24), which is STA64's own; none is measured. Each
implementing package states its rule's grade in code comments. TOOL-26 and
TOOL-27 measure the rules per game. A measured value replaces a static one of
the same shape without an amendment; a rule of a different shape is an
amendment of this ADR.

Done when: the packages listed under "Relates to" meet their WORKPLAN checks.
The first visible check is SIM-77's: a group ordered past a planet passes it
on one side and arrives in formation.

## Alternatives considered

- **Port the originals' A\* and quadtree.** Brings its defects with it and a
  tie order that depends on heap layout (against ADR 0002), and adds no feel
  that G5 does not give. Rejected.
- **A virtual anchor point instead of a leader craft.** Smoother, but it is
  not how any of the base games turns, sets its pace or loses a leader.
  Rejected.
- **A stored, committed path per ship.** More snapshot state for no gain:
  with only the leader planning, the group cannot split. Rejected.
- **Pace followers in a group move too.** Keeps groups tighter in Fleet
  Operations' default mode, but removes the choice the originals give the
  player between arriving together and arriving fast. Not taken; decided by
  Cedric on 2026-11-27 (open question 1).
- **Armada II's rules for every profile.** Rejected by Cedric: each base game
  flies as itself.
- **Widen the leader's clearance to the formation's width** (open
  question 4). Keeps every slot clear of solids, but refuses gaps a column of
  the group's members can fly and sends the whole group the long way round.
  Rejected by Cedric on 2026-12-20; G5's solids rule files the members
  through instead.
- **Keep per-ship planning and add hysteresis.** Stops ships changing sides
  mid-route, but gives neither formations in transit nor a common pace.
  Rejected.

## Consequences

**Gained**

- A group passes an obstacle on one side, flies in its formation during the
  trip where the base game does, and moves at a common pace where the base
  game does.
- Formations, spacing, default mode and leader slowdown follow each game's
  and mod's own data.
- Mixed groups are not routed through gaps their largest member cannot fly.

**Accepted**

- Inside a group a ship no longer takes its own best route. This is intended.
- One snapshot format bump and one protocol bump (group record, move mode).
- SIM-02's formation part and SIM-50 are reworked; `movement.rs`, the one
  `nav` call site and the speed cap in `kinematics.rs` are touched by several
  packages, which therefore land in the order their rows state.
- Fleet Operations 3.2.7's default stays the group move without follower
  pace, as in that game, except in file past a solid (G5).
- Until TOOL-26 and TOOL-27 have run, the rules rest on static reading, and
  several per-profile differences are interim (G3 Roots scale, G9, G10).

## Open questions

1. Should followers be paced in a group move, or does the originals' choice
   between the two modes stand (G7)? **Decided 2026-11-27 (Cedric):** both
   modes stay as in the originals; the default is the content's key, so a mod
   selects it (G4).
2. If the measurement shows that the group stops when its leader is lost in
   Fleet Operations 3.2.7, Roots or Armada I, does STA64 follow that or keep
   "continues" as a stated improvement (G9)?
3. Does Armada I get the stuck-follower fallback (G6)?
4. Should the group's route allow for the formation's width, not only for its
   largest craft (G5)? **Decided 2026-12-20 (Cedric):** no. The leader keeps
   planning for its largest craft, so a group still takes a gap a column of
   its members can fly. In a formation move, members whose slots would put
   them into a solid follow the leader's track there and return to their
   slots after it (G5, "Solids"). In a group move they file past it on the
   leader's track too (amended 2026-12-24).

Raised by the first implementing package (CON-59, #1306) for the deciders;
the decisions above are unchanged:

5. The default of `FORMATION_SPACING` for content whose `RTS_CFG.h` sets
   none is carried in CON-59's code as an interim number that this ADR does
   not state. It is needed to scale formations whose header sets no spacing.
   It belongs under G12, the decision that makes the spacing a rule read from
   data with per-profile defaults, beside the key values the ADR already
   names (G7). Recording it there is for the deciders.
6. A formation file with one malformed row: is the whole file rejected, or
   only that row skipped? STA64 skips the row and warns with file and line
   (CON-59's row), so a malformed mod file can give STA64 a formation with
   fewer slots where a game that rejects the file has none, and a mod could
   rely on either. This is a fidelity question for G3; what the originals do
   is read statically in #1306 and not measured. The option #1306 names:
   reject the whole file under the classic profiles and keep skipping rows
   for STA64's own profile.
