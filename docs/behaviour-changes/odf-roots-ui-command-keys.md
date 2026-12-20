# PR #2242: ODF: logo, label, hero, hotkey and preferred-select keys per game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `isHero`: mouseover strip name | Sta2Classic, Fo3, FleetOps4, Fo4 | The strip showed a unit's mission or map name when it had one, else the type caption, for every craft | A hero craft shows its own name (mission, map or drawn name; empty without one); every other craft shows the type caption, even a named one (executable, static; hooks and the Roots engine leave the routine unchanged) | The original's info bar picks name or class text by the class's hero flag |
| `label`: built objects | every profile | Only map objects and script spawns took their class `label` | Every new object takes its class `label` unless given one: yard and rig products, free units, research pods, replacements, bench spawns; missions find them by it (executable, static) | Object construction in the originals gives the class label whatever creates the object |
