# PR #3031: Animated lights and sprites play at the originals' pace

Evidence grade: read from the executables, static, twice and independently for Armada I and II; that the Fleet Operations engines and their weapon classes run the same code is read from the hooks, static. Nothing here is measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| animated lights on models (blinking, colour cycles, flipbooks, scrolling textures) | Sta1Classic | real time: ran on in a pause, ignored the game speed | the game's clock: they stand in a pause and follow the game speed | the original's clock |
| the same lights and the shots' sprites while a mission script has the world paused | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | ran on | stand still; real time while a movie plays in the cinematic window | that clock stands then |
| the same lights while a movie plays in the cinematic window and no script has the world paused | Sta2Classic, Fo3, FleetOps4, Fo4 | real time | the game's clock | the original asks for both |
| `spriteDuration` above zero | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the pace of the weapon's own sprite | the length of the last `@anim` on that sprite's line, for every sprite, light and particle that names it; only weapons count that the units in the match, or those its races preload (`preloadUnits#`, Fleet Operations games and Roots, not in campaign missions), carry or can have built | the engine writes it into the shared animation |
| `spriteDuration` missing | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the length in the sprite table | the value of an included file, else the engine's own length | the engine writes its default the same way |
| `spriteDuration = 0` or below | Sta1Classic | no effect | the animation stands on its first picture | the engine sets that length too; what it shows was not determined |

Unchanged: explosions (an accepted difference), the interface, STA64's own content (Native), menus and the model viewer, saved games and the simulation, and the Roots rule that credits a mining beam with an explicit zero directly.
