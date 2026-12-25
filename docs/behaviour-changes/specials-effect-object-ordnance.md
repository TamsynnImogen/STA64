# PR #2712: Effects of chant, shield charge, pause and object-making ordnance, whatever launched it

What a ship's temporal weapon (`classLabel = "temporal"`) does to the craft it holds, and whom it holds. Profiles: Sta2Classic, Fo3, FleetOps4, Fo4. Why: the engine skips the whole update of a held object.

Evidence grade of every row unless it says otherwise: read from the executables, static; not measured in a running game. The code is the same in the engines of stock Armada II, Fleet Operations 4.0 and Roots; Fleet Operations 3.x is derived.

| key / rule | before (STA64) | after | part of the skipped update, as read |
|---|---|---|---|
| Whom the ship's weapon holds (`temporal` ordnance, `Radius`) | Enemies that are not cloaked | Everybody in the radius but the firing ship and its allies: neutral and cloaked craft too | Not about the update: the ordnance's own choice of targets |
| Ship under power | It stopped and started again from rest | It stands still and flies on at the speed it had, at warp and on the way into or out of warp too | Yes: flight control |
| Ship with its engines off | It drifted and turned on, slowing down | It stands still and then drifts and turns on | Yes: flight control |
| Ship near a black hole | It was pulled along | It stays where it is; the pull moves it afterwards if its engines are off | Its movement yes; the black hole's pull runs on |
| Special energy (`specialEnergyRate`) | It refilled | It stays | Yes |
| Cloaking device: engaging, disengaging, energy drain, wait before the next cloak | It ran on | It stands still; a cloaked craft stays cloaked | Yes, with the craft's weapons. The Fleet Operations device: derived |
| Hull and system self-repair (`healthRate`, `RepairTime`) | It ran on | It stands still | Yes |
| Crew lost while life support is off | It ran on | It stands still | Yes |
| Crew taken on by Recrew | It ran on | It stands still | Yes |
| Boarding: the held ship sends no parties, and parties on their way to it wait | Both ran on | Both stand still; its dropped shields also stay down for that much longer | Yes: the carrier counts its sendings, the boarded craft the arrival |
| A held repair yard or repair ship | It repaired on | It repairs nobody until the hold ends, and its line waits | Yes: the yard runs its line in its own update |
| Building and research at a held station | They stood still | Unchanged: they stand still, and go on when only a ship at the station is held | Yes: the station runs its queue and its research in its own update |
| A held ship at a yard that is not held | It moved on into the dock; repaired | It does not move; once docked it is repaired | Movement yes; the yard's work runs on |
| Recycling (`recycle` time) | It ran on | The held craft's time stands still; a held yard neither starts nor ends one | Yes: the craft counts, the yard starts and ends |
| Reloads of its weapons, waits of its special weapons, reloads of weapons granted to it, and the delays of a replacement weapon | They ran on: a held ship came out reloaded | They stand still: each ends as much later as the hold was long | Yes: every weapon counts its own wait in its own update |
| Pushes from other craft, planets, stations and asteroid fields | They moved it | It is not moved; other craft still keep off it by themselves | Yes for the push off other craft; pushing itself out of an asteroid field: derived |
| Resource weapon (`addDilithium` and the like) | It paid on | It neither pays nor costs energy | Yes, with its weapons |
| A clone's lifetime | It ran on | It stands still | Yes |
| Held freighter or trade ship | It mined, unloaded and docked on | It stands still with its load | Yes; a mining beam already fired would run on (not in STA64, see the todo file) |

What runs on, in the engine and in STA64: orders and their waits, mission scripts and their timers, everything that belongs to the team and not to an object, nebula effects, and shots in flight. Production and research at a held station already stood still; the engine has them in the station's own update.

Several chants on one craft (`deathchant` ordnance): each runs its own time and the oldest gives the factors. Before, a second hit of the first weapon also lengthened the first chant when another weapon's chant had come in between.

Native is unchanged. So is Armada I, although its pause also skips the whole update of the held object there, and takes every living craft in the radius but the firing ship and its allies (read from the executable, static): in STA64 its held craft still only stops, and only enemies that are not cloaked are held (see the todo file).
