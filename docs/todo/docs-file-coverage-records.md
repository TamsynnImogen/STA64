# Records of plan files, tech trees, event table and formations

- [ ] [FO4 Roots] The limit texts of XML tech trees (`tooltip`, `tooltipReached`, `tooltipOver` of `cap` and `capacitylist`) are read and not shown: the tooltip names the limit without them (`name_requirement` in `crates/sta64_ui/src/ui/hud/model/build_page.rs`). The limits of `fleetCapFile` already show theirs.
- [ ] [A1 A2 FO Roots] Event table: `SaveLocation` (the places the player can jump to), `SoundsCopy`, `CinematicPriority` and `CinematicTime` are not read (`Events::parse_with` in `crates/sta_assets/src/audio.rs`). What the two cinematic words do is not established.
- [ ] [A1] Compare the reader of `events.odf` and the rules of its words with those of the Armada II family, which STA64 applies to both; then grade `docs/data/events/` for Armada I.
- [ ] [FO4 Roots] XML tech trees: `customEval`, `ID`, `numSatisfied`, `contextODF`, `enemy`, `parentInclude` and `dependencyBuildPossible` follow the modding guide; compare them with the hook's reader.
- [ ] Config headers: many entries the executables know have no record in `docs/data/cfg/`, some of them read by STA64 (population, warp, scroll and stock limits). Add the records.
- [ ] The labels of `Input.map` and the keys of the interface layouts (`gui_*.cfg`) have no records at all.
