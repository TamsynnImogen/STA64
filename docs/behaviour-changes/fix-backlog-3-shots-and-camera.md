# PR #3007: Shots on the shield, where shots start, and the action camera

## Shots end on the shield; misses fly past

Read from the executables and hooks, static, in stock Armada II, Fleet Operations 3 and 4 and Roots. Stock look only,
except the last row. Armada I is not read and stays as it was in every row.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| where a pulse, bolt or torpedo drawn along the straight line ends | A2, FO3, FO4, Roots | at its hull node, also with the shields up | where its course to that node meets the raised shield; the node with the shields down, with `ignoreShield`, or fired from inside the shield | the flying ordnance tests the shield ellipsoid on its way and lands the hit there |
| place and facing of a shot's shield explosion | A2, FO3, FO4, Roots | at the hit event's place, facing from the shooter to it | where the drawn shot ended, facing along its course | the explosion is made at the ordnance, along its heading |
| shield hit of a pulse or bolt | A2, FO3, FO4, Roots | only when the shield absorbed something | on raised shields whatever was absorbed, as for torpedoes; none with `ignoreShield` | the flying classes ask only whether shields are left |
| a shot that missed its hit roll | A2, FO3, FO4, Roots, Native | drawn into its target, no hit | aimed one radius beside the target across the line of fire, flying on for its `lifeSpan` (else its range); a beam drawn to its range from its hardpoint for `BEAM_MISS_LIFETIME`, or for the engine's own short time without the entry. A2, FO3, FO4, Roots: only from a weapon whose own class is `cannon` or `launcher` (the hooks: `cannonimp` too); a miss of any other weapon class draws no shot | the ordnance of a miss is made without a target, at a point beside it, by the cannon and launcher classes alone |
| a beam or shot whose target is replaced | all | ended with the old unit | follows the unit that took its place | the simulation already hands the shot over |
| size of the shields-down bands and special shield bubbles | FO3 | as modelled | doubled, like the shield hits | the hook doubles every shield drawing |
| `shieldScale` in the drawing | Roots | its own copy of the rule | the simulation's rule (`UnitDef::shield_contact_scale`): one size for where shots meet the shield and where it is drawn | one rule in two places |
| brightness of a shockwave ring | A2, FO3, FO4, Roots | stored colour | stored colour doubled, as the shield hits | the ring is built with the same unlit material as the shield hit; measured above one in Armada II, the other engines keep the routines. Armada I and Native: not measured, unchanged |
| `SimEvent::ShotMissed` | all | not sent | sent after the `Fired` of a shot that missed its hit roll, a special weapon's automatic shot too; changes no rule and uses no random number | the client cannot tell a miss from a shot still in flight |

## Weapons: where shots start and hit

Evidence grade for every row: read from the executables, static, unless the row names another. Where a row says "Armada II family" it means stock Armada II, Fleet Operations 3 and 4 and Roots; the hooks leave these rules alone unless named.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Artillery round (`classLabel = "artillery"`), start | Armada II family | the ship's centre | the node of `weaponHardpoints#` nearest the point fired at, first listed winning ties; no planet test; a list without a usable node fires nothing | the engine starts the round at that node |
| Hull hit on a craft that cannot die, below a tenth of its hull | Armada II family | the hull stayed where it was | the hull rises to that tenth and the hit takes nothing; also from a nebula and a hull drain | the engine's hull write has the tenth as its lower limit |
| Reflected shot or beam | Armada II family | lost the location it rolled, rolled again at the hit and landed at the centre | keeps the location and lands on that location's node on the shooter, the one nearest the point it had reached | the engine re-aims the shot and rolls nothing |
| Shot whose target is replaced on the way | all | kept the old unit's node number, on whatever list the new unit has | picks the node nearest the shot on the new unit's list; none: the centre | ours: the old number means nothing on another list |
| Blast, or a shot whose shooter is gone, on a ship with sectors of its own (`forwardShieldStrength` and the other three) | Armada II family | drained the one sector it landed on, let the rest through to the hull and reported the shields down | takes from the whole charge, every sector losing the same share; the shields are down when all are empty | read from the source of the extension that adds the sectors, static |
| `restrictFireArc`, `fireArc` on a weapon gained in play | Fleet Operations 3 and 4, Roots | fired all round | the weapon's own arc limits it | the engine tests the class's keys for any slot |
| `restrictFireArc` on a craft with `physics = "borg"` | Armada II family | the arc was about the nose | about the side the craft leads with | the control answers that side as the craft's facing |
| Repulsion field (`rfield`) fired by a `cannonimp` | Fleet Operations 4, Roots | hit at once | flies to its target like a launcher's | read from the hook, static |
| Repulsion field on a station | Armada II family | did its ordnance damage | does nothing | the ordnance's hit returns at once for a station |

## The cinematic window shows more events and frames them as Armada II does

Evidence grade: read from the executable, static; not measured in a running game. Armada I and STA64's own content are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A cut to another scene | Sta2Classic, Fo3, FleetOps4, Fo4 | Went straight to the scene's strongest event. | Opens with a wide shot of everything in the scene, then shows its events. The wide shot is much longer in Fleet Operations 3. | The original's order. |
| Where the camera stands | the same | On the line between the two ships. | To the side of that line and behind the ship it follows; the line stays the same for a whole scene. What the camera follows and what it looks at depends on the event. | The original's framing. |
| From above, level or below | the same | By the share of the shot's own entities on the first one's team. | From below when the scene holds more entities of other players than of the first one's owner, or when nobody owns it; level for torpedoes and explosions; else from above. | The original's rule. |
| A beam's shot | the same | A medium shot of the shooter for a fixed time. | A very wide shot of both ends, for the ordnance's `lifeSpan`. Tractor beams and their kin: the same picture for a fixed time. | The original's rule. |
| Weapon key `special` | the same | Not looked at here. | A special weapon's shot outranks every other event. | The original's rule. |
| Fire at no target | the same | A weak shot for a few seconds. | A stronger, shorter one. | The original's rule. |
| A yard, research station or other producer that builds | the same | One shot at the start, as for a construction ship. | A shot at the start and after every two seconds of the build. | The original's rule. |
| A dying ship | the same | One shot when it explodes. | A shot for as long as it dies, then one of the explosion, from further away when it starts a shockwave. Units removed without an explosion give none. | The original's rule. |
| Far plane of the window's camera | the same | The map camera's. | The window's own, much nearer one. `CINEMATIC_FAR_CLIPPING_PLANE` in `ART_CFG.h` has no effect, `CINEMATIC_NEAR_CLIPPING_PLANE` has. | The original's rule. |

New events that give a shot: a wormhole that opens or closes, a freighter or a damaged ship that takes or leaves its dock, a construction that is cancelled.
