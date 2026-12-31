# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Loader and parser rules

- [x] `[A2]` Subsystem key families built from the subsystem name: (done: crates/sta64_render/src/render/fx/repair_sparks.rs)
  `<system>SparkTime` is unread (`HitPoints`, `HitPercent`, `RepairTime`,
  `CrewLoss` and `TargetHardpoints` are read).
- [ ] `[A1 A2]` Sound events: put a radar mark on the minimap for events that carry Marker and show an event's Text. Only the pause's warning does both so far (`PlaySound::at` on the voice bus asks for it); the other event lines need their place, and the ones STA64 already words itself must not say it twice. In Roots, two values of the mark's `shrink` keep any `Global` event triggered at a place to allies or enemies.
