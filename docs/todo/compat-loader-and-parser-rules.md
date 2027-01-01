# Backward compatibility gaps (Armada I, Armada II, Fleet Operations): Loader and parser rules

- [x] `[A2]` Subsystem key families built from the subsystem name: (done: crates/sta64_render/src/render/fx/repair_sparks.rs)
  `<system>SparkTime` is unread (`HitPoints`, `HitPercent`, `RepairTime`,
  `CrewLoss` and `TargetHardpoints` are read).
