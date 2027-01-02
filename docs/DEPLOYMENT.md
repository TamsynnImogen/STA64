# Pre-match deployment

The deployment screen belongs to STA64's own look. Under a stock look (the
Armada I, Armada II and Fleet Operations family screens) there is none: as in
the originals, a loaded match starts by itself when its loading screen is done,
a campaign mission and Instant Action alike, and the deployment options below
have no effect. A mission's own opening film plays in the match and is skipped
there, with Escape or a click.

Start Instant Action or a campaign mission from the windowed frontend to
open the briefing. Use **Previous tip** and **Next tip** to read the gameplay
tips at your own pace. **Enter Battle** enables when the map is ready.
Press it or use Enter or numpad Enter to continue. **Skip cinematic** or
Space stops the cinematic for this launch and leaves the briefing open.

The briefing shows the map, a mounted map preview when available, the
selected faction, match settings, and loading progress. When a map has no
preview art, the briefing can draw a diagram of its starting positions.
Campaign briefings include the objectives provided by the campaign book.
Scripted campaign openings still play after entering the map.

**Deployment options** on the briefing persist through the existing
`settings.cfg` file. They can also be edited there while the game is closed.

| Setting | Default | Effect |
|---|---|---|
| `deployment_cinematics` | `true` | Show the fleet and its departure. Turning it off keeps the interactive briefing. |
| `deployment_auto_entry` | `false` | Enter the moment the match is ready. This can cut a departure short. |
| `deployment_arrival` | `true` | Play a short arrival on eligible starting ships when cinematics are on. |

The foreground match is held at tick zero through the briefing and any
arrival. This also holds AI, resource income, and mission timers. Save
resumes, direct map/skirmish launches, headless runs, and benchmarks bypass
the interactive briefing.

## Modding

Armada I, Armada II, Fleet Operations and native mods use their mounted
data, including resources in modular `.sta` archives. The cinematic uses
mobile ships from the mode-specific loadout. Stations and structures stay
on their game map. Ships without warp capability use conventional
propulsion. Missing hulls are omitted and missing engine hardpoints leave
the model's own emissive textures and sprites in place. Observers, Fleet
Operations avatar profiles and missions with scripted fleets use a
generic briefing. Avatar replacements and mission spawning still happen
through their existing gameplay systems.

Mods can provide `menu/deployment.sol` and an optional `menu/deployment.lua`
in the same mount layer. Use the existing SOL menu camera naming
(`menu_camera_deployment` and optionally `menu_target_deployment`) or a
view named `deployment` in the menu sidecar. The sidecar can also name the
sky and star count. The ships are placed from the loadout every time.

Optional `menu/deployment.ini` values apply to the whole mount. A faction
can override individual values in
`menu/deployment/<canonical-race-id>.ini`. The built-in effect names are
`warp`, `conventional`, and `none`. A missing or unknown value keeps the
fallback. Each phase has its own selection.

| Key | Default | Effect |
|---|---|---|
| `departure` | `warp` | Use warp with conventional fallback, conventional only, or leave the actors in formation. |
| `travel` | `warp` | Show the warp streaks after a warp departure. `conventional` and `none` suppress the streaks. |
| `arrival` | `warp` | Draw a flash on warp-capable starting ships. `conventional` includes all resolved mobile starters and `none` suppresses arrival. |

Transwarp, rifts, hyperspace, and jump drives can be added as effect types
through the same phase selection. The current renderer supplies one warp
look and conventional motion.

## Multiplayer and loading performance

The lobby's ready flag is a pre-start agreement. Networked matches keep the
existing launch path. To add a network briefing, place the readiness
barrier after every peer has built and checked its tick-zero map and before
the first authoritative turn. A peer's local Enter Battle should request
readiness through that barrier. Its agreed release starts tick one for all
peers and needs to handle late peers, cancellation and disconnects.

The frontend starts mounted map reads, map conversion, and tick-zero
simulation construction on a worker while the briefing is displayed.
The current renderer still assembles scene entities, loads textures and
prepares GPU uploads on its existing path. Deployment and
gameplay share decoded model and texture caches and matching mesh/material
handles. Drawing the ships warms their common rendering pipelines. The
cosmetic ECS hierarchy, procedural effects and loading camera are dropped
at entry. There is no minimum deployment or travel duration.
