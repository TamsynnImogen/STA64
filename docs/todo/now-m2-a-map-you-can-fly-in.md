# Now (M2: a map you can fly in)

- [?] Strategic view (#365): zoom out/in in Classic and FO4. Each ship/station should switch exclusively between its hull and an icon (a solid team-colour silhouette) at the hull centre; small zoom changes near the handoff should not flicker. Check resized windows/HUD scaling, icon clicks and box selection on icons, the mark on selected icons, fleet count/folding, Tab Auto/Always/Off and constructor/station selection. Grid/height bars and stacking already exist; broader RND-27 distance-LOD/culling remains planned. See [handoff contract](docs/STRATEGIC_HANDOFF.md).
- [x] Custom SOD blend names mapped in `render/materials.rs` (table-driven; our reading of the effect names, not engine source; unknown names log once) — #80
- [?] Ships with weapon/effect parts (`wtractor`, `whobber`, `wtranscoil`, `xcritical05`) show them as additive glow, not plain opaque — #80
- [?] Fog of war and shroud (RND-13): the draw is ready but the map view does not insert `FogBounds` or a `LocalPlayer` yet, so nothing shows in `--map`; `sta64 --headless --clock bench --frames 0,60 --frame-dir out --scene bench/scenes/fog.ini` (needs a GPU) shows unseen ground dimmed, never-seen ground black, round edges, and the discs following the sensors (compare `fog-off.ini`)

- [x] Refit map objects, in order: (accepted: section heading line only)
  - [x] Planet look (Lighting.asi via Refit's world_planet shader) — 4fc4a88
  - [x] Recipe surfaces (Surfaces.asi): planets PB_CLSS*, moons Mdmoon, asteroid rock Master1/2 — 7c8c421
  - [?] Moon cracks' ravine parallax (Refit rock shader), moon glow shell (dark, Refit's default) and nimbus (off, Refit's default) — RND-05, #141
    - [?] Check in `--map` on a dilithium moon: tilting the view, the cracks' walls should hide the blue light at an angle; no black or banded cracks; the moon shows no round halo
    - [?] Check the moon's glow shell: it should not show as a black or blue ball around the moon
  - [x] Volumetric nebulae (Nebulae.asi): ray-marched gas fields per class — e4eb7c7
  - [?] Nebulae extras: lightning (mnebula7), ring/pulse (latinum), swirl (mnebula10) — RND-05, #141
  - [x] Nebulae extras still to do: ship shadows (needs the key light's shadow map in the march; proposed as its own package on #141), baked volume + temporal smoothing for speed (accepted: deferred nebula extras (shadows, baked volume); interim without visible defect)
  - [x] Background objects (suns, wrecks, gates) drawn about the eye — dee4e4b
  - [x] Planet glow lights and nebula lights (Refit `lights.rs`) — 8a95cee
  - [x] Planet city lights (need colony population) (accepted: city lights need colony population; deferred feature)
- [?] Nebula billboards meanwhile: near fade, occlusion intensity — RND-05, #141
  - [?] Nebula billboards (RND-05, #141): check on a map with a stock nebula (no gas recipe): puffs fade out as the camera flies into them (no hard near-plane cut) and a nebula seen through another is dimmer, not doubly bright. The fade and occlusion rules are our reading, not stock's formula (possibly part of #1622).
- [x] Asteroid fields: rocks from the engine's table (`master*`), count/radius/speeds from the ODF
- [x] Map lights aimed by `dlight` markers; `hidden = 1` editor markers not drawn
- [x] Select units (click / drag box) in the map view
- [x] Move orders through `sta_sim` (deterministic, digest pinned), renderer interpolating between ticks
- [x] RTS camera: edge scroll (`SCROLL_BORDER_WIDTH`), focus/zoom kept to the map — bba5143
- [x] Mission resolution per docs/MISSIONS.md; `sta64 --mission-report` — 31ae0dd
- [x] MMM Lua API inventory (docs/MMM_API.md: 478 names, 141 used by installed scripts)
- [x] Lua 5.3 dry run: all 252 installed mission scripts (FO4, STA1/STA2 Classic) load with `include()` and luabind `class`, 0 errors
