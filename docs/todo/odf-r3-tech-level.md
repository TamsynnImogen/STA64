# Tech level and build-item keys follow each game

## Follow-ups

- [ ] Tech level: the instant-action set-up screen, the stock set-up screens and the network lobby have no tech-level control; every game plays level 0, the original's default (the set-up constructor clears it in Armada I and stock Armada II, and the Fleet Operations hooks leave it; executable, static). Add the control from the lobby's fixed tech-level list (`sta_content::tech_level::tech_levels`; labels from the string table), plus a preset key (#1961).
- [ ] Tech level, Armada I: choosing the super start-unit mode in the lobby also sets a fixed tech level (executable, static); the tech-level control and the start-unit mode (#1961) must keep that pairing.
- [ ] Tech level, FleetOps4: the Evolution install carries two tech-level ODFs with different level lists; check that the mount resolves the one the Evolution build opens before the control offers levels above 0 (#1961).
- [ ] Tech level: whether the original's list hides levels whose tech-level ODF has no entry is not established (bench, #1772); STA64 falls back to the default tree for such a level.
- [ ] Tech level: what the Evolution and Roots map-options tech-tree list does (does it override the tech level's file?) is not established (bench, #1772).
- [ ] Tech level: the lobby's rules digest is taken before the tech level's tree is loaded, so two peers whose installs name different trees for the level only find out by desync. Cover the level's tree in the digest the lobby compares (#1961).
- [ ] Tech level: `sta-bench` captures (`load_install_for_map`) and the bench's install scenes rebuild content with the map's tree; a capture of an instant-action game that played another level's tree is refused by its content hash. Record the tech level in the capture.
- [ ] `buildItem#Provided`: an item that is not a research pod of the station (no free attachment slot, or not a pod) is not granted; the hooks create the pod whatever the slots. Check the shipped data for such slots.
- [ ] `buildItem#Provided`: a research station placed finished on the map grants nothing in STA64; whether the original runs the final-build callback for placed stations is not established (bench, #1772).
- [ ] `label`: objects a yard or a constructor builds do not take their class label yet (the original's object construction gives every new object without a label the class label); the mission label table learns only of map labels and script spawns (#1961).
- [ ] `showChoiceDialog`: the dialog holds the craft's replacing specials that need no target; the hooks fill up to five buttons from the craft's button list modes of one kind (bench question: which buttons, and whether the palette still shows them).
- [ ] `module#ButtonTooltip`: shown as raw text; the hooks resolve it through the string table (#1961).
- [ ] Module dialog: untyped modules dropped from the slot list, types limited to letters, the 64-module cap, the all-or-nothing `ButtonRect` layout and the page shown while the yard is busy differ from the hooks (dormant for shipped data; #1961).
- [ ] `avatarBoxIcon`, `avatarBoxTooltip`, `selectHighlight` (Fleet Operations profiles) and the Armada I `superUnits#` start mode: not implemented (#1755, #1961).
