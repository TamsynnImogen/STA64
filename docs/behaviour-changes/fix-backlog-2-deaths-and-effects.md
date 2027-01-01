# PR #2993: Dying ships, debris and effects, and faults between the packages

## Ships die, explode and are removed as in the original

Evidence grade for every row: read from the executables, static (stock Armada II; the Fleet Operations hooks and
Roots keep these routines). "Armada II family": Armada II, Fleet Operations 3 and 4, Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Removal calls of a mission script, and objects that go with their holder (a building site, an expired gate) | all | only some script calls were silent; the rest drew an explosion with its sound and a notice | silent, all of them: no explosion, sound or notice | the original deletes these objects without the explode routine |
| Mine array on its target | Armada II family | drew the mine's ordinary death explosion where the mine was | draws and sounds its `selfDestruct` explosion, of size `destructRadius`, at the target | the mine builds that explosion there |
| Freighter that explodes with latinum aboard | Armada II family | drew the ordinary death explosion | draws and sounds its `selfDestruct` explosion, sized by the load | the freighter builds that explosion |
| `selfDestruct` left out on a mine array or a freighter whose load explodes | original games | no blast | the default explosion of the game, as for a craft with a self-destruct weapon | the default is the craft class's own |
| Reach of a mine's and a latinum load's blast | Armada II family | `destructRadius`, or load times `explosionUnitsPerLatinum` | that times the ring's `radiusFactor` | every shockwave ends there |
| `selfDestruct` or `fireball` that names a shockwave ODF | Armada II family | a plain fireball without a ring | its ring, at once, without a fireball | the explosion is built by its own class |
| Shockwave of a death `fireball` | Armada II family | only drawn | also hurts what it reaches, after `shockwaveDelay`, for units above `shockwaveMinimum` | the drawn shockwave is the damaging one |
| Kill by damage that names no source | Armada II family | nobody's | the last craft's that hit the victim | the kill record falls back to it |
| `blameTheShooter`, or a `selfDestruct` that is a shockwave itself | Armada II family | the ring's kills were nobody's | the last craft's that hit the exploding one | the ring carries that craft |
| Ship killed at warp | Armada II family | cut to impulse speed at once | drifts on from its warp speed, which decays | nothing in the dying phase cuts the speed |
| `animateBees` | Armada II family | every construction bee played its model's animation | only with the key | the animation is started only then |
| Explosions, rings and hull pieces at the end of a match | all | could linger into the next match | go with the match | STA64's own fault |
| Pieces of a ship drawn into a black hole | Armada II family | flew to the mirrored place on the map | fly to the black hole | STA64's own fault |

## Building, recycling and debris look as in the original

Evidence grade for every row unless it says otherwise: read from the executables, static (the replacement keys: from
the Fleet Operations hooks). "Armada II family": Armada II, Fleet Operations 3 and 4, Roots. All of it is drawing only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A unit being recycled | all | drawn whole until it vanished | its model loses its faces, with sparks, until none is left | the original draws the build backwards (Armada I: not read, it follows the others) |
| A cancelled build | Armada II family, Native | vanished at once | comes apart from where it stood, over `DECONSTRUCT_PERCENT_TIME` of the build time | as above |
| A yard that dies while it builds, a rig that dies at its site (`fix-packages-together.md`), an unfinished station that is destroyed | Armada II family, Native | the ship or site vanished; the station left the pieces of a whole one | the faces that stood fly apart | the original breaks up the revealed faces |
| An unfinished station that is destroyed | Armada I | left the pieces of a whole one | leaves none | not read; the pieces of a whole model were wrong for an unfinished one |
| A unit destroyed while it is recycled | all | could throw the pieces of its whole hull | the faces that stood fly apart, once, when it is gone (Armada I: nothing) | the original breaks up the effect and throws no hull pieces |
| An evolver's cocoon | Armada II family, Native | stood at its model's size and vanished | fades in, grows from the evolver's size to the product's and breaks into pieces | read from the original |
| Sprites and emitters of a model under construction | all | hidden until the end | show with the first face; those of the running lights at the end | read from the original |
| A yard without `buildAnimation` | Armada I (shipyards), Armada II family (shipyards and starbases) | played its model's tracks when a build started and ended | keeps still | only the key moves the model |
| `replacementAnimate` | Fleet Operations 3 and 4, Roots | not read | the new unit's model plays its animation once | read from the hooks |
| `replacementFractionSOD` | Fleet Operations 3 and 4, Roots | not read | the named model breaks into pieces where the old unit was | read from the hooks |
| A gemini copy whose time is up | Armada I | vanished | comes apart over about three seconds (measured) | measured |
| Builds of units a cineractive reveals | all | not drawn | drawn | STA64's own fault |

## Ships under a chant glow

Read from the executables, static, in all five games (the Fleet Operations 3 and 4 engines run the Armada II routines
unchanged, their hooks patch none of them); the node's colour is read from data. Stock look only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| glow of a craft held by a `deathchant` | A1, A2, FO3, FO4, Roots | nothing drawn | the engine's fixed chant sprite node, in the node's colour, at the size and place of the transport glow, from the chant's start to its end; a black node shows no glow | the chant's effect fills the object's one billboard slot, which the object's own drawing shows |
| `turnModifier` = 99 | Roots | ignored | that chant puts no glow on its craft | the Roots effect compares the stored factor before it fills the slot |
| overlapping chants | A1, A2, FO3, FO4, Roots | nothing drawn | the end of any one puts the glow out, also while another runs | each effect's end empties the slot, and only a start fills it |
| a second chant of the same weapon on one craft | all | lengthened the first | runs beside it with its own end; the factors last exactly as long as before | each hit makes an effect of its own |

## Shield effects at the ends of the shield beams

Read from the executables, static, in stock Armada II, Fleet Operations 3 and 4 and Roots (the hooks patch none of these
routines; two rules are Roots' own). Stock look only. Armada I is not read and stays as it was.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shield effect of the energy-shield converter (`esconverter`) | A2, FO3, FO4, Roots | none | the add type stands on the target from the beam's start to its end, turned to the beam, in the colour of the target's shields | the ordnance makes it at launch and updates it every tick |
| shield effects of shield inversion (`shieldinv`) | A2, FO3, FO4, Roots | none | the sub type on the target and the add type on the firing ship, as above; none with `ignoreShield` or when the target's shields are at zero at launch | the same |
| end of the converter's beam | A2, FO3, FO4, Roots | on the shield shape while the shields are up and without `ignoreShield`, else on the hull | always on the shield shape; from a hardpoint inside that shape, at the target's centre | the ordnance's update clips the beam every tick and asks for neither |
| end of shield inversion's beam fired from inside the target's shield shape | A2, FO3, FO4, Roots | at the hardpoint: a beam without length | at the target's centre | the clip finds no crossing and leaves the end at the centre |
| `ignoreShield` on the converter | Roots | moved the beam's end | takes the shield effect away, the beam's end stays | Roots tests the key only where the effect is made |
| `damageBase` other than zero on shield inversion | Roots | no effect on the drawing | the effect on the target is the plain shield hit; no damage | Roots chooses the type by the damage |

## A clairvoyance reveals for one second outside Roots

Evidence grade: read from the executable, static (stock Armada II, Roots); the Fleet Operations 3 and 4 hooks leave the stock routine (derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `specialValue` of a `clairvoyance` ordnance | Sta2Classic, Fo3, FleetOps4 | how long the target is revealed | no effect: the target is revealed for one second | these engines use a set time; only Roots reads the key here |

## Faults between the packages of the second backlog batch

Evidence grade for every row unless it says otherwise: STA64's own rule (a ship must never stand still for good; one
order ends the work another began). "Family": Armada II, Fleet Operations 3.x and 4, Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A craft that retreats to a yard of its own accord | all with yards | stayed in its movement group, whose leader could pull it back | leaves the group, as on a repair order | the retreat is a repair order in all but name |
| A craft that falls back to a spot at its base (no yard) | Fleet Operations 3.x and 4, Roots | stayed in its movement group; the others followed their leader home | leaves the group | as above |
| A repair order to a selection in a movement group | all | every craft of the selection left the group, damaged or not | only the craft a yard takes and the repair ships sent to a target leave | the others go on with their work, which is the group's move |
| A computer player's colony ship that lacks crew or special energy | family | was sent to a planet every round and refused there, so it stood for good, and its planet stayed reserved | is left out of the planet hand-out; one short of crew goes to a yard that takes it | not measured in the originals; nothing else gives it crew back |
| An escort's ward that can no longer move, with a wormhole ahead | family | the escort went through and waited on the far side | the escort stays with the ward | the wait was for a ward that follows |
| An escort that changes sides on its way to a gate | family | kept following its old side's ship through the gate | follows nobody | a change of owner ends the craft's orders |
| An escort sent to a temporary gate | family | was given the same order again every tick | is sent once | one order, one acknowledgement |
| An escort whose class is swapped or that is promoted | family | forgot the gate it was going to and the ship it followed | the new craft keeps both | the new craft carries the old one's orders |
| The kill of a craft replaced through a weapon or a script | all | no credit when the last attacker had been replaced | the successor takes the credit | as for a class swap (not measured) |
| Orders given inside a command: a held special's stop, a special's follow-up order, the follow-up of an order queue | all | did not end the craft's recycling, yard trip, colonising or group | end them as the same order from the player does | one rule for an order, whoever gives it |
| A trade route order | all | left the ship in a yard's line or being recycled | ends both | as above |
| A repair or decommission order to a colonising ship | all | the colonising went on beside the new work | it ends, as for a move | as above |
| A yard that is being recycled | all | still took ships for repair and for recycling | takes no new ones; a ship looking for a yard picks another. Ships already in its lines keep their place while it stands | the yard is going |
| A yard and ships decommissioned in one order | all | a ship with a lower id than the yard was sent to it | the yard goes, the ships are sent to another yard or stay | the result must not hang on ids |
| A planet the map gives to a seat that is not in the match, for a computer player | family | counted as free: a ship that cannot cleanse was ordered there every period and refused | counts as somebody's, as the colonise order has it | the planner and the order must agree |
| A computer siege fleet's cloaked spotter | family | stayed on green alert when it was no longer the spotter | goes back to red alert | green alert was for spotting only |
| A ship that gives up its way to a repair yard | all | told its player nothing | says the line of an order that fell short; a computer player's ship tells nobody | the player ordered the trip |
| One Stop press on ships and yards together | family, stock HUD keys | each order was acknowledged, two lines at once | one acknowledgement, by the selection | one command |
| A building site lost with its rig | all | counted as a second loss on the computer players' maps | only the rig counts | a site is no finished unit |
| A building site whose rig dies (drawing) | family, Native | vanished | the faces revealed so far fly apart; a rig removed by script leaves none | Armada II: read from the executable, static; the Fleet Operations and Roots engines keep the routine; Armada I not read, unchanged |
