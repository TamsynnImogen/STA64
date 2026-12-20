# Tech level and build-item keys follow each game

## Follow-ups

- [ ] Tech level, Armada I: choosing the super start-unit mode in the lobby also sets a fixed tech level (executable, static); the tech-level control and the start-unit mode (#1961) must keep that pairing.
- [ ] Tech level, FleetOps4: the Evolution install carries two tech-level ODFs with different level lists; check that the mount resolves the one the Evolution build opens before the control offers levels above 0 (#1961).
- [ ] Tech level: whether the original's list hides levels whose tech-level ODF has no entry is not established (bench, #1772); STA64 falls back to the default tree for such a level.
- [ ] Tech level: what the Evolution and Roots map-options tech-tree list does (does it override the tech level's file?) is not established (bench, #1772).
- [ ] `buildItem#Provided`: an item that is not a research pod of the station (no free attachment slot, or not a pod) is not granted; the hooks create the pod whatever the slots. Check the shipped data for such slots.
- [ ] `buildItem#Provided`: a research station placed finished on the map grants nothing in STA64; whether the original runs the final-build callback for placed stations is not established (bench, #1772).
- [x] `label`: give every object a yard or a constructor builds its class `label` when the class sets one (the same rule map objects and script spawns already follow in `crates/sta_sim/src/spawn.rs`); objects without a class label get no label (STA64 keeps out the engine's generated name). Every profile. The mission label table then learns these objects too (#1961). (build-ready: A1, A2, FO 3.x, FO 4, Roots: object construction gives an object without a given label its class `label` (inherited from the parent), whatever creates it (executable, static; Roots label code unchanged)) (done in wp/odf-roots-ui-command-keys: `Sim::take_class_label` at every spawn and for every object the production step makes; the mission label table learns first-seen units' class labels; tests `a_built_object_takes_its_class_label`, `a_unit_made_after_the_start_is_found_by_its_class_label`)
- [ ] `showChoiceDialog`: the dialog holds the craft's replacing specials that need no target; the hooks fill up to five buttons from the craft's button list modes of one kind (bench question: which buttons, and whether the palette still shows them).
- [ ] Module dialog: untyped modules dropped from the slot list, types limited to letters, the 64-module cap, the all-or-nothing `ButtonRect` layout and the page shown while the yard is busy differ from the hooks (dormant for shipped data; #1961).
- [ ] `avatarBoxIcon`, `avatarBoxTooltip`, `selectHighlight` (Fleet Operations profiles) and the Armada I `superUnits#` start mode: not implemented (#1755, #1961).
