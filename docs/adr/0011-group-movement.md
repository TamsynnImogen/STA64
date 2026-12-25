# ADR 0011: Group movement: formations, pace and one route per group

- **Status:** accepted
- **Date:** 2026-11-27, cut to its decisions 2026-12-25
- **Deciders:** Cedric. G1 to G14: 2026-11-27 (#1278, recorded by #1314). G13,
  script fleets: 2026-12-15. G5, solids: 2026-12-20. G15: the intent
  on 2026-12-21, the wording on the PR (#2418); cloaked craft 2026-12-21. G1,
  wormholes (#2741), and G11, body size (#2684): accepted by merging. G3 and
  G12 read existing game and mod data and add no key; if they are read as
  modding decisions, Tammy approves them too.
- **Relates to:** [ADR 0002](0002-deterministic-simulation.md);
  [ADR 0003](0003-clean-room-content-policy.md); [ADR 0004](0004-modding-v1.md)
  D1, D2, D3, D5, D9, D10; WORKPLAN CON-59, SIM-50, SIM-76 to SIM-80, UI-54,
  TOOL-26, TOOL-27

This ADR holds what other work, saves or promises depend on. Distances, times,
factors and per-game exceptions live next to the code that uses them
(`sta_sim`: `group`, `nav`, `avoid`, `watchdog`, `wormholes`; `sta_content`:
`GroupRules`) and in [DIFFERENCES.md](../DIFFERENCES.md); changing them needs no
amendment unless a decision here changes. They are decided on
measurements where there are any.

## Context

Guidelines (Cedric, 2026-11-27):

- Movement feels like the original base game being played, and formations fly
  as in each of those games, not as in one of them.
- Improvements are taken where they are guaranteed, that is, where no player
  of the originals loses behaviour they rely on.
- Single ships get destroyed, groups do the destroying.

Where these pull apart, the order is (Cedric, 2026-12-25):

1. Ships do not get stuck.
2. Groups stay together.
3. Spacing is exact and each ship's own route is good.

STA64 first planned a route for every ship by itself. A group ordered past an
obstacle split, its ships taking different sides, and nothing gave it a common
speed. In the originals only a group's leader plans, the others hold a place
beside it, and the leader is held to a pace (read from the executables,
static). The Armada II family has formation files; Armada I has a simple grid.

## Decision

### The group

**G1. A move order to more than one craft creates groups in the simulation.**
A group and its members' places are simulation state: in snapshots and in the
digest (ADR 0002). Craft that stand apart form several groups, each with its
own place at or beside the ordered point. A craft ordered alone gets no group. An
order onto a wormhole makes no group either: every craft flies to it on its
own. A move order carries only a point, so a point right beside the wormhole
counts as the wormhole.

**G2. The leader is a real craft.**
There is no virtual anchor point. Armada II family: the craft in the slot with
the lowest rank. Armada I: the slowest member.

**G3. Formations come from the content, per game.**
Armada II family: the install's or mod's `AI/formations/*.frm` files, read at
run time and never committed (ADR 0003), and the formations the game builds in
code; they grow with the group's largest craft. Armada I: its square grid.
STA64's own hard-coded kinds remain only for content without formation data.

**G4. Two move modes, as the originals offer the player.**

- *Formation move:* followers hold their slot relative to the leader for the
  whole trip.
- *Group move:* followers fly the leader's route shifted by their slot
  offset, each at its own speed.

The content sets the default with one key, `cfgDEFAULT_TO_FORMATION_MOVE`
(`DEFAULT_TO_FORMATION_MOVE` in Armada I). It is the formation move in stock
Armada II and Roots, the group move in Armada I and Fleet Operations 3.2.7
(read from data). The player picks the other mode per order with the originals'
modifier key. `Order::Move` carries the mode.

### The route

**G5. One route per group: only the leader plans.**
The route is one the group's largest member can fly. In both modes every
member passes an obstacle on the leader's side. The leader's route is not
stored, so it goes round something built across the way at once.

A member's place can still lead into something the leader passes beside. A
place at the destination is never moved for that. On the way:

*Hazard nebulae.* No member is led through a dangerous nebula that the leader
goes round.

*Solids* (an asteroid field, a station, a planet beside a narrow gap), in every
profile:

- *Formation move.* The member follows the leader's track past the solid and
  then returns to its slot.
- *Group move.* Only points on the way are left out: a shifted point on the
  way (not the last one) within a member's body radius of a solid that the
  leader's matching point is clear of is left out, as one in a hazard nebula
  is, and the follower's own planning connects the points either side of
  it. A straight leg past a narrow gap can still split the group; that is a
  follow-up.

The leader's clearance is not widened to the formation's width: a group takes
a gap that a column of its members can fly.

**G6. A follower that cannot hold its slot plans for itself, then returns.**
This holds in every profile. In Armada I, where no such rule was found, it is
STA64's own (open question 3).

**G15. Routes are costed by time; a nebula's danger by lasting damage.**
"When I order a ship somewhere, it goes there in the most straightforward
manner" (Cedric). In every profile:

- A route is weighed by the time it takes, bends included.
- A nebula that leaves damage or kills crew is entered only when the goal is
  inside or there is no way round. One whose effects end on leaving costs only
  the time it adds. Nebulae count where their effect acts.
- A class's `pathing_cost` does not steer routes, except where it blocks or
  where the class has no known effects. A mod brings its declared cost back with
  `pathingCostAuthoritative = 1` (STA64's own key, ADR 0004 D3).
- The track of a moving asteroid field costs nothing unless the data makes it
  impassable; steering judges the fields where they are.

*Cloaked craft keep out of nebulae that decloak them.* "A cloaked ship should
never automatically plan to go through a nebula that decloaks it, unless
ordered directly (or there is simply no other way)" (Cedric). While one member
is cloaked or cloaking, this holds for its whole group.

### Pace, turning, leader loss, the end of a move

**G7. The slowest member sets the pace.**
The leader is held to it, times the content's `FORMATION_LEADER_SLOWDOWN`; in
Armada I the slowest craft leads and the factor applies in a formation move
only. In a formation move a follower that has fallen behind catches up at its
own speed, and one ahead of its slot is held back. In a group move followers
are not paced, so fast ones arrive first; who wants the group to arrive
together uses the formation move.

**G8. Turning.**
Armada II family: the slots turn with the leader. Armada I: they keep to the
map's axes. Content that sets `FORMATIONS_RELATIVE_TO_SHIP` to 1 there gets a
warning and the behaviour of 0 until the value is measured.

**G9. Leader loss follows each game.**
Stock Armada II: another member takes over the lead and the destination, and
the group flies on. The other games do the same for now; what is measured for
one of them replaces it there. To keep flying on in a game measured to stop
would be a decision of its own (open question 2).

**G10. End of a move.**
A group dissolves once most of its members are near the destination. A member
given another order leaves its group.

### Limits

**G11. What STA64 keeps as its own, and what it does not copy.**
Kept: its own planner, the ship's size in planning, the nearest reachable place
for a walled-in goal, deterministic tie-breaks. Not copied: the originals'
search, with its defects and its tie order.

Planning and steering use one body size of STA64's own, narrower than the
radius by which the Armada II family steers, so that a craft can fly what was
planned for it. We expect that groups then split less at narrow gaps (not
measured). This settles nothing about
other uses of a craft's size (formation spacing, craft pushing each other
apart, the reach of weapons, docks, boarding and wormholes).

**G12. The rules are data.**
The formation keys of `RTS_CFG.h` are read into one typed rules struct in
`sta_content` (`GroupRules`; ADR 0004 D9). Constants of the executables are its
per-profile defaults, and what the Fleet Operations and Roots engines change is
a profile rule (D2, D5). Rules and formations are in the content digest (D10),
as peers must agree on them. Group movement adds no mod key.

**G13. Scope.**
Player, computer-player and mission orders use the same group record. A mission
script's fleet follows the Armada II fleet code instead of G7 for followers at
warp and instead of G9 when it loses its leader in a formation move: it halts.
Groups the player or the computer player forms keep G7 and G9, also where the
engine runs the script fleet's warp code for them, because groups staying
together ranks above exact spacing (the order in "Context").

Not decided here: the computer player's fleet stages, warp pacing beyond G7's
rule with the slowest member's warp speed, a formation format of
STA64's own, formations in combat (the Armada II manual says a formation is
kept while attacking; not researched).

**G14. Evidence.**
The code states beside each rule how it is known: measured, read from data,
read from the executable (static), inferred, or STA64's own. A measurement
replaces a static or inferred value or rule without an amendment, unless it
contradicts a decision here or is itself hard to reverse (AGENTS.md,
"Decisions"). A difference from the originals that is meant to
stay gets its row in [DIFFERENCES.md](../DIFFERENCES.md).

## Alternatives considered

- **Port the originals' search.** Brings its defects and a tie order that
  depends on memory layout (against ADR 0002). Rejected.
- **A virtual anchor point instead of a leader craft.** None of the base games
  turns, sets its pace or loses a leader that way. Rejected.
- **A stored, committed route per ship.** More snapshot state for no gain. Rejected.
- **Pace followers in a group move too.** Removes the choice between arriving
  together and arriving fast. Not taken (Cedric, 2026-11-27).
- **Armada II's rules for every profile.** Rejected by Cedric: each base game
  flies as itself.
- **Widen the leader's clearance to the formation's width.** Sends the whole
  group the long way round. Rejected by Cedric, 2026-12-20.
- **Keep planning per ship and make it change sides less often.** Gives neither
  formations on the way nor a common pace. Rejected.

## Consequences

- A group passes an obstacle on one side, and flies in formation and at a
  common pace where the base game does.
- Inside a group a ship no longer takes its own best route. This is intended.
- Until TOOL-26 and TOOL-27 have run, most rules rest on static reading, and
  some differences between the games are interim.

## Open questions

The numbers are those of the first version; 1, 4, 5 and 6 are answered (G7, G5,
and in the code: `GroupRules`, `sta_content::formation`).

2. If a measurement shows that the group stops when its leader is lost in Fleet
   Operations 3.2.7, Roots or Armada I, does STA64 follow that or keep flying on
   as a stated improvement (G9)?
3. Does Armada I get the fallback for a follower that cannot hold its slot (G6)?
   STA64 applies it meanwhile.
