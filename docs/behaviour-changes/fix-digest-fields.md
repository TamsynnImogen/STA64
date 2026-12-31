# PR #2954: Every definition field the simulation reads counts in the content digest

Evidence grade: STA64's own code (which fields its simulation reads); no rule of the originals changes.

Before, two players whose files differed only in one of these could start a match and ran apart. Now the join is refused and names the unit or weapon. A match between equal files plays as before. Replays and saves of another build were refused already.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Units: green alert as the start value, avoidance class, limit of extra weapons, hull repair rate, a yard's vanishing, the controller named by `aiName`, a dock's and a launch point's height, a field the unit itself lays, which explosion with an effect on the match it ends in, a freighter that mines by its class alone | every game whose simulation reads them | left out, some of them in part | part of the digest | the simulation reads them |
| Units: model scale of a yard or site, vertical site margins on deep maps, a welding speed of 0 | the same | left out, or only through the outline | part of the digest | the same |
| Units: `damagedScan` | Sta1Classic | digested in the Armada II family only | part of the digest | Armada I sees that far with its sensors out too |
| Units: side and vertical buffers of a craft | Sta2Classic, Fo3, FleetOps4, Fo4 | side buffers: stations only, or every class with the rotation rule (always in Roots); vertical buffers: left out | part of the digest | the search for an open spot tests a craft's box with them |
| Units: special target value and "always use special weapons" | Fo3, FleetOps4, Fo4 | digested in the stock games only | part of the digest | the computer's choice of targets reads them there too |
| Weapons: need for a target, switching to attack, use at warp, crew and delay, ignoring shields, beneficial, planets as targets, a place as the computer's target, a mine's right to attack stations, launcher class, toggle, shifted hardpoint, `alwaysDeductValues`, a shockwave of its own, the colony beam | every game whose simulation reads them | left out, or digested for some weapons or games only | part of the digest | the same |
| Units: hero mark. Weapons: target masks, firing while cloaked and the hit chance of an ordnance defence, in content that turns the matching feature off | content with that switch off | left out | part of the digest | a few rules read them whatever the switch says |
| Smallest cost for a manual replacement | Fo3 | left out | part of the digest | that game refuses the replacement below it; the others only show it |
| Which race name a repair rule belongs to | every game with such rules | left out | part of the digest | repair looks the rule up by it |
