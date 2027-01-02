# PR #2968: Say and sound what each game does

Evidence grade, unless a row says otherwise: read from the executable or the Fleet Operations hooks, static. "A2" is
stock Armada II, "FO" the Fleet Operations builds (3.x, 4 and Roots).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shortage lines | A2, FO | a waiting build named only missing officers | it names the first lack (dilithium, officers, crew, latinum, metal, biomatter) for as long as it waits, spaced by the event | the head of the queue tries its start again and says its lack |
| attack warnings | A2, FO | the target's owner, for other players' hits | also the shooter's owner, and hits by one's own ships; a planet has its own line; in FO a beneficial weapon's hit warns nobody | the originals do not ask for the relation |
| attack warnings | A1 | hits by every other player | hits by enemies | the engine tests for an enemy |
| `Global` events of another player's object | A1, A2, FO | not heard | heard by everybody | the events table decides |
| race of a line said at an object (`shotInfo`, `replacementEvent` and the like) | all | the player's race | the object's race | the event is raised for the object |
| build lines | A1 | one completion sound at the new object | begin, complete and cancel lines as voices without a place, by the producer's class | the lines are advisor voices |
| refused transport | A2, FO | silent | the computer says it cannot | same |
| `eventFire` | FO | only a separating weapon | also a sleeper agent, a saboteur, a repair weapon and the hooks' cannon | same |
| Shift with a lit special button | A2, FO | the line for switching off | the line for switching on | Shift sets the activate flag |
| events table, line without its file | all | could be picked and stayed silent | left out of the random pick | dropped at load |
| numbers of `GameEvent` blocks | A2, FO | counted by the blocks that parse | counted by the lines that open a block; a name keeps its leading spaces | as the parser does |
| command key for a HUD button | all | silent | clicks like the button | same |
| hit without `hitSound` and `explSound` | A2, FO | STA64's general shield or hull hit | silent | there is no general hit sound |
| `hitSound` | A2, FO | stayed where the hit was | moves and ends with the object hit; in FO it starts muted while that is out of sight | attached to the object |
| warp sounds | A2, FO | stayed where they started, usual reach | move with the ship, twice the reach | attached to the object |
| shockwave ring's sound | all | ran on real time | waits with the game | the ring is an object of the game |
| `ambientSound` | all | ships and stations only | also nebulae, asteroid fields and scenery (in A2 and FO only while in sight) | every object carries its own |
| replacement weapon's `fireSound` | FO | silent | plays at the vessel that lives on | same |
| menu music as a match loads | FO 4, Roots | cut | fades out over five seconds (the unit is inferred); what is left is cut when the next track starts, which is STA64's choice | same |
| `Media:playMusic` looped, `Media:stopMusic` | all | ignored | the track plays in place of the race's list until it is stopped | the calls' names, not measured |
| volume sliders | all | mission messages and mission music followed the master volume alone | messages follow the voice slider, mission music the music slider | the script calls ask for these two volumes (A2; not read in A1, where STA64 does the same) |
| `MuteSounds` in a mission | A2, FO | button clicks kept their volume | they are scaled too | only a script's own streams are exempt |
| `CINE_SOUND_DAMPENING` absent | Roots | no damping | the engine's own default | same |
